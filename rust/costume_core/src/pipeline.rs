use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ayatsuri_core::{Puppet, automesh};
use ayatsuri_core::edit::{self, Child};
use ayatsuri_format::model::{
    AlphaBlend, ArtMesh, Binding, BindingAxis, Blend, ColorBlend, DeformerKind, Model, Part, flags,
};
use ayatsuri_import::{ExportVersion, from_moc3, to_moc3};
use serde::Serialize;
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::CoreError;
use crate::atlas::{AtlasInput, decode_and_normalize_image, pack_atlas};
use crate::inspect::{resolve_anchor_with_custom, resolve_arm_chain};
use crate::project::{
    AttachTarget, CostumeItem, CostumeProject, DrawAnchorSide, ItemBlendMode, MeshPreset,
};

#[derive(Debug, Clone)]
pub struct ModifiedBundle {
    pub model: Model,
    pub base_texture_count: usize,
    pub atlas_pages_png: Vec<Vec<u8>>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub moc3_bytes: usize,
    pub texture_pages: Vec<String>,
    pub copied_motions: usize,
    pub custom_mesh_count: usize,
    pub warnings: Vec<String>,
}

fn automesh_params(preset: MeshPreset, w: u32, h: u32) -> automesh::Params {
    let (mut outline, mut inner) = match preset {
        MeshPreset::Light => (80.0f32, 80.0f32),
        MeshPreset::Standard => (50.0f32, 50.0f32),
        MeshPreset::Dense => (30.0f32, 30.0f32),
    };
    let min_side = w.min(h) as f32;
    if min_side < outline * 2.2 {
        let cap = (min_side * 0.4).max(8.0);
        outline = outline.min(cap);
        inner = inner.min(cap);
    }
    let margin = (min_side * 0.08).clamp(3.0, 14.0);
    automesh::Params {
        outline_spacing: outline,
        inner_spacing: inner,
        margin,
        inner_margin: margin,
        min_margin: (margin * 0.35).max(2.0),
        min_points: 10,
        threshold: 0,
        style: automesh::Style::Lattice,
    }
}

fn hide_parts_and_meshes(
    model: &mut Model,
    hidden_part_ids: &[String],
    hidden_mesh_ids: &[String],
) {
    let mut hidden_parts: HashSet<u32> = HashSet::new();
    let requested_parts: HashSet<&str> = hidden_part_ids.iter().map(String::as_str).collect();
    for (pi, part) in model.parts.iter().enumerate() {
        if requested_parts.contains(part.id.as_str()) {
            hidden_parts.insert(pi as u32);
        }
    }
    // Propagate part hiding down the part tree.
    let mut changed = true;
    while changed {
        changed = false;
        for (pi, part) in model.parts.iter().enumerate() {
            if let Some(parent) = part.parent_part
                && hidden_parts.contains(&parent)
                && hidden_parts.insert(pi as u32)
            {
                changed = true;
            }
        }
    }

    let requested_meshes: HashSet<&str> = hidden_mesh_ids.iter().map(String::as_str).collect();
    for mesh in &mut model.art_meshes {
        let in_hidden_part = mesh.parent_part.is_some_and(|p| hidden_parts.contains(&p));
        if in_hidden_part || requested_meshes.contains(mesh.id.as_str()) {
            mesh.visible = false;
            mesh.enabled = false;
            mesh.indices.clear();
            for op in &mut mesh.opacities {
                *op = 0.0;
            }
        }
    }
}

fn ensure_custom_part(model: &mut Model) -> u32 {
    if let Some(idx) = model.parts.iter().position(|p| p.id == "PartCustomCostume") {
        return idx as u32;
    }
    let idx = model.parts.len() as u32;
    model.parts.push(Part {
        id: "PartCustomCostume".to_string(),
        parent_part: None,
        visible: true,
        enabled: true,
        binding: Binding::default(),
        draw_orders: vec![500.0],
        offscreen: None,
        blend_shapes: Vec::new(),
    });
    idx
}

fn resolve_draw_order_and_beside(
    model: &Model,
    item: &CostumeItem,
    fallback_order: f32,
) -> (f32, Option<String>) {
    let anchor = &item.draw_order_anchor;
    if anchor.side == DrawAnchorSide::Exact {
        return (anchor.value.clamp(0.0, 1000.0), None);
    }
    let Some(part_id) = anchor.part_id.as_deref() else {
        return (anchor.value.clamp(0.0, 1000.0), None);
    };
    let Some(part_idx) = model.parts.iter().position(|p| p.id == part_id) else {
        return (fallback_order.clamp(0.0, 1000.0), None);
    };
    let part_u32 = part_idx as u32;

    let mut min_order = f32::MAX;
    let mut max_order = f32::MIN;
    let mut first_mesh_id: Option<String> = None;
    let mut last_mesh_id: Option<String> = None;

    for m in &model.art_meshes {
        if m.parent_part == Some(part_u32) {
            for &o in &m.draw_orders {
                if o < min_order {
                    min_order = o;
                    first_mesh_id = Some(m.id.clone());
                }
                if o > max_order {
                    max_order = o;
                    last_mesh_id = Some(m.id.clone());
                }
            }
        }
    }

    if min_order > max_order {
        return (fallback_order.clamp(0.0, 1000.0), None);
    }

    match anchor.side {
        DrawAnchorSide::Before => ((min_order - 2.0).clamp(0.0, 1000.0), first_mesh_id),
        DrawAnchorSide::After => ((max_order + 2.0).clamp(0.0, 1000.0), last_mesh_id),
        DrawAnchorSide::Exact => (anchor.value.clamp(0.0, 1000.0), None),
    }
}

fn sanitize_mesh_id(model: &Model, item_id: &str) -> String {
    let mut base: String = item_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if base.is_empty() {
        base = "CustomItem".to_string();
    }
    let candidate = format!("ArtMesh_{base}");
    if !model.art_meshes.iter().any(|m| m.id == candidate) {
        return candidate;
    }
    edit::free_mesh_id(model)
}

struct BakedArmMesh {
    parent_deformer: Option<usize>,
    binding: Binding,
    positions: Vec<f32>,
    opacities: Vec<f32>,
    draw_orders: Vec<f32>,
}

fn to_local_deformer(
    puppet: &Puppet,
    deformer: Option<usize>,
    world: (f32, f32),
) -> (f32, f32) {
    let Some(d) = deformer else {
        return world;
    };
    let fwd = |x: f32, y: f32| puppet.deformer_point(d, x, y);
    let mut p = match puppet.model().deformers.get(d).map(|def| &def.kind) {
        Some(DeformerKind::Warp(_)) => (0.5, 0.5),
        _ => (0.0, 0.0),
    };
    for _ in 0..40 {
        let (fx, fy) = fwd(p.0, p.1);
        let (ex, ey) = (world.0 - fx, world.1 - fy);
        if ex.abs() + ey.abs() < 1e-6 {
            break;
        }
        let h = 1e-3;
        let (ax, ay) = fwd(p.0 + h, p.1);
        let (bx, by) = fwd(p.0, p.1 + h);
        let (j00, j10, j01, j11) =
            ((ax - fx) / h, (ay - fy) / h, (bx - fx) / h, (by - fy) / h);
        let det = j00 * j11 - j01 * j10;
        if det.abs() < 1e-12 || !det.is_finite() {
            break;
        }
        let dx = (j11 * ex - j01 * ey) / det;
        let dy = (-j10 * ex + j00 * ey) / det;
        p = (p.0 + dx, p.1 + dy);
    }
    if p.0.is_finite() && p.1.is_finite() {
        p
    } else {
        world
    }
}

fn create_rest_puppet(model: &Model) -> Puppet {
    let mut puppet = Puppet::new(model.clone());
    for (i, param) in model.parameters.iter().enumerate() {
        let def = param.default.clamp(param.min, param.max);
        puppet.set_value(i, def);
    }
    puppet.update();
    puppet
}

fn reset_puppet_to_defaults(puppet: &mut Puppet, model: &Model) {
    for (i, param) in model.parameters.iter().enumerate() {
        let def = param.default.clamp(param.min, param.max);
        puppet.set_value(i, def);
    }
}

fn joint_rest_world(puppet: &Puppet, model: &Model, di: usize) -> (f32, f32) {
    match model.deformers.get(di).map(|d| &d.kind) {
        Some(DeformerKind::Warp(_)) => puppet.deformer_point(di, 0.5, 0.5),
        _ => puppet.deformer_point(di, 0.0, 0.0),
    }
}

fn is_motion_arm_mesh_param(param_id: &str) -> bool {
    let norm: String = param_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if [
        "toggle", "switch", "display", "show", "hide", "visible", "opacity", "pose", "mode",
        "type", "variant", "cloth", "outfit", "item",
    ]
    .iter()
    .any(|tok| norm.contains(tok))
    {
        return false;
    }
    ["arm", "shoulder", "elbow", "wrist", "hand", "sleeve"]
        .iter()
        .any(|tok| norm.contains(tok))
}

fn build_axis_keys(
    min: f32,
    default: f32,
    max: f32,
    extra: &[f32],
    cap: usize,
) -> Vec<f32> {
    let lo = min.min(max);
    let hi = min.max(max);
    let mid = default.clamp(lo, hi);
    let mut keys = vec![lo, mid, hi];
    let sort_dedup = |list: &mut Vec<f32>| {
        list.sort_by(|a, b| a.total_cmp(b));
        list.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    };
    sort_dedup(&mut keys);

    for &k in extra {
        if keys.len() >= cap {
            break;
        }
        let ck = k.clamp(lo, hi);
        if !keys.iter().any(|&ex| (ex - ck).abs() < 1e-4) {
            keys.push(ck);
            sort_dedup(&mut keys);
        }
    }

    let min_span = ((hi - lo) * 0.05).max(1e-3);
    while keys.len() < cap {
        let mut best_span: Option<(usize, f32)> = None;
        for (idx, win) in keys.windows(2).enumerate() {
            if let (Some(&a), Some(&b)) = (win.first(), win.get(1)) {
                let span = b - a;
                if span > min_span && best_span.is_none_or(|(_, bs)| span > bs) {
                    best_span = Some((idx, span));
                }
            }
        }
        let Some((idx, _)) = best_span else {
            break;
        };
        if let (Some(&a), Some(&b)) = (keys.get(idx), keys.get(idx + 1)) {
            keys.insert(idx + 1, (a + b) * 0.5);
        } else {
            break;
        }
    }

    // Guarantee exact boundary & default keys are present after dedup.
    if let Some(first) = keys.first_mut() {
        *first = lo;
    }
    if let Some(last) = keys.last_mut() {
        *last = hi;
    }
    keys
}

fn try_bake_arm_binding(
    base_model: &Model,
    target: &AttachTarget,
    world_points: &[(f32, f32)],
    opacity: f32,
    draw_order: f32,
) -> Option<BakedArmMesh> {
    if world_points.is_empty() || base_model.parameters.is_empty() {
        return None;
    }
    let chain = resolve_arm_chain(base_model, target);
    if chain.top_deformer.is_none() && chain.joints.is_empty() && chain.arm_part.is_none() {
        return None;
    }

    let mut top_and_ancestor_params: HashSet<usize> = HashSet::new();
    let mut cur = chain.top_deformer;
    let mut hops = 0usize;
    while let Some(di) = cur
        && hops < base_model.deformers.len()
    {
        if let Some(def) = base_model.deformers.get(di) {
            for ax in &def.binding.axes {
                top_and_ancestor_params.insert(ax.parameter as usize);
            }
            cur = def.parent_deformer.map(|p| p as usize);
        } else {
            break;
        }
        hops += 1;
    }

    let mut param_extra_keys: HashMap<usize, Vec<f32>> = HashMap::new();
    let mut deformer_params: Vec<usize> = Vec::new();
    for &di in &chain.joints {
        if Some(di) == chain.top_deformer {
            continue;
        }
        if let Some(def) = base_model.deformers.get(di) {
            for ax in &def.binding.axes {
                let pi = ax.parameter as usize;
                let valid = base_model
                    .parameters
                    .get(pi)
                    .is_some_and(|p| !p.blend_shape && (p.max - p.min).abs() > 1e-4);
                if !valid || top_and_ancestor_params.contains(&pi) {
                    continue;
                }
                if !deformer_params.contains(&pi) {
                    deformer_params.push(pi);
                }
                param_extra_keys
                    .entry(pi)
                    .or_default()
                    .extend_from_slice(&ax.keys);
            }
        }
    }

    let arm_meshes: Vec<usize> = base_model
        .art_meshes
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            if !m.visible || !m.enabled || m.indices.is_empty() {
                return false;
            }
            if let Some(ap) = chain.arm_part {
                m.parent_part == Some(ap as u32)
            } else {
                m.parent_deformer
                    .is_some_and(|pd| chain.joints.contains(&(pd as usize)))
            }
        })
        .map(|(mi, _)| mi)
        .collect();

    let mut mesh_params: Vec<usize> = Vec::new();
    for &mi in &arm_meshes {
        let Some(mesh) = base_model.art_meshes.get(mi) else {
            continue;
        };
        let has_zero_opacity = mesh.opacities.iter().any(|&o| o <= 0.05);
        let has_visible_opacity = mesh.opacities.iter().any(|&o| o > 0.1);
        if has_zero_opacity && has_visible_opacity {
            continue;
        }
        for ax in &mesh.binding.axes {
            let pi = ax.parameter as usize;
            let Some(param) = base_model.parameters.get(pi) else {
                continue;
            };
            if param.blend_shape
                || (param.max - param.min).abs() <= 1e-4
                || top_and_ancestor_params.contains(&pi)
                || deformer_params.contains(&pi)
            {
                continue;
            }
            if !is_motion_arm_mesh_param(&param.id) {
                continue;
            }
            if !mesh_params.contains(&pi) {
                mesh_params.push(pi);
            }
            param_extra_keys
                .entry(pi)
                .or_default()
                .extend_from_slice(&ax.keys);
        }
    }

    if deformer_params.is_empty() && mesh_params.is_empty() {
        return None;
    }

    let rest_puppet = create_rest_puppet(base_model);

    // Sample visible rest arm vertices (for mesh-driven fallback & parameter displacement probing).
    let mut raw_samples: Vec<(usize, usize)> = Vec::new();
    for &mi in &arm_meshes {
        if rest_puppet.mesh_geometry(mi).is_none() {
            continue;
        }
        if let Some(m) = base_model.art_meshes.get(mi) {
            for vi in 0..(m.vertex_count as usize) {
                raw_samples.push((mi, vi));
            }
        }
    }
    let sample_stride = (raw_samples.len() / 200).max(1);
    let arm_samples: Vec<(usize, usize)> = raw_samples
        .into_iter()
        .step_by(sample_stride)
        .take(200)
        .collect();

    let joint_pivots: Vec<(usize, (f32, f32))> = chain
        .joints
        .iter()
        .filter_map(|&di| {
            let p = joint_rest_world(&rest_puppet, base_model, di);
            (p.0.is_finite() && p.1.is_finite()).then_some((di, p))
        })
        .collect();

    // Score candidate parameters by actual spatial displacement.
    let mut probe_puppet = create_rest_puppet(base_model);
    let mut scored_params: Vec<(usize, bool, f32)> = Vec::new();
    for (&pi, is_def) in deformer_params
        .iter()
        .map(|p| (p, true))
        .chain(mesh_params.iter().map(|p| (p, false)))
    {
        let Some(param) = base_model.parameters.get(pi) else {
            continue;
        };
        let mut max_disp = 0.0f32;
        for test_val in [param.min, param.max] {
            reset_puppet_to_defaults(&mut probe_puppet, base_model);
            probe_puppet.set_value(pi, test_val);
            probe_puppet.update();

            if is_def {
                for &(di, rest_p) in &joint_pivots {
                    if Some(di) == chain.top_deformer {
                        continue;
                    }
                    let probe_offsets = [(0.0f32, 0.0f32), (0.0, -80.0), (80.0, 0.0)];
                    for (ox, oy) in probe_offsets {
                        let w0 = (rest_p.0 + ox, rest_p.1 + oy);
                        let loc = to_local_deformer(&rest_puppet, Some(di), w0);
                        let w1 = probe_puppet.deformer_point(di, loc.0, loc.1);
                        let d = ((w1.0 - w0.0).powi(2) + (w1.1 - w0.1).powi(2)).sqrt();
                        if d.is_finite() {
                            max_disp = max_disp.max(d);
                        }
                    }
                }
            }
            for &(mi, vi) in &arm_samples {
                if let (Some(g0), Some(g1)) =
                    (rest_puppet.mesh_geometry(mi), probe_puppet.mesh_geometry(mi))
                {
                    let off = vi * 2;
                    if let (Some(&x0), Some(&y0), Some(&x1), Some(&y1)) = (
                        g0.positions.get(off),
                        g0.positions.get(off + 1),
                        g1.positions.get(off),
                        g1.positions.get(off + 1),
                    ) {
                        let d = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                        if d.is_finite() {
                            max_disp = max_disp.max(d);
                        }
                    }
                }
            }
        }
        if max_disp > 1.0 {
            scored_params.push((pi, is_def, max_disp));
        }
    }

    if scored_params.is_empty() {
        return None;
    }

    scored_params.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.total_cmp(&a.2))
            .then_with(|| a.0.cmp(&b.0))
    });
    if scored_params.len() > 2 {
        let keep_third = scored_params.get(2).is_some_and(|x| x.2 > 5.0);
        scored_params.truncate(if keep_third { 3 } else { 2 });
    }

    let axis_caps: &[usize] = match scored_params.len() {
        1 => &[9],
        2 => &[7, 5],
        _ => &[4, 4, 4],
    };

    let mut axes = Vec::with_capacity(scored_params.len());
    for (idx, &(pi, _, _)) in scored_params.iter().enumerate() {
        let Some(param) = base_model.parameters.get(pi) else {
            continue;
        };
        let cap = axis_caps.get(idx).copied().unwrap_or(4);
        let extra = param_extra_keys.get(&pi).map(Vec::as_slice).unwrap_or(&[]);
        let keys = build_axis_keys(param.min, param.default, param.max, extra, cap);
        axes.push(BindingAxis {
            parameter: pi as u32,
            keys,
        });
    }

    let binding = Binding {
        axes,
        curves: Vec::new(),
    };
    let keyform_count = binding.keyform_count();
    if keyform_count <= 1 {
        return None;
    }

    // Build monotonic bone-segment chain along the arm when all chosen axes come from deformers.
    let all_axes_from_deformers = scored_params.iter().all(|x| x.1);
    let mut active_joints: Vec<(usize, (f32, f32))> = Vec::new();
    if let (Some(&(_, p_first)), Some(&(_, p_last))) = (joint_pivots.first(), joint_pivots.last()) {
        let dx = p_last.0 - p_first.0;
        let dy = p_last.1 - p_first.1;
        let len = (dx * dx + dy * dy).sqrt();
        let arm_dir = if len > 10.0 {
            (dx / len, dy / len)
        } else if !arm_samples.is_empty() {
            let mut sum_x = 0.0f32;
            let mut sum_y = 0.0f32;
            let mut cnt = 0.0f32;
            for &(mi, vi) in &arm_samples {
                if let Some(g) = rest_puppet.mesh_geometry(mi)
                    && let (Some(&x), Some(&y)) = (g.positions.get(vi * 2), g.positions.get(vi * 2 + 1))
                {
                    sum_x += x;
                    sum_y += y;
                    cnt += 1.0;
                }
            }
            if cnt > 0.0 {
                let vx = sum_x / cnt - p_first.0;
                let vy = sum_y / cnt - p_first.1;
                let vlen = (vx * vx + vy * vy).sqrt();
                if vlen > 10.0 {
                    (vx / vlen, vy / vlen)
                } else {
                    (0.0, -1.0)
                }
            } else {
                (0.0, -1.0)
            }
        } else {
            (0.0, -1.0)
        };

        for &(di, pj) in &joint_pivots {
            if let Some(&(_, prev_p)) = active_joints.last() {
                let proj = (pj.0 - prev_p.0) * arm_dir.0 + (pj.1 - prev_p.1) * arm_dir.1;
                let dist = ((pj.0 - prev_p.0).powi(2) + (pj.1 - prev_p.1).powi(2)).sqrt();
                let is_last = Some(&(di, pj)) == joint_pivots.last();
                if proj > 15.0 || (is_last && dist > 15.0) {
                    active_joints.push((di, pj));
                }
            } else {
                active_joints.push((di, pj));
            }
        }
    }

    let use_lbs = all_axes_from_deformers && active_joints.len() >= 2;
    if !use_lbs && arm_samples.is_empty() {
        return None;
    }

    let top_deformer = chain.top_deformer;
    let rest_in_top: Vec<(f32, f32)> = world_points
        .iter()
        .map(|&wp| to_local_deformer(&rest_puppet, top_deformer, wp))
        .collect();

    let mut positions_flat = Vec::with_capacity(keyform_count * world_points.len() * 2);
    let mut pose_puppet = create_rest_puppet(base_model);

    if use_lbs {
        let joint_count = active_joints.len();
        let mut vertex_weights: Vec<Vec<f32>> = Vec::with_capacity(world_points.len());
        let mut vertex_rest_locals: Vec<Vec<(f32, f32)>> = Vec::with_capacity(world_points.len());

        for &wp in world_points {
            let mut w = vec![0.0f32; joint_count];
            if let Some(first_w) = w.first_mut() {
                *first_w = 1.0;
            }
            for k in 1..joint_count {
                if let (Some(&(_, p_prev)), Some(&(_, p_curr))) =
                    (active_joints.get(k - 1), active_joints.get(k))
                {
                    let sx = p_curr.0 - p_prev.0;
                    let sy = p_curr.1 - p_prev.1;
                    let seg_len = (sx * sx + sy * sy).sqrt().max(1e-3);
                    let ux = sx / seg_len;
                    let uy = sy / seg_len;
                    let along = (wp.0 - p_curr.0) * ux + (wp.1 - p_curr.1) * uy;
                    let radius = (seg_len * 0.35).clamp(15.0, 90.0);
                    let s = ((along + radius) / (2.0 * radius)).clamp(0.0, 1.0);
                    let blend = s * s * (3.0 - 2.0 * s);
                    let prev_w = w.get(k - 1).copied().unwrap_or(0.0);
                    let transfer = prev_w * blend;
                    if let Some(pw) = w.get_mut(k - 1) {
                        *pw -= transfer;
                    }
                    if let Some(cw) = w.get_mut(k) {
                        *cw += transfer;
                    }
                }
            }
            vertex_weights.push(w);

            let locals: Vec<(f32, f32)> = active_joints
                .iter()
                .map(|&(ji, _)| to_local_deformer(&rest_puppet, Some(ji), wp))
                .collect();
            vertex_rest_locals.push(locals);
        }

        for kf in 0..keyform_count {
            reset_puppet_to_defaults(&mut pose_puppet, base_model);
            let mut rem = kf;
            for ax in &binding.axes {
                let len = ax.keys.len().max(1);
                let ki = rem % len;
                rem /= len;
                if let Some(&val) = ax.keys.get(ki) {
                    pose_puppet.set_value(ax.parameter as usize, val);
                }
            }
            pose_puppet.update();

            for (vi, (weights, locals)) in vertex_weights
                .iter()
                .zip(vertex_rest_locals.iter())
                .enumerate()
            {
                let mut sum_x = 0.0f32;
                let mut sum_y = 0.0f32;
                let mut w_sum = 0.0f32;
                for ((&(ji, _), &w), &loc) in active_joints
                    .iter()
                    .zip(weights.iter())
                    .zip(locals.iter())
                {
                    if w <= 1e-6 {
                        continue;
                    }
                    let world_pose = pose_puppet.deformer_point(ji, loc.0, loc.1);
                    let top_pose = to_local_deformer(&pose_puppet, top_deformer, world_pose);
                    if top_pose.0.is_finite() && top_pose.1.is_finite() {
                        sum_x += w * top_pose.0;
                        sum_y += w * top_pose.1;
                        w_sum += w;
                    }
                }
                let fallback = rest_in_top.get(vi).copied().unwrap_or((0.0, 0.0));
                if w_sum > 1e-5 {
                    positions_flat.push(sum_x / w_sum);
                    positions_flat.push(sum_y / w_sum);
                } else {
                    positions_flat.push(fallback.0);
                    positions_flat.push(fallback.1);
                }
            }
        }
    } else {
        // IDW deformation transfer from original arm meshes in `top_deformer` local space.
        let mut sample_rest_world: Vec<(f32, f32)> = Vec::with_capacity(arm_samples.len());
        let mut valid_samples: Vec<(usize, usize)> = Vec::with_capacity(arm_samples.len());
        for &(mi, vi) in &arm_samples {
            if let Some(g) = rest_puppet.mesh_geometry(mi)
                && let (Some(&x), Some(&y)) = (g.positions.get(vi * 2), g.positions.get(vi * 2 + 1))
                && x.is_finite()
                && y.is_finite()
            {
                valid_samples.push((mi, vi));
                sample_rest_world.push((x, y));
            }
        }
        if valid_samples.is_empty() {
            return None;
        }
        let sample_rest_top: Vec<(f32, f32)> = sample_rest_world
            .iter()
            .map(|&sw| to_local_deformer(&rest_puppet, top_deformer, sw))
            .collect();

        const K_NEIGHBORS: usize = 8;
        const SIGMA_SQ: f32 = 40.0 * 40.0;
        let mut vertex_neighbors: Vec<Vec<(usize, f32)>> = Vec::with_capacity(world_points.len());
        for &wp in world_points {
            let mut dists: Vec<(usize, f32)> = sample_rest_world
                .iter()
                .enumerate()
                .map(|(si, &sp)| {
                    let dx = wp.0 - sp.0;
                    let dy = wp.1 - sp.1;
                    (si, dx * dx + dy * dy)
                })
                .collect();
            dists.sort_by(|a, b| a.1.total_cmp(&b.1));
            dists.truncate(K_NEIGHBORS);
            let mut weights: Vec<(usize, f32)> = dists
                .into_iter()
                .map(|(si, d2)| (si, 1.0 / (d2 + SIGMA_SQ)))
                .collect();
            let total_w: f32 = weights.iter().map(|x| x.1).sum();
            if total_w > 0.0 {
                for (_, w) in &mut weights {
                    *w /= total_w;
                }
            }
            vertex_neighbors.push(weights);
        }

        for kf in 0..keyform_count {
            reset_puppet_to_defaults(&mut pose_puppet, base_model);
            let mut rem = kf;
            for ax in &binding.axes {
                let len = ax.keys.len().max(1);
                let ki = rem % len;
                rem /= len;
                if let Some(&val) = ax.keys.get(ki) {
                    pose_puppet.set_value(ax.parameter as usize, val);
                }
            }
            pose_puppet.update();

            let mut sample_deltas: Vec<(f32, f32)> = Vec::with_capacity(valid_samples.len());
            for (si, &(mi, vi)) in valid_samples.iter().enumerate() {
                let rest_top = sample_rest_top.get(si).copied().unwrap_or((0.0, 0.0));
                let delta = if let Some(g) = pose_puppet.mesh_geometry(mi)
                    && let (Some(&x), Some(&y)) =
                        (g.positions.get(vi * 2), g.positions.get(vi * 2 + 1))
                {
                    let pose_top = to_local_deformer(&pose_puppet, top_deformer, (x, y));
                    (pose_top.0 - rest_top.0, pose_top.1 - rest_top.1)
                } else {
                    (0.0, 0.0)
                };
                sample_deltas.push(delta);
            }

            for (vi, neighbors) in vertex_neighbors.iter().enumerate() {
                let base_top = rest_in_top.get(vi).copied().unwrap_or((0.0, 0.0));
                let mut dx = 0.0f32;
                let mut dy = 0.0f32;
                for &(si, w) in neighbors {
                    if let Some(&(sdx, sdy)) = sample_deltas.get(si) {
                        dx += w * sdx;
                        dy += w * sdy;
                    }
                }
                positions_flat.push(base_top.0 + dx);
                positions_flat.push(base_top.1 + dy);
            }
        }
    }

    if positions_flat.len() != keyform_count.saturating_mul(world_points.len() * 2) {
        return None;
    }

    Some(BakedArmMesh {
        parent_deformer: top_deformer,
        binding,
        positions: positions_flat,
        opacities: vec![opacity.clamp(0.0, 1.0); keyform_count],
        draw_orders: vec![draw_order; keyform_count],
    })
}

pub fn build_modified_model(
    base_moc3: &[u8],
    base_texture_count: usize,
    project: &CostumeProject,
    item_rgba: &HashMap<String, (u32, u32, Vec<u8>)>,
) -> Result<ModifiedBundle, CoreError> {
    let mut model = from_moc3(base_moc3)?;
    let has_auto_arm_item = project.custom_items.iter().any(|it| {
        it.visible
            && matches!(it.attach_target, AttachTarget::ArmL | AttachTarget::ArmR)
            && it
                .target_deformer_id
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
    });
    let base_model = has_auto_arm_item.then(|| model.clone());
    hide_parts_and_meshes(&mut model, &project.hidden_part_ids, &project.hidden_mesh_ids);

    let inferred_base_tex = model
        .art_meshes
        .iter()
        .map(|m| m.texture as usize + 1)
        .max()
        .unwrap_or(1)
        .max(base_texture_count);

    let active_items: Vec<&CostumeItem> =
        project.custom_items.iter().filter(|it| it.visible).collect();

    if active_items.is_empty() {
        let warnings = ayatsuri_import::export_warnings(&model, ExportVersion::V4_02);
        return Ok(ModifiedBundle {
            model,
            base_texture_count: inferred_base_tex,
            atlas_pages_png: Vec::new(),
            warnings,
        });
    }

    let mut atlas_inputs: Vec<AtlasInput<'_>> = Vec::with_capacity(active_items.len());
    for item in &active_items {
        let (w, h, rgba) = item_rgba.get(&item.id).ok_or_else(|| {
            CoreError::InvalidState(format!("Missing RGBA buffer for item '{}'", item.id))
        })?;
        let has_alpha = rgba.chunks_exact(4).any(|px| px.get(3).copied().unwrap_or(0) > 0);
        if !has_alpha {
            return Err(CoreError::EmptyAlpha(item.name.clone()));
        }
        atlas_inputs.push(AtlasInput {
            id: &item.id,
            rgba,
            width: *w,
            height: *h,
        });
    }

    const CUSTOM_ATLAS_PADDING: u32 = 8;
    let max_atlas = project.max_atlas_size.clamp(512, 4096);
    let packed = pack_atlas(&atlas_inputs, max_atlas, CUSTOM_ATLAS_PADDING)?;
    let custom_part_idx = ensure_custom_part(&mut model);
    let ppu = if model.canvas.pixels_per_unit > 0.0 {
        model.canvas.pixels_per_unit
    } else {
        1.0
    };

    for (order_idx, (item, placement)) in
        active_items.iter().zip(packed.placements.iter()).enumerate()
    {
        let (w, h, rgba) = item_rgba
            .get(&item.id)
            .ok_or_else(|| CoreError::InvalidState("Missing RGBA during meshing".into()))?;
        let alpha: Vec<u8> =
            rgba.chunks_exact(4).map(|px| px.get(3).copied().unwrap_or(0)).collect();
        let params = automesh_params(item.mesh_preset, *w, *h);
        let generated = automesh::generate(&alpha, *w as usize, *h as usize, &params);

        let (points, indices_flat): (Vec<(f32, f32)>, Vec<u16>) =
            if generated.triangles.is_empty() || generated.points.len() >= u16::MAX as usize {
                (
                    vec![
                        (0.0, 0.0),
                        (*w as f32, 0.0),
                        (*w as f32, *h as f32),
                        (0.0, *h as f32),
                    ],
                    vec![0, 1, 2, 0, 2, 3],
                )
            } else {
                (
                    generated.points,
                    generated.triangles.into_iter().flat_map(|t| t.into_iter()).collect(),
                )
            };

        let mut positions = Vec::with_capacity(points.len() * 2);
        let mut world_points = Vec::with_capacity(points.len());
        let mut uvs = Vec::with_capacity(points.len() * 2);

        let rad = item.transform.rotation_deg.to_radians();
        let (sin_r, cos_r) = rad.sin_cos();
        let half_w = *w as f32 * 0.5;
        let half_h = *h as f32 * 0.5;

        for (px, py) in points {
            let mut lx = (px - half_w) * item.transform.scale_x / ppu;
            if item.mirror_x {
                lx = -lx;
            }
            let ly = (py - half_h) * item.transform.scale_y / ppu;
            let mx = item.transform.center_x + lx * cos_r - ly * sin_r;
            let my = item.transform.center_y + lx * sin_r + ly * cos_r;
            positions.push(mx);
            positions.push(my);
            world_points.push((mx, my));

            // Clamp within padded slot to stay safely inside transparent margin without neighbor bleed.
            let cpx = px.clamp(-2.0, *w as f32 + 2.0);
            let cpy = py.clamp(-2.0, *h as f32 + 2.0);
            let u = ((placement.x as f32 + cpx) / placement.page_width as f32).clamp(0.0, 1.0);
            let v = ((placement.y as f32 + cpy) / placement.page_height as f32).clamp(0.0, 1.0);
            uvs.push(u);
            uvs.push(v);
        }

        let (blend, legacy_flag) = match item.blend_mode {
            ItemBlendMode::Normal => (Blend::NORMAL, 0u8),
            ItemBlendMode::Add => (
                Blend {
                    color: ColorBlend::AddCompatible,
                    alpha: AlphaBlend::Over,
                },
                flags::BLEND_ADDITIVE,
            ),
            ItemBlendMode::Multiply => (
                Blend {
                    color: ColorBlend::MultiplyCompatible,
                    alpha: AlphaBlend::Over,
                },
                flags::BLEND_MULTIPLICATIVE,
            ),
        };

        let (draw_order, beside) =
            resolve_draw_order_and_beside(&model, item, 510.0 + order_idx as f32);

        let is_auto_arm = matches!(item.attach_target, AttachTarget::ArmL | AttachTarget::ArmR)
            && item
                .target_deformer_id
                .as_deref()
                .is_none_or(|s| s.trim().is_empty());

        let baked_arm = if is_auto_arm
            && let Some(orig_model) = base_model.as_ref()
        {
            try_bake_arm_binding(
                orig_model,
                &item.attach_target,
                &world_points,
                item.opacity,
                draw_order,
            )
        } else {
            None
        };

        let (art_mesh, post_parent_deformer) = if let Some(baked) = baked_arm {
            let valid_parent = baked
                .parent_deformer
                .filter(|&d| d < model.deformers.len())
                .map(|d| d as u32);
            (
                ArtMesh {
                    id: sanitize_mesh_id(&model, &item.id),
                    parent_part: Some(custom_part_idx),
                    parent_deformer: valid_parent,
                    visible: true,
                    enabled: true,
                    texture: (inferred_base_tex + placement.page_index) as u32,
                    flags: legacy_flag | flags::DOUBLE_SIDED,
                    blend,
                    vertex_count: world_points.len() as u32,
                    uvs,
                    indices: indices_flat,
                    masks: Vec::new(),
                    clip_group: None,
                    clip_inherit: false,
                    binding: baked.binding,
                    opacities: baked.opacities,
                    draw_orders: baked.draw_orders,
                    positions: baked.positions,
                    blend_shapes: Vec::new(),
                    multiply: Vec::new(),
                    screen: Vec::new(),
                    skin: None,
                },
                None,
            )
        } else {
            let target_deformer = resolve_anchor_with_custom(
                &model,
                &item.attach_target,
                item.target_deformer_id.as_deref(),
            );
            (
                ArtMesh {
                    id: sanitize_mesh_id(&model, &item.id),
                    parent_part: Some(custom_part_idx),
                    parent_deformer: None,
                    visible: true,
                    enabled: true,
                    texture: (inferred_base_tex + placement.page_index) as u32,
                    flags: legacy_flag | flags::DOUBLE_SIDED,
                    blend,
                    vertex_count: world_points.len() as u32,
                    uvs,
                    indices: indices_flat,
                    masks: Vec::new(),
                    clip_group: None,
                    clip_inherit: false,
                    binding: Binding::default(),
                    opacities: vec![item.opacity.clamp(0.0, 1.0)],
                    draw_orders: vec![draw_order],
                    positions,
                    blend_shapes: Vec::new(),
                    multiply: Vec::new(),
                    screen: Vec::new(),
                    skin: None,
                },
                target_deformer,
            )
        };

        let new_mesh_idx = edit::insert_art_mesh(&mut model, art_mesh, None, beside.as_deref());
        let rounded = draw_order.round() as i32;
        for g in &mut model.draw_groups {
            g.min_order = g.min_order.min(rounded);
            g.max_order = g.max_order.max(rounded);
        }

        if let Some(def_idx) = post_parent_deformer {
            edit::set_parent(&mut model, Child::Mesh(new_mesh_idx), Some(def_idx));
        }
    }

    let warnings = ayatsuri_import::export_warnings(&model, ExportVersion::V4_02);
    Ok(ModifiedBundle {
        model,
        base_texture_count: inferred_base_tex,
        atlas_pages_png: packed.pages_png,
        warnings,
    })
}

pub fn load_project_items_rgba(
    project: &CostumeProject,
) -> Result<HashMap<String, (u32, u32, Vec<u8>)>, CoreError> {
    let mut map = HashMap::new();
    let max_atlas = project.max_atlas_size.clamp(512, 4096);
    // Reserve 8px padding on each side so normalized items always fit on a page of size `max_atlas`.
    let max_item_side = max_atlas.saturating_sub(16).max(64);
    for item in &project.custom_items {
        if !item.visible {
            continue;
        }
        let bytes = fs::read(&item.source_png_path)?;
        let (w, h, rgba) = decode_and_normalize_image(&bytes, max_item_side)?;
        map.insert(item.id.clone(), (w, h, rgba));
    }
    Ok(map)
}

pub fn find_model3_json(base_dir: &Path) -> Result<PathBuf, CoreError> {
    let candidate = base_dir.join("Character.model3.json");
    if candidate.is_file() {
        return Ok(candidate);
    }
    for entry in fs::read_dir(base_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file()
            && p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".model3.json"))
        {
            return Ok(p);
        }
    }
    Err(CoreError::InvalidState(format!(
        "No *.model3.json found in {}",
        base_dir.display()
    )))
}

fn find_file_in_dir_ci(dir: &Path, target_name: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && name.eq_ignore_ascii_case(target_name)
            {
                return Some(path);
            }
        } else if path.is_dir() {
            subdirs.push(path);
        }
    }
    for sub in subdirs {
        if let Some(found) = find_file_in_dir_ci(&sub, target_name, depth - 1) {
            return Some(found);
        }
    }
    None
}

pub fn resolve_safe_rel_path(base_dir: &Path, rel: &str) -> Result<PathBuf, CoreError> {
    let norm = rel.replace('\\', "/");
    let joined = base_dir.join(&norm);
    if joined.is_file() {
        return Ok(joined);
    }
    // Fallback for flattened or re-zipped models where e.g. `textures/texture_00.png` sits in root.
    if !norm.contains("..")
        && let Some(fname) = Path::new(&norm).file_name().and_then(|n| n.to_str())
        && let Some(found) = find_file_in_dir_ci(base_dir, fname, 4)
    {
        return Ok(found);
    }
    Err(CoreError::InvalidState(format!(
        "Referenced file '{}' not found from {}",
        rel,
        base_dir.display()
    )))
}

pub fn export_costume_zip(
    base_dir: &Path,
    project: &CostumeProject,
    out_zip_path: &Path,
) -> Result<ExportReport, CoreError> {
    let model3_path = find_model3_json(base_dir)?;
    let model3_raw = fs::read_to_string(&model3_path)?;
    let mut model3_json: serde_json::Value = serde_json::from_str(&model3_raw)?;

    let moc_rel = model3_json
        .get("FileReferences")
        .and_then(|fr| fr.get("Moc"))
        .and_then(|v| v.as_str())
        .unwrap_or("Character.moc3")
        .to_string();
    let moc_path = resolve_safe_rel_path(base_dir, &moc_rel)?;
    let base_moc_bytes = fs::read(&moc_path)?;

    let base_tex_rels: Vec<String> = model3_json
        .get("FileReferences")
        .and_then(|fr| fr.get("Textures"))
        .and_then(|arr| arr.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();

    let item_rgba = load_project_items_rgba(project)?;
    let modified =
        build_modified_model(&base_moc_bytes, base_tex_rels.len().max(1), project, &item_rgba)?;
    let exported_moc3 = to_moc3(&modified.model, ExportVersion::V4_02)?;

    if let Some(parent) = out_zip_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }

    let file = fs::File::create(out_zip_path)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    // 1. Write Character.moc3 (uncompressed for fast mmap/load)
    zip.start_file("Character.moc3", stored_opts)?;
    zip.write_all(&exported_moc3)?;
    if let Some(fr) = model3_json.get_mut("FileReferences").and_then(|v| v.as_object_mut()) {
        fr.insert("Moc".to_string(), serde_json::Value::String("Character.moc3".to_string()));
    }

    // 2. Copy base physics3.json if present
    let physics_rel = model3_json
        .get("FileReferences")
        .and_then(|fr| fr.get("Physics"))
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    if let Some(phys_rel) = physics_rel
        && let Ok(phys_path) = resolve_safe_rel_path(base_dir, &phys_rel)
    {
        let phys_bytes = fs::read(phys_path)?;
        zip.start_file("Character.physics3.json", opts)?;
        zip.write_all(&phys_bytes)?;
        if let Some(fr) = model3_json.get_mut("FileReferences").and_then(|v| v.as_object_mut()) {
            fr.insert(
                "Physics".to_string(),
                serde_json::Value::String("Character.physics3.json".to_string()),
            );
        }
    }

    // 3. Copy original textures verbatim + write new atlas pages
    let mut out_textures: Vec<String> = Vec::new();
    for (idx, tex_rel) in base_tex_rels.iter().enumerate() {
        let src_tex = resolve_safe_rel_path(base_dir, tex_rel)?;
        let tex_bytes = fs::read(&src_tex)?;
        let file_name = Path::new(tex_rel)
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("texture_{idx:02}.png"));
        let zip_rel = format!("textures/{file_name}");
        zip.start_file(&zip_rel, stored_opts)?;
        zip.write_all(&tex_bytes)?;
        out_textures.push(zip_rel);
    }

    for (page_idx, png_bytes) in modified.atlas_pages_png.iter().enumerate() {
        let slot = modified.base_texture_count + page_idx;
        let zip_rel = format!("textures/texture_{slot:02}.png");
        zip.start_file(&zip_rel, stored_opts)?;
        zip.write_all(png_bytes)?;
        out_textures.push(zip_rel);
    }

    if let Some(fr) = model3_json.get_mut("FileReferences").and_then(|v| v.as_object_mut()) {
        fr.insert(
            "Textures".to_string(),
            serde_json::Value::Array(
                out_textures.iter().cloned().map(serde_json::Value::String).collect(),
            ),
        );
    }

    // 4. Copy referenced motions into motions/ and rewrite paths to make ZIP self-contained
    let mut written_motions: HashSet<String> = HashSet::new();
    let mut copied_motions = 0usize;
    if let Some(motions_obj) = model3_json
        .get_mut("FileReferences")
        .and_then(|fr| fr.get_mut("Motions"))
        .and_then(|m| m.as_object_mut())
    {
        for (_group, list_val) in motions_obj.iter_mut() {
            let Some(entries) = list_val.as_array_mut() else {
                continue;
            };
            for entry in entries.iter_mut() {
                let Some(file_str) =
                    entry.get("File").and_then(|v| v.as_str()).map(ToString::to_string)
                else {
                    continue;
                };
                if let Ok(src_motion) = resolve_safe_rel_path(base_dir, &file_str) {
                    let fname = src_motion
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("motion.motion3.json")
                        .to_string();
                    let dest_rel = format!("motions/{fname}");
                    if written_motions.insert(dest_rel.clone()) {
                        let mbytes = fs::read(&src_motion)?;
                        zip.start_file(&dest_rel, opts)?;
                        zip.write_all(&mbytes)?;
                        copied_motions += 1;
                    }
                    if let Some(obj) = entry.as_object_mut() {
                        obj.insert("File".to_string(), serde_json::Value::String(dest_rel));
                    }
                }
            }
        }
    }

    // 5. Write updated Character.model3.json
    let updated_model3 = serde_json::to_string_pretty(&model3_json)?;
    zip.start_file("Character.model3.json", opts)?;
    zip.write_all(updated_model3.as_bytes())?;
    zip.finish()?;

    Ok(ExportReport {
        moc3_bytes: exported_moc3.len(),
        texture_pages: out_textures,
        copied_motions,
        custom_mesh_count: project.custom_items.iter().filter(|i| i.visible).count(),
        warnings: modified.warnings,
    })
}
