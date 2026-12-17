use std::path::Path;

use ayatsuri_format::model::{Binding, BindingAxis, Deformer, DeformerKind, Model, Parameter, Part, RotationData};
use ayatsuri_import::from_moc3;
use costume_core::inspect::{resolve_anchor_deformer, resolve_anchor_with_custom, summarize_model};
use costume_core::project::AttachTarget;

#[test]
fn inspect_real_rem_swimsuit_if_present() {
    let moc_path = Path::new("/data/user/0/com.agy/files/Rem-assistant/android/app/src/main/assets/live2d/characters/rem_swimsuit/Character.moc3");
    if !moc_path.exists() {
        return;
    }
    let bytes = std::fs::read(moc_path).expect("read rem_swimsuit moc3");
    let model = from_moc3(&bytes).expect("parse rem_swimsuit moc3");
    let summary = summarize_model(&model);

    assert!(summary.parts.iter().any(|p| p.id == "PartUpperBody"));
    assert!(summary.parts.iter().any(|p| p.id == "PartLowerBody"));
    assert!(summary.parts.iter().any(|p| p.id == "PartHead"));
    assert!(summary.parts.iter().any(|p| p.id == "PartArmL"));
    assert!(summary.parts.iter().any(|p| p.id == "PartArmR"));

    let head = resolve_anchor_deformer(&model, &AttachTarget::Head);
    let body = resolve_anchor_deformer(&model, &AttachTarget::Body);
    assert!(head.is_some(), "expected head deformer on rem_swimsuit");
    assert!(body.is_some(), "expected body deformer on rem_swimsuit");
    assert_ne!(head, body, "head and body anchors should map to different deformers");
    assert_eq!(resolve_anchor_deformer(&model, &AttachTarget::Root), None);

    // Verify draw order placement: Exact(100.0) draws behind PartBackHair (pos 0), Exact(950.0) draws in front of PartFrontHair.
    let make_anchor_proj = |side, pid: Option<&str>, val: f32| costume_core::project::CostumeProject {
        id: "t".into(),
        name: "t".into(),
        base_model_dir: String::new(),
        hidden_part_ids: vec![],
        hidden_mesh_ids: vec![],
        custom_items: vec![costume_core::project::CostumeItem {
            id: "ribbon".into(),
            name: "Ribbon".into(),
            source_png_path: String::new(),
            visible: true,
            transform: costume_core::project::ItemTransform::default(),
            attach_target: costume_core::project::AttachTarget::Head,
            target_deformer_id: None,
            mesh_preset: costume_core::project::MeshPreset::Light,
            draw_order_anchor: costume_core::project::DrawOrderAnchor {
                side,
                part_id: pid.map(ToString::to_string),
                value: val,
            },
            opacity: 1.0,
            blend_mode: costume_core::project::ItemBlendMode::Normal,
            mirror_x: false,
        }],
        max_atlas_size: 2048,
        updated_at_epoch_ms: 0,
    };
    let mut map = std::collections::HashMap::new();
    map.insert("ribbon".into(), (64u32, 64u32, vec![255u8; 64 * 64 * 4]));

    let back_proj = make_anchor_proj(costume_core::project::DrawAnchorSide::Exact, None, 100.0);
    let back_mod = costume_core::pipeline::build_modified_model(&bytes, 1, &back_proj, &map).unwrap();
    let mut pup_back = ayatsuri_core::Puppet::new(back_mod.model.clone());
    pup_back.update();
    let back_order: Vec<usize> = pup_back.drawables().map(|d| d.mesh).collect();
    let back_ribbon_idx = back_mod.model.art_meshes.len() - 1;
    assert_eq!(back_order.first().copied(), Some(back_ribbon_idx), "Exact(100) must draw first (behind everything)");

    let front_proj = make_anchor_proj(costume_core::project::DrawAnchorSide::Exact, None, 950.0);
    let front_mod = costume_core::pipeline::build_modified_model(&bytes, 1, &front_proj, &map).unwrap();
    let mut pup_front = ayatsuri_core::Puppet::new(front_mod.model.clone());
    pup_front.update();
    let front_order: Vec<usize> = pup_front.drawables().map(|d| d.mesh).collect();
    let front_ribbon_idx = front_mod.model.art_meshes.len() - 1;
    assert_eq!(front_order.last().copied(), Some(front_ribbon_idx), "Exact(950) must draw last (in front of everything)");

    // Verify Head, Body, ArmL, ArmR anchors deform as expected.
    let measure_delta = |di: usize, cx: f32, cy: f32, param_id: &str, val: f32| -> f32 {
        let mut m = model.clone();
        let mesh = ayatsuri_format::model::ArtMesh {
            id: "VerifyMesh".into(),
            parent_part: None,
            parent_deformer: None,
            visible: true,
            enabled: true,
            texture: 0,
            flags: 0,
            blend: ayatsuri_format::model::Blend::NORMAL,
            vertex_count: 1,
            uvs: vec![0.5, 0.5],
            indices: vec![0],
            masks: vec![],
            clip_group: None,
            clip_inherit: false,
            binding: ayatsuri_format::model::Binding::default(),
            opacities: vec![1.0],
            draw_orders: vec![500.0],
            positions: vec![cx, cy],
            blend_shapes: vec![],
            multiply: vec![],
            screen: vec![],
            skin: None,
        };
        let mi = ayatsuri_core::edit::insert_art_mesh(&mut m, mesh, None, None);
        ayatsuri_core::edit::set_parent(&mut m, ayatsuri_core::edit::Child::Mesh(mi), Some(di));
        let mut p = ayatsuri_core::Puppet::new(m.clone());
        p.update();
        let r0 = p.mesh_geometry(mi).unwrap().positions.to_vec();
        if let Some(pi) = m.parameters.iter().position(|x| x.id == param_id) {
            p.set_value(pi, val);
        }
        p.update();
        let r1 = p.mesh_geometry(mi).unwrap().positions.to_vec();
        ((r1[0] - r0[0]).powi(2) + (r1[1] - r0[1]).powi(2)).sqrt()
    };

    let head_idx = head.unwrap();
    let dx_head = measure_delta(head_idx, 0.0, -1470.0, "PARAM_ANGLE_X", 30.0);
    let dy_head = measure_delta(head_idx, 0.0, -1470.0, "PARAM_ANGLE_Y", 30.0);
    assert!(dx_head > 20.0, "Head anchor must deform on PARAM_ANGLE_X, got {dx_head}");
    assert!(dy_head > 10.0, "Head anchor must deform on PARAM_ANGLE_Y, got {dy_head}");

    let body_idx = body.unwrap();
    let dx_body = measure_delta(body_idx, 0.0, -740.0, "PARAM_BODY_ANGLE_X", 10.0);
    assert!(dx_body > 20.0, "Body anchor must deform on PARAM_BODY_ANGLE_X, got {dx_body}");

    let arm_r = resolve_anchor_deformer(&model, &AttachTarget::ArmR).expect("ArmR anchor");
    let arm_l = resolve_anchor_deformer(&model, &AttachTarget::ArmL).expect("ArmL anchor");
    assert_ne!(arm_r, arm_l);
    let d_arm_r = measure_delta(arm_r, -300.0, -650.0, "PARAM_SHOULDER_R_ROTATE", 10.0);
    let d_arm_l = measure_delta(arm_l, 300.0, -650.0, "PARAM_SHOULDER_L_ROTATE", 10.0);
    assert!(d_arm_r > 20.0, "ArmR shoulder anchor must deform on PARAM_SHOULDER_R_ROTATE, got {d_arm_r}");
    assert!(d_arm_l > 20.0, "ArmL shoulder anchor must deform on PARAM_SHOULDER_L_ROTATE, got {d_arm_l}");
}

#[test]
fn resolve_anchor_supports_camelcase_and_empty_fallback() {
    let empty_model = Model::new();
    assert_eq!(resolve_anchor_deformer(&empty_model, &AttachTarget::Head), None);
    assert_eq!(resolve_anchor_deformer(&empty_model, &AttachTarget::Body), None);

    let mut model = Model::new();
    model.parameters.push(Parameter {
        id: "ParamAngleX".into(),
        min: -30.0,
        max: 30.0,
        default: 0.0,
        repeat: false,
        decimals: 1,
        blend_shape: false,
    });
    model.parameters.push(Parameter {
        id: "ParamBodyAngleX".into(),
        min: -10.0,
        max: 10.0,
        default: 0.0,
        repeat: false,
        decimals: 1,
        blend_shape: false,
    });
    model.parts.push(Part {
        id: "PartHead".into(),
        parent_part: None,
        visible: true,
        enabled: true,
        binding: Binding::default(),
        draw_orders: vec![500.0],
        offscreen: None,
        blend_shapes: Vec::new(),
    });
    let rot_template = RotationData {
        base_angle: 0.0,
        opacities: vec![1.0],
        angles: vec![0.0],
        origins_x: vec![0.0],
        origins_y: vec![0.0],
        scales: vec![1.0],
        reflect_x: vec![false],
        reflect_y: vec![false],
    };
    model.deformers.push(Deformer {
        id: "DeformerBody".into(),
        parent_part: None,
        parent_deformer: None,
        visible: true,
        enabled: true,
        binding: Binding {
            axes: vec![BindingAxis {
                parameter: 1,
                keys: vec![0.0],
            }],
            curves: Vec::new(),
        },
        kind: DeformerKind::Rotation(rot_template.clone()),
        multiply: Vec::new(),
        screen: Vec::new(),
        blend_shapes: Vec::new(),
    });
    model.deformers.push(Deformer {
        id: "DeformerHead".into(),
        parent_part: Some(0),
        parent_deformer: Some(0),
        visible: true,
        enabled: true,
        binding: Binding {
            axes: vec![BindingAxis {
                parameter: 0,
                keys: vec![0.0],
            }],
            curves: Vec::new(),
        },
        kind: DeformerKind::Rotation(rot_template),
        multiply: Vec::new(),
        screen: Vec::new(),
        blend_shapes: Vec::new(),
    });

    assert_eq!(resolve_anchor_deformer(&model, &AttachTarget::Body), Some(0));
    assert_eq!(resolve_anchor_deformer(&model, &AttachTarget::Head), Some(1));
    assert_eq!(
        resolve_anchor_with_custom(&model, &AttachTarget::Custom, Some("DeformerHead")),
        Some(1)
    );
    assert_eq!(
        resolve_anchor_with_custom(&model, &AttachTarget::Custom, Some("DoesNotExist")),
        None
    );
}

#[test]
fn arm_chain_resolves_fallback_when_shoulder_missing() {
    let mut model = Model::new();
    model.parameters.push(Parameter {
        id: "PARAM_ARM_R_ROTATE".into(),
        min: -30.0,
        max: 30.0,
        default: 0.0,
        repeat: false,
        decimals: 1,
        blend_shape: false,
    });
    model.parts.push(Part {
        id: "PartArmR".into(),
        parent_part: None,
        visible: true,
        enabled: true,
        binding: Binding::default(),
        draw_orders: vec![500.0],
        offscreen: None,
        blend_shapes: Vec::new(),
    });
    let rot_template = RotationData {
        base_angle: 0.0,
        opacities: vec![1.0],
        angles: vec![0.0],
        origins_x: vec![0.0],
        origins_y: vec![0.0],
        scales: vec![1.0],
        reflect_x: vec![false],
        reflect_y: vec![false],
    };
    // Index 0: decoy wrapper matching "ArmR" name/part without shoulder param
    model.deformers.push(Deformer {
        id: "DeformerArmRWrapper".into(),
        parent_part: Some(0),
        parent_deformer: None,
        visible: true,
        enabled: true,
        binding: Binding::default(),
        kind: DeformerKind::Rotation(rot_template.clone()),
        multiply: Vec::new(),
        screen: Vec::new(),
        blend_shapes: Vec::new(),
    });
    // Index 1: actual elbow deformer bound to PARAM_ARM_R_ROTATE
    model.deformers.push(Deformer {
        id: "DeformerElbowR".into(),
        parent_part: Some(0),
        parent_deformer: Some(0),
        visible: true,
        enabled: true,
        binding: Binding {
            axes: vec![BindingAxis {
                parameter: 0,
                keys: vec![0.0],
            }],
            curves: Vec::new(),
        },
        kind: DeformerKind::Rotation(rot_template),
        multiply: Vec::new(),
        screen: Vec::new(),
        blend_shapes: Vec::new(),
    });

    assert_eq!(resolve_anchor_deformer(&model, &AttachTarget::ArmR), Some(1));
    let chain = costume_core::inspect::resolve_arm_chain(&model, &AttachTarget::ArmR);
    assert_eq!(chain.top_deformer, Some(1));
    assert_eq!(chain.arm_part, Some(0));
}

#[test]
fn arm_r_multi_joint_sleeve_bends_at_elbow_and_roundtrips_moc3() {
    let mut model = Model::new();
    model.canvas = ayatsuri_format::model::Canvas {
        pixels_per_unit: 1.0,
        origin_x: 200.0,
        origin_y: 250.0,
        width: 400.0,
        height: 500.0,
    };
    model.parameters.push(Parameter {
        id: "PARAM_SHOULDER_R_ROTATE".into(),
        min: -30.0,
        max: 30.0,
        default: 0.0,
        repeat: false,
        decimals: 1,
        blend_shape: false,
    });
    model.parameters.push(Parameter {
        id: "PARAM_ARM_R_ROTATE".into(),
        min: -30.0,
        max: 45.0,
        default: 0.0,
        repeat: false,
        decimals: 1,
        blend_shape: false,
    });
    model.parts.push(Part {
        id: "PartArmR".into(),
        parent_part: None,
        visible: true,
        enabled: true,
        binding: Binding::default(),
        draw_orders: vec![400.0],
        offscreen: None,
        blend_shapes: Vec::new(),
    });

    // Deformer 0: Shoulder R at (-100, 0)
    model.deformers.push(Deformer {
        id: "DeformerShoulderR".into(),
        parent_part: Some(0),
        parent_deformer: None,
        visible: true,
        enabled: true,
        binding: Binding {
            axes: vec![BindingAxis {
                parameter: 0,
                keys: vec![-30.0, 0.0, 30.0],
            }],
            curves: Vec::new(),
        },
        kind: DeformerKind::Rotation(RotationData {
            base_angle: 0.0,
            opacities: vec![1.0, 1.0, 1.0],
            angles: vec![-30.0, 0.0, 30.0],
            origins_x: vec![-100.0, -100.0, -100.0],
            origins_y: vec![0.0, 0.0, 0.0],
            scales: vec![1.0, 1.0, 1.0],
            reflect_x: vec![false, false, false],
            reflect_y: vec![false, false, false],
        }),
        multiply: Vec::new(),
        screen: Vec::new(),
        blend_shapes: Vec::new(),
    });

    // Deformer 1: Elbow R child of Shoulder R at local (0, -100) -> world (-100, -100)
    model.deformers.push(Deformer {
        id: "DeformerElbowR".into(),
        parent_part: Some(0),
        parent_deformer: Some(0),
        visible: true,
        enabled: true,
        binding: Binding {
            axes: vec![BindingAxis {
                parameter: 1,
                keys: vec![-30.0, 0.0, 45.0],
            }],
            curves: Vec::new(),
        },
        kind: DeformerKind::Rotation(RotationData {
            base_angle: 0.0,
            opacities: vec![1.0, 1.0, 1.0],
            angles: vec![-30.0, 0.0, 45.0],
            origins_x: vec![0.0, 0.0, 0.0],
            origins_y: vec![-100.0, -100.0, -100.0],
            scales: vec![1.0, 1.0, 1.0],
            reflect_x: vec![false, false, false],
            reflect_y: vec![false, false, false],
        }),
        multiply: Vec::new(),
        screen: Vec::new(),
        blend_shapes: Vec::new(),
    });

    // Original forearm reference mesh under DeformerElbowR (local cuff around y = -100 from elbow)
    model.art_meshes.push(ayatsuri_format::model::ArtMesh {
        id: "BaseForearmR".into(),
        parent_part: Some(0),
        parent_deformer: Some(1),
        visible: true,
        enabled: true,
        texture: 0,
        flags: 0,
        blend: ayatsuri_format::model::Blend::NORMAL,
        vertex_count: 3,
        uvs: vec![0.0, 0.0, 1.0, 0.0, 0.5, 1.0],
        indices: vec![0, 1, 2],
        masks: Vec::new(),
        clip_group: None,
        clip_inherit: false,
        binding: Binding::default(),
        opacities: vec![1.0],
        draw_orders: vec![400.0],
        positions: vec![-10.0, 0.0, 10.0, 0.0, 0.0, -100.0],
        blend_shapes: Vec::new(),
        multiply: Vec::new(),
        screen: Vec::new(),
        skin: None,
    });

    let base_moc = ayatsuri_import::to_moc3(&model, ayatsuri_import::ExportVersion::V4_02)
        .expect("serialize synthetic base moc3");

    let mut rgba_map = std::collections::HashMap::new();
    // 64x200 vertical sleeve centered at (-100, -100) spanning y = 0 (shoulder) down to y = -200 (wrist cuff)
    rgba_map.insert("sleeve_r".into(), (64u32, 200u32, vec![255u8; 64 * 200 * 4]));

    let project = costume_core::project::CostumeProject {
        id: "arm_bend_test".into(),
        name: "Arm Bend Test".into(),
        base_model_dir: String::new(),
        hidden_part_ids: vec![],
        hidden_mesh_ids: vec![],
        custom_items: vec![costume_core::project::CostumeItem {
            id: "sleeve_r".into(),
            name: "Sleeve R".into(),
            source_png_path: String::new(),
            visible: true,
            transform: costume_core::project::ItemTransform {
                center_x: -100.0,
                center_y: -100.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_deg: 0.0,
            },
            attach_target: AttachTarget::ArmR,
            target_deformer_id: None,
            mesh_preset: costume_core::project::MeshPreset::Dense,
            draw_order_anchor: costume_core::project::DrawOrderAnchor::default(),
            opacity: 1.0,
            blend_mode: costume_core::project::ItemBlendMode::Normal,
            mirror_x: false,
        }],
        max_atlas_size: 2048,
        updated_at_epoch_ms: 0,
    };

    let modified =
        costume_core::pipeline::build_modified_model(&base_moc, 1, &project, &rgba_map)
            .expect("build modified model");
    let sleeve_idx = modified.model.art_meshes.len() - 1;
    let sleeve = &modified.model.art_meshes[sleeve_idx];
    assert_eq!(sleeve.parent_deformer, Some(0), "sleeve must parent to top shoulder deformer");
    assert!(
        sleeve.binding.axes.iter().any(|ax| ax.parameter == 1),
        "sleeve must bind elbow axis PARAM_ARM_R_ROTATE"
    );
    assert_eq!(sleeve.opacities.len(), sleeve.binding.keyform_count());
    assert_eq!(sleeve.draw_orders.len(), sleeve.binding.keyform_count());

    // Re-export V4_02 and re-parse to verify moc3 format validity.
    let exported = ayatsuri_import::to_moc3(
        &modified.model,
        ayatsuri_import::ExportVersion::V4_02,
    )
    .expect("export modified V4_02 moc3");
    let reparsed = from_moc3(&exported).expect("reparse exported moc3");

    let mut puppet = ayatsuri_core::Puppet::new(reparsed);
    puppet.set_value(0, 0.0);
    puppet.set_value(1, 0.0);
    puppet.update();
    let rest_pos = puppet.mesh_geometry(sleeve_idx).unwrap().positions.to_vec();

    // Find a top-of-sleeve vertex (near shoulder y ~ 0) and a bottom cuff vertex (near wrist y ~ -200).
    let (top_vi, _) = rest_pos
        .chunks_exact(2)
        .enumerate()
        .max_by(|(_, a), (_, b)| a[1].total_cmp(&b[1]))
        .unwrap();
    let (cuff_vi, _) = rest_pos
        .chunks_exact(2)
        .enumerate()
        .min_by(|(_, a), (_, b)| a[1].total_cmp(&b[1]))
        .unwrap();

    // Move ONLY elbow (PARAM_ARM_R_ROTATE = 45.0): upper shoulder cap stays stationary, cuff bends!
    puppet.set_value(0, 0.0);
    puppet.set_value(1, 45.0);
    puppet.update();
    assert!(
        puppet.drawables().any(|d| d.mesh == sleeve_idx && d.opacity > 0.5),
        "sleeve must remain visible at extreme elbow max"
    );
    let elbow_pos = puppet.mesh_geometry(sleeve_idx).unwrap().positions.to_vec();
    let top_disp = ((elbow_pos[top_vi * 2] - rest_pos[top_vi * 2]).powi(2)
        + (elbow_pos[top_vi * 2 + 1] - rest_pos[top_vi * 2 + 1]).powi(2))
    .sqrt();
    let cuff_disp = ((elbow_pos[cuff_vi * 2] - rest_pos[cuff_vi * 2]).powi(2)
        + (elbow_pos[cuff_vi * 2 + 1] - rest_pos[cuff_vi * 2 + 1]).powi(2))
    .sqrt();
    assert!(top_disp < 5.0, "shoulder cap must stay anchored when elbow moves, got {top_disp}");
    assert!(cuff_disp > 40.0, "sleeve cuff must swing with elbow rotation, got {cuff_disp}");

    // Move BOTH shoulder (30.0) and elbow (-30.0): sleeve must remain visible across full bounds.
    puppet.set_value(0, 30.0);
    puppet.set_value(1, -30.0);
    puppet.update();
    assert!(
        puppet.drawables().any(|d| d.mesh == sleeve_idx && d.opacity > 0.5),
        "sleeve must remain visible across combined shoulder+elbow bounds"
    );
}
