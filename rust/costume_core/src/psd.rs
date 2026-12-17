use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::CoreError;
use crate::atlas::{decode_and_normalize_image, encode_rgba_to_png};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PsdLayerInfo {
    pub index: usize,
    pub name: String,
    pub groups: Vec<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub doc_width: u32,
    pub doc_height: u32,
    pub visible: bool,
    pub opacity: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedLayerPng {
    pub index: usize,
    pub name: String,
    pub png_path: String,
    pub width: u32,
    pub height: u32,
    pub suggested_center_x: f32,
    pub suggested_center_y: f32,
}

pub fn list_psd_layers(psd_bytes: &[u8]) -> Result<Vec<PsdLayerInfo>, CoreError> {
    let (doc, _skipped) = ayatsuri_import::read_document(psd_bytes, "psd")?;
    let mut out = Vec::new();
    for (index, layer) in doc.layers.iter().enumerate() {
        let has_ink = layer.rgba.chunks_exact(4).any(|px| px.get(3).copied().unwrap_or(0) > 0);
        if layer.width == 0 || layer.height == 0 || !has_ink {
            continue;
        }
        out.push(PsdLayerInfo {
            index,
            name: layer.name.clone(),
            groups: layer.groups.clone(),
            x: layer.x,
            y: layer.y,
            width: layer.width,
            height: layer.height,
            doc_width: doc.width,
            doc_height: doc.height,
            visible: layer.visible,
            opacity: layer.opacity,
        });
    }
    Ok(out)
}

pub fn extract_psd_layers_to_png(
    psd_bytes: &[u8],
    selected_indices: &[usize],
    out_dir: &Path,
    max_side: u32,
    canvas_width: f32,
    canvas_height: f32,
) -> Result<Vec<ExtractedLayerPng>, CoreError> {
    let (doc, _skipped) = ayatsuri_import::read_document(psd_bytes, "psd")?;
    fs::create_dir_all(out_dir)?;

    let mut results = Vec::new();
    for &idx in selected_indices {
        let Some(layer) = doc.layers.get(idx) else {
            continue;
        };
        if layer.width == 0 || layer.height == 0 {
            continue;
        }
        // Trim transparent margins for clean atlas packing and centered pivot.
        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (layer.width, layer.height, 0u32, 0u32);
        let mut any_alpha = false;
        for row in 0..layer.height {
            for col in 0..layer.width {
                let off = ((row * layer.width + col) * 4 + 3) as usize;
                if layer.rgba.get(off).copied().unwrap_or(0) > 0 {
                    any_alpha = true;
                    min_x = min_x.min(col);
                    min_y = min_y.min(row);
                    max_x = max_x.max(col);
                    max_y = max_y.max(row);
                }
            }
        }
        if !any_alpha || min_x > max_x || min_y > max_y {
            continue;
        }
        let tw = max_x - min_x + 1;
        let th = max_y - min_y + 1;
        let mut trimmed = vec![0u8; (tw * th * 4) as usize];
        for row in 0..th {
            let src_start = (((min_y + row) * layer.width + min_x) * 4) as usize;
            let src_end = src_start + (tw * 4) as usize;
            let dst_start = (row * tw * 4) as usize;
            let dst_end = dst_start + (tw * 4) as usize;
            if let (Some(src), Some(dst)) =
                (layer.rgba.get(src_start..src_end), trimmed.get_mut(dst_start..dst_end))
            {
                dst.copy_from_slice(src);
            }
        }

        let raw_png = encode_rgba_to_png(tw, th, &trimmed)?;
        let (nw, nh, norm_rgba) = decode_and_normalize_image(&raw_png, max_side)?;
        let final_png = encode_rgba_to_png(nw, nh, &norm_rgba)?;

        let safe_name: String = layer
            .name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let file_name = format!("psd_{idx}_{safe_name}.png");
        let out_path = out_dir.join(&file_name);
        fs::write(&out_path, final_png)?;

        // Map layer center from PSD pixel space (top-down) to moc3/ayatsuri canvas units (-Y up).
        let layer_cx_px = layer.x as f32 + min_x as f32 + tw as f32 * 0.5;
        let layer_cy_px = layer.y as f32 + min_y as f32 + th as f32 * 0.5;
        let dw = doc.width.max(1) as f32;
        let dh = doc.height.max(1) as f32;
        let norm_x = (layer_cx_px / dw) - 0.5;
        let norm_y = (layer_cy_px / dh) - 0.5;

        results.push(ExtractedLayerPng {
            index: idx,
            name: layer.name.clone(),
            png_path: out_path.to_string_lossy().to_string(),
            width: nw,
            height: nh,
            suggested_center_x: norm_x * canvas_width,
            suggested_center_y: norm_y * canvas_height,
        });
    }

    Ok(results)
}
