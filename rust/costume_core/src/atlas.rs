use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::CoreError;

#[derive(Debug, Clone)]
pub struct AtlasInput<'a> {
    pub id: &'a str,
    pub rgba: &'a [u8],
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct AtlasPlacement {
    pub id: String,
    pub page_index: usize,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub page_width: u32,
    pub page_height: u32,
}

#[derive(Debug, Clone)]
pub struct PackedAtlas {
    pub pages_png: Vec<Vec<u8>>,
    pub placements: Vec<AtlasPlacement>,
}

/// Decode an image (PNG/JPEG) to straight RGBA8 and downscale if either side exceeds `max_side`.
pub fn decode_and_normalize_image(
    bytes: &[u8],
    max_side: u32,
) -> Result<(u32, u32, Vec<u8>), CoreError> {
    let img = image::load_from_memory(bytes)?.into_rgba8();
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err(CoreError::InvalidState("Image has zero width or height".into()));
    }
    let max_side = max_side.max(64);
    if w <= max_side && h <= max_side {
        return Ok((w, h, img.into_raw()));
    }
    let scale = (max_side as f32 / w as f32).min(max_side as f32 / h as f32);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(&img, nw, nh, FilterType::Lanczos3);
    Ok((nw, nh, resized.into_raw()))
}

/// Encode RGBA8 buffer to PNG bytes.
pub fn encode_rgba_to_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, CoreError> {
    let img = RgbaImage::from_raw(width, height, rgba.to_vec()).ok_or_else(|| {
        CoreError::InvalidState("RGBA buffer length does not match dimensions".into())
    })?;
    let mut out = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img).write_to(&mut out, ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Shelf bin-packer into power-of-two pages up to `max_page_size` (e.g. 2048 or 4096) with `padding`.
pub fn pack_atlas(
    items: &[AtlasInput<'_>],
    max_page_size: u32,
    padding: u32,
) -> Result<PackedAtlas, CoreError> {
    if items.is_empty() {
        return Ok(PackedAtlas {
            pages_png: Vec::new(),
            placements: Vec::new(),
        });
    }

    let max_page_size = max_page_size.clamp(512, 4096);
    let pad = padding.max(4);

    // Sort tallest first for tighter shelf utilization.
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(items.get(i).map(|it| it.height).unwrap_or(0)));

    struct Placed {
        item_idx: usize,
        page_idx: usize,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    }

    let mut placed: Vec<Placed> = Vec::with_capacity(items.len());
    let mut page_extents: Vec<(u32, u32)> = vec![(0, 0)];

    let mut page_idx = 0usize;
    let mut cursor_x = pad;
    let mut cursor_y = pad;
    let mut shelf_h = 0u32;

    for &idx in &order {
        let item = items
            .get(idx)
            .ok_or_else(|| CoreError::InvalidState("atlas item index out of bounds".into()))?;
        if item.width == 0 || item.height == 0 {
            return Err(CoreError::InvalidState(format!(
                "Item '{}' has zero size",
                item.id
            )));
        }
        if item.width + pad * 2 > max_page_size || item.height + pad * 2 > max_page_size {
            return Err(CoreError::AtlasOverflow(format!(
                "Item '{}' ({}x{}) exceeds max atlas page size {} with {}px padding",
                item.id, item.width, item.height, max_page_size, pad
            )));
        }

        if cursor_x + item.width + pad > max_page_size {
            cursor_x = pad;
            cursor_y = cursor_y.saturating_add(shelf_h).saturating_add(pad);
            shelf_h = 0;
        }
        if cursor_y + item.height + pad > max_page_size {
            page_idx += 1;
            cursor_x = pad;
            cursor_y = pad;
            shelf_h = 0;
            page_extents.push((0, 0));
        }

        placed.push(Placed {
            item_idx: idx,
            page_idx,
            x: cursor_x,
            y: cursor_y,
            w: item.width,
            h: item.height,
        });

        if let Some(ext) = page_extents.get_mut(page_idx) {
            ext.0 = ext.0.max(cursor_x + item.width + pad);
            ext.1 = ext.1.max(cursor_y + item.height + pad);
        }

        cursor_x = cursor_x.saturating_add(item.width).saturating_add(pad);
        shelf_h = shelf_h.max(item.height);
    }

    let page_dims: Vec<(u32, u32)> = page_extents
        .iter()
        .map(|&(req_w, req_h)| {
            let side = req_w.max(req_h).max(512).next_power_of_two().min(max_page_size);
            (side, side)
        })
        .collect();

    let mut pages: Vec<RgbaImage> = page_dims
        .iter()
        .map(|&(pw, ph)| RgbaImage::new(pw, ph))
        .collect();

    let mut placements_opt: Vec<Option<AtlasPlacement>> = vec![None; items.len()];

    for p in placed {
        let item = items
            .get(p.item_idx)
            .ok_or_else(|| CoreError::InvalidState("missing atlas item".into()))?;
        let src = RgbaImage::from_raw(item.width, item.height, item.rgba.to_vec()).ok_or_else(|| {
            CoreError::InvalidState(format!("Item '{}' RGBA length mismatch", item.id))
        })?;
        let (pw, ph) = page_dims
            .get(p.page_idx)
            .copied()
            .ok_or_else(|| CoreError::InvalidState("missing page dims".into()))?;
        if let Some(page_img) = pages.get_mut(p.page_idx) {
            image::imageops::replace(page_img, &src, i64::from(p.x), i64::from(p.y));
        }
        if let Some(slot) = placements_opt.get_mut(p.item_idx) {
            *slot = Some(AtlasPlacement {
                id: item.id.to_string(),
                page_index: p.page_idx,
                x: p.x,
                y: p.y,
                width: p.w,
                height: p.h,
                page_width: pw,
                page_height: ph,
            });
        }
    }

    let placements: Vec<AtlasPlacement> = placements_opt.into_iter().flatten().collect();
    let mut pages_png = Vec::with_capacity(pages.len());
    for page in pages {
        let mut buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(page).write_to(&mut buf, ImageFormat::Png)?;
        pages_png.push(buf.into_inner());
    }

    Ok(PackedAtlas {
        pages_png,
        placements,
    })
}
