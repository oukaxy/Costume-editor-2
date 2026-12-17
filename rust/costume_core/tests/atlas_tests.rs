use std::io::Cursor;

use costume_core::CoreError;
use costume_core::atlas::{AtlasInput, decode_and_normalize_image, pack_atlas};
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

fn make_png(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(w, h, Rgba(color));
    let mut cur = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut cur, ImageFormat::Png)
        .expect("encode png");
    cur.into_inner()
}

#[test]
fn empty_atlas_returns_no_pages() {
    let packed = pack_atlas(&[], 2048, 8).expect("empty pack");
    assert!(packed.pages_png.is_empty());
    assert!(packed.placements.is_empty());
}

#[test]
fn shelf_packer_pads_and_spills_to_second_page() {
    let a = vec![255u8; 400 * 400 * 4];
    let b = vec![200u8; 400 * 400 * 4];
    let inputs = vec![
        AtlasInput { id: "item_a", rgba: &a, width: 400, height: 400 },
        AtlasInput { id: "item_b", rgba: &b, width: 400, height: 400 },
    ];
    let packed = pack_atlas(&inputs, 512, 8).expect("pack spill");
    assert_eq!(packed.pages_png.len(), 2, "two 400px items with padding must spill to 2 pages of 512");
    assert_eq!(packed.placements[0].page_index, 0);
    assert_eq!(packed.placements[1].page_index, 1);
    assert!(packed.placements[0].x >= 8 && packed.placements[0].y >= 8);
}

#[test]
fn oversize_image_is_downscaled_preserving_aspect() {
    let png = make_png(3000, 1500, [10, 200, 100, 255]);
    let (nw, nh, rgba) = decode_and_normalize_image(&png, 2048).expect("normalize");
    assert_eq!(nw, 2048);
    assert_eq!(nh, 1024);
    assert_eq!(rgba.len(), (nw * nh * 4) as usize);
}

#[test]
fn item_larger_than_max_page_errors() {
    let big = vec![255u8; 600 * 600 * 4];
    let inputs = vec![AtlasInput { id: "huge", rgba: &big, width: 600, height: 600 }];
    let err = pack_atlas(&inputs, 512, 8).expect_err("must overflow");
    assert!(matches!(err, CoreError::AtlasOverflow(_)));
}

#[test]
fn full_2048_png_normalized_with_padding_reserve_packs_cleanly() {
    let png = make_png(2048, 2048, [120, 180, 240, 255]);
    let (nw, nh, rgba) = decode_and_normalize_image(&png, 2048 - 16).expect("normalize");
    assert_eq!(nw, 2032);
    assert_eq!(nh, 2032);
    let inputs = vec![AtlasInput {
        id: "tex00",
        rgba: &rgba,
        width: nw,
        height: nh,
    }];
    let packed = pack_atlas(&inputs, 2048, 8).expect("2032px item with 8px padding fits in 2048px page");
    assert_eq!(packed.pages_png.len(), 1);
    assert_eq!(packed.placements[0].page_width, 2048);
    assert_eq!(packed.placements[0].page_height, 2048);
}
