use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::Path;

use ayatsuri_core::Puppet;
use ayatsuri_import::from_moc3;
use costume_core::CoreError;
use costume_core::pipeline::{build_modified_model, export_costume_zip};
use costume_core::project::{
    AttachTarget, CostumeItem, CostumeProject, DrawAnchorSide, DrawOrderAnchor, ItemBlendMode,
    ItemTransform, MeshPreset,
};
use zip::ZipArchive;

fn hoodie_rgba(w: u32, h: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 24..(h - 24) {
        for x in 24..(w - 24) {
            let off = ((y * w + x) * 4) as usize;
            buf[off] = 60;
            buf[off + 1] = 130;
            buf[off + 2] = 240;
            buf[off + 3] = 255;
        }
    }
    buf
}

#[test]
fn roundtrip_rem_swimsuit_hide_upper_body_and_bind_hoodie() {
    let base_dir = Path::new("/data/user/0/com.agy/files/Rem-assistant/android/app/src/main/assets/live2d/characters/rem_swimsuit");
    if !base_dir.exists() {
        return;
    }
    let base_moc = fs::read(base_dir.join("Character.moc3")).expect("read base moc3");
    let orig_model = from_moc3(&base_moc).expect("parse base moc3");
    let orig_mesh_count = orig_model.art_meshes.len();

    let project = CostumeProject {
        id: "test_hoodie".into(),
        name: "Rem Hoodie Test".into(),
        base_model_dir: base_dir.to_string_lossy().to_string(),
        hidden_part_ids: vec!["PartUpperBody".into()],
        hidden_mesh_ids: vec![],
        custom_items: vec![CostumeItem {
            id: "hoodie_main".into(),
            name: "Hoodie".into(),
            source_png_path: String::new(),
            visible: true,
            transform: ItemTransform {
                center_x: 0.0,
                center_y: -650.0,
                scale_x: 1.5,
                scale_y: 1.5,
                rotation_deg: 0.0,
            },
            attach_target: AttachTarget::Body,
            target_deformer_id: None,
            mesh_preset: MeshPreset::Standard,
            draw_order_anchor: DrawOrderAnchor {
                side: DrawAnchorSide::After,
                part_id: Some("PartUpperBody".into()),
                value: 520.0,
            },
            opacity: 1.0,
            blend_mode: ItemBlendMode::Normal,
            mirror_x: false,
        }],
        max_atlas_size: 2048,
        updated_at_epoch_ms: 0,
    };

    let mut rgba_map = HashMap::new();
    rgba_map.insert("hoodie_main".into(), (256, 256, hoodie_rgba(256, 256)));

    let modified = build_modified_model(&base_moc, 1, &project, &rgba_map).expect("build modified");
    assert_eq!(modified.atlas_pages_png.len(), 1);
    assert_eq!(modified.model.art_meshes.len(), orig_mesh_count + 1);

    // Hidden PartUpperBody meshes must keep their slots with cleared indices and zero opacity,
    // while PartUpperBody itself stays enabled so shared body deformers remain active.
    let upper_idx = modified
        .model
        .parts
        .iter()
        .position(|p| p.id == "PartUpperBody")
        .expect("PartUpperBody exists") as u32;
    for m in modified.model.art_meshes.iter().filter(|m| m.parent_part == Some(upper_idx)) {
        assert!(!m.visible);
        assert!(m.indices.is_empty());
        assert!(m.opacities.iter().all(|&o| o == 0.0));
    }

    let hoodie_mesh = modified
        .model
        .art_meshes
        .last()
        .expect("hoodie mesh appended");
    assert_eq!(hoodie_mesh.texture, 1);
    assert!(hoodie_mesh.parent_deformer.is_some(), "hoodie must bind to Body deformer");
    assert!(hoodie_mesh.uvs.iter().all(|&v| (0.0..=1.0).contains(&v)));

    // Verify PARAM_BODY_ANGLE_X actually deforms the hoodie mesh in ayatsuri-core!
    let mut puppet = Puppet::new(modified.model.clone());
    let body_param = modified
        .model
        .parameters
        .iter()
        .position(|p| p.id == "PARAM_BODY_ANGLE_X")
        .expect("PARAM_BODY_ANGLE_X");
    puppet.set_value(body_param, 0.0);
    puppet.update();
    let rest_pos = puppet
        .mesh_geometry(orig_mesh_count)
        .expect("hoodie geometry")
        .positions
        .to_vec();

    puppet.set_value(body_param, 10.0);
    puppet.update();
    let bent_pos = puppet
        .mesh_geometry(orig_mesh_count)
        .expect("hoodie geometry bent")
        .positions
        .to_vec();
    let max_delta = rest_pos
        .iter()
        .zip(bent_pos.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(max_delta > 5.0, "expected PARAM_BODY_ANGLE_X to deform hoodie, got delta={max_delta}");

    // Verify full ZIP export + V4_02 moc3 re-parse + self-contained motions
    let tmp = tempfile::tempdir().expect("tempdir");
    let png_path = tmp.path().join("hoodie.png");
    let img = image::RgbaImage::from_raw(256, 256, hoodie_rgba(256, 256)).expect("rgba");
    image::DynamicImage::ImageRgba8(img)
        .save(&png_path)
        .expect("save png");

    let mut disk_project = project;
    disk_project.custom_items[0].source_png_path = png_path.to_string_lossy().to_string();
    let out_zip = tmp.path().join("rem_hoodie_costume.zip");
    let report = export_costume_zip(base_dir, &disk_project, &out_zip).expect("export zip");
    assert!(report.moc3_bytes > 100_000);
    assert_eq!(report.texture_pages, vec!["textures/texture_00.png", "textures/texture_01.png"]);
    assert!(report.copied_motions > 0);

    let zip_file = fs::File::open(&out_zip).expect("open exported zip");
    let mut archive = ZipArchive::new(zip_file).expect("read zip");

    let mut moc3_bytes = Vec::new();
    archive
        .by_name("Character.moc3")
        .expect("Character.moc3 in zip")
        .read_to_end(&mut moc3_bytes)
        .expect("read moc3");
    assert_eq!(moc3_bytes[4], 4, "ExportVersion::V4_02 must emit version byte 4");
    let reparsed = from_moc3(&moc3_bytes).expect("reparse exported V4_02 moc3");
    assert_eq!(reparsed.art_meshes.len(), orig_mesh_count + 1);

    let mut model3_str = String::new();
    archive
        .by_name("Character.model3.json")
        .expect("model3.json in zip")
        .read_to_string(&mut model3_str)
        .expect("read model3.json");
    assert!(!model3_str.contains("../rem/"), "exported model3.json must be self-contained");
    assert!(model3_str.contains("textures/texture_01.png"));
}

#[test]
fn empty_alpha_item_returns_clean_error() {
    let base_dir = Path::new("/data/user/0/com.agy/files/Rem-assistant/android/app/src/main/assets/live2d/characters/rem_swimsuit");
    if !base_dir.exists() {
        return;
    }
    let base_moc = fs::read(base_dir.join("Character.moc3")).expect("read base moc3");
    let project = CostumeProject {
        id: "empty_alpha".into(),
        name: "Empty".into(),
        base_model_dir: String::new(),
        hidden_part_ids: vec![],
        hidden_mesh_ids: vec![],
        custom_items: vec![CostumeItem {
            id: "blank".into(),
            name: "Blank".into(),
            source_png_path: String::new(),
            visible: true,
            transform: ItemTransform::default(),
            attach_target: AttachTarget::Body,
            target_deformer_id: None,
            mesh_preset: MeshPreset::Standard,
            draw_order_anchor: DrawOrderAnchor::default(),
            opacity: 1.0,
            blend_mode: ItemBlendMode::Normal,
            mirror_x: false,
        }],
        max_atlas_size: 2048,
        updated_at_epoch_ms: 0,
    };
    let mut map = HashMap::new();
    map.insert("blank".into(), (64, 64, vec![0u8; 64 * 64 * 4]));
    let err = build_modified_model(&base_moc, 1, &project, &map).expect_err("must reject empty alpha");
    assert!(matches!(err, CoreError::EmptyAlpha(_)));
}
