use std::collections::{HashMap, HashSet};

use ayatsuri_format::model::{DeformerKind, Model};
use serde::Serialize;

use crate::project::AttachTarget;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasSummary {
    pub width: f32,
    pub height: f32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub pixels_per_unit: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartInfo {
    pub index: usize,
    pub id: String,
    pub parent_part: Option<u32>,
    pub visible: bool,
    pub mesh_count: usize,
    pub min_draw_order: f32,
    pub max_draw_order: f32,
    pub center_x: f32,
    pub center_y: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeformerInfo {
    pub index: usize,
    pub id: String,
    pub kind: &'static str,
    pub parent_deformer: Option<u32>,
    pub bound_params: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamInfo {
    pub index: usize,
    pub id: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtMeshInfo {
    pub index: usize,
    pub id: String,
    pub parent_part: Option<u32>,
    pub draw_order: f32,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSummary {
    pub canvas: CanvasSummary,
    pub parts: Vec<PartInfo>,
    pub meshes: Vec<ArtMeshInfo>,
    pub deformers: Vec<DeformerInfo>,
    pub parameters: Vec<ParamInfo>,
    pub resolved_anchors: HashMap<String, Option<usize>>,
}

pub fn summarize_model(model: &Model) -> ModelSummary {
    let mut part_mesh_count = vec![0usize; model.parts.len()];
    let mut part_min_order = vec![f32::MAX; model.parts.len()];
    let mut part_max_order = vec![f32::MIN; model.parts.len()];
    let mut part_bounds: Vec<(f32, f32, f32, f32)> =
        vec![(f32::MAX, f32::MAX, f32::MIN, f32::MIN); model.parts.len()];

    let mut puppet = ayatsuri_core::Puppet::new(model.clone());
    puppet.update();

    let mut meshes = Vec::with_capacity(model.art_meshes.len());
    for (mi, m) in model.art_meshes.iter().enumerate() {
        let order = m.draw_orders.first().copied().unwrap_or(500.0);
        meshes.push(ArtMeshInfo {
            index: mi,
            id: m.id.clone(),
            parent_part: m.parent_part,
            draw_order: order,
            visible: m.visible && m.enabled && !m.indices.is_empty(),
        });
        let Some(pi) = m.parent_part.map(|v| v as usize) else {
            continue;
        };
        if let Some(c) = part_mesh_count.get_mut(pi) {
            *c += 1;
        }
        if let Some(mn) = part_min_order.get_mut(pi) {
            *mn = mn.min(order);
        }
        if let Some(mx) = part_max_order.get_mut(pi) {
            *mx = mx.max(order);
        }
        if let Some(geom) = puppet.mesh_geometry(mi)
            && let Some(b) = part_bounds.get_mut(pi)
        {
            for pair in geom.positions.chunks_exact(2) {
                let x = pair.first().copied().unwrap_or(0.0);
                let y = pair.get(1).copied().unwrap_or(0.0);
                b.0 = b.0.min(x);
                b.1 = b.1.min(y);
                b.2 = b.2.max(x);
                b.3 = b.3.max(y);
            }
        }
    }

    let parts = model
        .parts
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let count = part_mesh_count.get(index).copied().unwrap_or(0);
            let min_order = if count > 0 {
                part_min_order.get(index).copied().unwrap_or(500.0)
            } else {
                500.0
            };
            let max_order = if count > 0 {
                part_max_order.get(index).copied().unwrap_or(500.0)
            } else {
                500.0
            };
            let (cx, cy) = match part_bounds.get(index).copied() {
                Some((x0, y0, x1, y1)) if x0 <= x1 && y0 <= y1 => ((x0 + x1) * 0.5, (y0 + y1) * 0.5),
                _ => (0.0, 0.0),
            };
            PartInfo {
                index,
                id: p.id.clone(),
                parent_part: p.parent_part,
                visible: p.visible && p.enabled,
                mesh_count: count,
                min_draw_order: min_order,
                max_draw_order: max_order,
                center_x: cx,
                center_y: cy,
            }
        })
        .collect();

    let deformers = model
        .deformers
        .iter()
        .enumerate()
        .map(|(index, d)| {
            let kind = match d.kind {
                DeformerKind::Warp(_) => "warp",
                DeformerKind::Rotation(_) => "rotation",
                DeformerKind::Bone(_) => "bone",
            };
            let bound_params = d
                .binding
                .axes
                .iter()
                .filter_map(|ax| model.parameters.get(ax.parameter as usize).map(|p| p.id.clone()))
                .collect();
            DeformerInfo {
                index,
                id: d.id.clone(),
                kind,
                parent_deformer: d.parent_deformer,
                bound_params,
            }
        })
        .collect();

    let parameters = model
        .parameters
        .iter()
        .enumerate()
        .map(|(index, p)| ParamInfo {
            index,
            id: p.id.clone(),
            min: p.min,
            max: p.max,
            default: p.default,
        })
        .collect();

    let mut resolved_anchors = HashMap::new();
    for (key, target) in [
        ("HEAD", AttachTarget::Head),
        ("BODY", AttachTarget::Body),
        ("NECK", AttachTarget::Neck),
        ("ARM_L", AttachTarget::ArmL),
        ("ARM_R", AttachTarget::ArmR),
        ("ROOT", AttachTarget::Root),
    ] {
        resolved_anchors.insert(key.to_string(), resolve_anchor_deformer(model, &target));
    }

    ModelSummary {
        canvas: CanvasSummary {
            width: model.canvas.width,
            height: model.canvas.height,
            origin_x: model.canvas.origin_x,
            origin_y: model.canvas.origin_y,
            pixels_per_unit: model.canvas.pixels_per_unit,
        },
        parts,
        meshes,
        deformers,
        parameters,
        resolved_anchors,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ArmRigChain {
    pub top_deformer: Option<usize>,
    pub joints: Vec<usize>,
    pub arm_part: Option<usize>,
}

pub fn resolve_anchor_deformer(model: &Model, target: &AttachTarget) -> Option<usize> {
    resolve_anchor_with_custom(model, target, None)
}

pub fn resolve_anchor_with_custom(
    model: &Model,
    target: &AttachTarget,
    custom_deformer_id: Option<&str>,
) -> Option<usize> {
    if let Some(custom_id) = custom_deformer_id
        && !custom_id.trim().is_empty()
    {
        if let Some(idx) = model.deformers.iter().position(|d| d.id == custom_id) {
            return Some(idx);
        }
    }

    match target {
        AttachTarget::Root => None,
        AttachTarget::Custom => None,
        AttachTarget::Head => find_best_deformer(
            model,
            &["paramanglex", "paramangley", "paramanglez"],
            &["head", "face", "fronthair", "hair"],
            &["body", "arm", "leg", "foot"],
        ),
        AttachTarget::Body => find_best_deformer(
            model,
            &["parambodyanglex", "parambodyangley", "parambodyanglez", "parambreath"],
            &["upperbody", "body", "chest", "torso", "cloth", "dress"],
            &["arm", "hand", "head", "eye", "mouth"],
        ),
        AttachTarget::Neck => find_best_deformer(
            model,
            &["parambodyanglex", "parambodyangley", "paramanglex", "parambreath"],
            &["neck", "collar", "upperbody"],
            &["arm", "hand", "foot"],
        ),
        AttachTarget::ArmL => find_best_deformer_inner(
            model,
            &["paramshoulderl", "paramshoulderlrotate"],
            &["arml", "leftarm", "shoulderl"],
            &["armr", "hand", "head", "body"],
            true,
        )
        .or_else(|| {
            find_best_deformer_inner(
                model,
                &["paramarml", "paramarmlrotate", "paramarml1", "paramarml2"],
                &["arml", "leftarm"],
                &["armr", "hand", "head"],
                true,
            )
        })
        .or_else(|| {
            find_best_deformer_inner(
                model,
                &[
                    "paramshoulderl",
                    "paramshoulderlrotate",
                    "paramarml",
                    "paramarmlrotate",
                ],
                &["arml", "leftarm", "shoulderl"],
                &["armr", "hand", "head", "body"],
                false,
            )
        }),
        AttachTarget::ArmR => find_best_deformer_inner(
            model,
            &["paramshoulderr", "paramshoulderrrotate"],
            &["armr", "rightarm", "shoulderr"],
            &["arml", "hand", "head", "body"],
            true,
        )
        .or_else(|| {
            find_best_deformer_inner(
                model,
                &["paramarmr", "paramarmrrotate", "paramarmr1", "paramarmr2"],
                &["armr", "rightarm"],
                &["arml", "hand", "head"],
                true,
            )
        })
        .or_else(|| {
            find_best_deformer_inner(
                model,
                &[
                    "paramshoulderr",
                    "paramshoulderrrotate",
                    "paramarmr",
                    "paramarmrrotate",
                ],
                &["armr", "rightarm", "shoulderr"],
                &["arml", "hand", "head", "body"],
                false,
            )
        }),
    }
}

pub fn resolve_arm_chain(model: &Model, target: &AttachTarget) -> ArmRigChain {
    let is_left = match target {
        AttachTarget::ArmL => true,
        AttachTarget::ArmR => false,
        _ => return ArmRigChain::default(),
    };

    let side_arm_tokens: &[&str] = if is_left {
        &[
            "arml",
            "leftarm",
            "larm",
            "shoulderl",
            "leftshoulder",
            "lshoulder",
            "forearml",
            "elbowl",
            "wristl",
            "sleevel",
        ]
    } else {
        &[
            "armr",
            "rightarm",
            "rarm",
            "shoulderr",
            "rightshoulder",
            "rshoulder",
            "forearmr",
            "elbowr",
            "wristr",
            "sleever",
        ]
    };

    let side_hand_tokens: &[&str] = if is_left {
        &["handl", "lefthand", "lhand"]
    } else {
        &["handr", "righthand", "rhand"]
    };

    let opp_tokens: &[&str] = if is_left {
        &[
            "armr",
            "rightarm",
            "rarm",
            "shoulderr",
            "rightshoulder",
            "rshoulder",
            "forearmr",
            "elbowr",
            "wristr",
            "sleever",
            "handr",
            "righthand",
            "rhand",
        ]
    } else {
        &[
            "arml",
            "leftarm",
            "larm",
            "shoulderl",
            "leftshoulder",
            "lshoulder",
            "forearml",
            "elbowl",
            "wristl",
            "sleevel",
            "handl",
            "lefthand",
            "lhand",
        ]
    };

    let side_param_tokens: &[&str] = if is_left {
        &[
            "paramshoulderl",
            "paramarml",
            "paramforearml",
            "paramelbowl",
            "paramwristl",
            "paramhandl",
        ]
    } else {
        &[
            "paramshoulderr",
            "paramarmr",
            "paramforearmr",
            "paramelbowr",
            "paramwristr",
            "paramhandr",
        ]
    };

    let mut part_mesh_counts = vec![0usize; model.parts.len()];
    for m in &model.art_meshes {
        if let Some(pi) = m.parent_part.map(|v| v as usize)
            && let Some(cnt) = part_mesh_counts.get_mut(pi)
        {
            *cnt += 1;
        }
    }

    let mut best_part: Option<(i32, usize)> = None;
    for (pi, part) in model.parts.iter().enumerate() {
        let pid = normalize_id(&part.id);
        if opp_tokens.iter().any(|t| pid.contains(t)) {
            continue;
        }
        let mut score = if side_arm_tokens.iter().any(|t| pid.contains(t)) {
            50
        } else if side_hand_tokens.iter().any(|t| pid.contains(t)) {
            20
        } else {
            continue;
        };
        if pid == if is_left { "partarml" } else { "partarmr" }
            || pid == if is_left { "arml" } else { "armr" }
        {
            score += 25;
        }
        if part.visible && part.enabled {
            score += 10;
        }
        if part_mesh_counts.get(pi).copied().unwrap_or(0) > 0 {
            score += 15;
        }
        if best_part.is_none_or(|(bscore, _)| score > bscore) {
            best_part = Some((score, pi));
        }
    }
    let arm_part = best_part.map(|(_, pi)| pi);

    let primary = resolve_anchor_deformer(model, target);
    if model.deformers.is_empty() {
        return ArmRigChain {
            top_deformer: primary,
            joints: Vec::new(),
            arm_part,
        };
    }

    let mut def_part_ids: Vec<HashSet<String>> = vec![HashSet::new(); model.deformers.len()];
    let mut def_part_indices: Vec<HashSet<usize>> = vec![HashSet::new(); model.deformers.len()];
    for m in &model.art_meshes {
        let Some(pi) = m.parent_part.map(|v| v as usize) else {
            continue;
        };
        let Some(part_name) = model.parts.get(pi).map(|p| normalize_id(&p.id)) else {
            continue;
        };
        let mut at = m.parent_deformer;
        let mut hops = 0usize;
        while let Some(di) = at
            && hops < model.deformers.len()
        {
            if let Some(set) = def_part_ids.get_mut(di as usize) {
                set.insert(part_name.clone());
            }
            if let Some(idx_set) = def_part_indices.get_mut(di as usize) {
                idx_set.insert(pi);
            }
            at = model
                .deformers
                .get(di as usize)
                .and_then(|d| d.parent_deformer);
            hops += 1;
        }
    }

    let param_norm: Vec<String> = model
        .parameters
        .iter()
        .map(|p| normalize_id(&p.id))
        .collect();

    let ancestors_root_to_self = |start: usize| -> Vec<usize> {
        let mut chain = Vec::new();
        let mut cur = Some(start);
        let mut hops = 0usize;
        while let Some(di) = cur
            && hops < model.deformers.len()
        {
            chain.push(di);
            cur = model
                .deformers
                .get(di)
                .and_then(|d| d.parent_deformer.map(|p| p as usize));
            hops += 1;
        }
        chain.reverse();
        chain
    };

    let mut depth = vec![0usize; model.deformers.len()];
    for (i, slot) in depth.iter_mut().enumerate() {
        *slot = ancestors_root_to_self(i).len().saturating_sub(1);
    }

    let mut candidates: Vec<usize> = Vec::new();
    for (di, def) in model.deformers.iter().enumerate() {
        if !def.visible || !def.enabled {
            continue;
        }
        let did = normalize_id(&def.id);
        let has_opp_name = opp_tokens.iter().any(|t| did.contains(t))
            || def.binding.axes.iter().any(|ax| {
                param_norm
                    .get(ax.parameter as usize)
                    .is_some_and(|pid| opp_tokens.iter().any(|t| pid.contains(t)))
            });
        let subtree_has_opp = def_part_ids
            .get(di)
            .is_some_and(|set| set.iter().any(|p| opp_tokens.iter().any(|t| p.contains(t))));
        if has_opp_name || subtree_has_opp {
            continue;
        }

        let has_motion_axis = def.binding.axes.iter().any(|ax| {
            model
                .parameters
                .get(ax.parameter as usize)
                .is_some_and(|p| !p.blend_shape)
        });
        let is_primary = Some(di) == primary;
        if !has_motion_axis && !is_primary {
            continue;
        }

        let anc_chain = ancestors_root_to_self(di);
        let under_primary = primary.is_some_and(|p| anc_chain.contains(&p));
        let has_side_param = def.binding.axes.iter().any(|ax| {
            let is_motion = model
                .parameters
                .get(ax.parameter as usize)
                .is_some_and(|p| !p.blend_shape);
            is_motion
                && param_norm.get(ax.parameter as usize).is_some_and(|pid| {
                    side_param_tokens
                        .iter()
                        .any(|tok| pid == tok || pid.starts_with(tok))
                })
        });
        let has_side_name = side_arm_tokens.iter().any(|t| did.contains(t))
            || side_hand_tokens.iter().any(|t| did.contains(t));
        let owns_this_arm = def_part_indices
            .get(di)
            .is_some_and(|s| arm_part.is_some_and(|ap| s.contains(&ap)))
            || def_part_ids.get(di).is_some_and(|s| {
                s.iter()
                    .any(|p| side_arm_tokens.iter().any(|t| p.contains(t)))
            });
        let subtree_has_non_arm = def_part_ids.get(di).is_some_and(|s| {
            s.iter().any(|p| {
                !side_arm_tokens.iter().any(|t| p.contains(t))
                    && !side_hand_tokens.iter().any(|t| p.contains(t))
            })
        });

        let keep = is_primary
            || (under_primary && (owns_this_arm || has_side_param || has_side_name))
            || (!subtree_has_non_arm && (owns_this_arm || has_side_param || has_side_name))
            || (has_side_param && !subtree_has_non_arm);
        if keep {
            candidates.push(di);
        }
    }

    if let Some(p) = primary {
        if !candidates.contains(&p) {
            candidates.push(p);
        }
        let p_ancs = ancestors_root_to_self(p);
        // If `primary` has an ancestor deformer (e.g. Body), drop unrelated root-level strays
        // so the LCA does not unnecessarily jump to canvas root.
        if p_ancs.len() > 1 {
            candidates.retain(|&c| {
                if c == p {
                    return true;
                }
                let c_ancs = ancestors_root_to_self(c);
                c_ancs.contains(&p) || p_ancs.iter().any(|a| *a != c && c_ancs.contains(a))
            });
        }
    }

    candidates.sort_by_key(|&di| (depth.get(di).copied().unwrap_or(0), di));
    candidates.dedup();
    candidates.truncate(6);

    let top_deformer = if let Some(&first) = candidates.first() {
        let first_path = ancestors_root_to_self(first);
        let mut lca = None;
        for &anc in &first_path {
            if candidates
                .iter()
                .all(|&c| ancestors_root_to_self(c).contains(&anc))
            {
                lca = Some(anc);
            } else {
                break;
            }
        }
        lca.or(primary)
    } else {
        primary
    };

    ArmRigChain {
        top_deformer,
        joints: candidates,
        arm_part,
    }
}

fn normalize_id(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn find_best_deformer(
    model: &Model,
    param_tokens: &[&str],
    prefer_part_tokens: &[&str],
    avoid_part_tokens: &[&str],
) -> Option<usize> {
    find_best_deformer_inner(model, param_tokens, prefer_part_tokens, avoid_part_tokens, false)
}

fn find_best_deformer_inner(
    model: &Model,
    param_tokens: &[&str],
    prefer_part_tokens: &[&str],
    avoid_part_tokens: &[&str],
    require_param_hit: bool,
) -> Option<usize> {
    if model.deformers.is_empty() {
        return None;
    }

    let param_norm: Vec<String> = model.parameters.iter().map(|p| normalize_id(&p.id)).collect();

    // Map each deformer -> set of part IDs (normalized) used by meshes directly or indirectly under it,
    // plus count of meshes directly parented to this deformer whose part matches prefer/avoid tokens.
    let mut def_parts: Vec<HashSet<String>> = vec![HashSet::new(); model.deformers.len()];
    let mut direct_pref_meshes = vec![0i32; model.deformers.len()];
    let mut direct_avoid_meshes = vec![0i32; model.deformers.len()];
    for m in &model.art_meshes {
        let Some(part_name) = m
            .parent_part
            .and_then(|pi| model.parts.get(pi as usize))
            .map(|p| normalize_id(&p.id))
        else {
            continue;
        };
        if let Some(di) = m.parent_deformer.map(|v| v as usize) {
            if prefer_part_tokens.iter().any(|tok| part_name.contains(tok))
                && !avoid_part_tokens.iter().any(|tok| part_name.contains(tok))
                && let Some(cnt) = direct_pref_meshes.get_mut(di)
            {
                *cnt += 1;
            }
            if avoid_part_tokens.iter().any(|tok| part_name.contains(tok))
                && let Some(cnt) = direct_avoid_meshes.get_mut(di)
            {
                *cnt += 1;
            }
        }
        let mut at = m.parent_deformer;
        let mut hops = 0usize;
        while let Some(di) = at
            && hops < model.deformers.len()
        {
            if let Some(set) = def_parts.get_mut(di as usize) {
                set.insert(part_name.clone());
            }
            at = model.deformers.get(di as usize).and_then(|d| d.parent_deformer);
            hops += 1;
        }
    }

    // Compute depth in deformer tree (prefer shallower wrapper deformers when tied).
    let mut depth = vec![0usize; model.deformers.len()];
    for i in 0..model.deformers.len() {
        let mut d = 0usize;
        let mut at = model.deformers.get(i).and_then(|x| x.parent_deformer);
        while let Some(p) = at
            && d < model.deformers.len()
        {
            d += 1;
            at = model.deformers.get(p as usize).and_then(|x| x.parent_deformer);
        }
        if let Some(slot) = depth.get_mut(i) {
            *slot = d;
        }
    }

    const SUB_FEATURE_TOKENS: [&str; 8] =
        ["eye", "brow", "mouth", "nose", "ear", "cheek", "tear", "sweat"];

    let mut best: Option<(i32, usize)> = None;
    for (di, def) in model.deformers.iter().enumerate() {
        let mut score = 0i32;

        // Distinct matching target parameter tokens on self and across ancestor chain.
        let mut self_matched = vec![false; param_tokens.len()];
        let mut chain_matched = vec![false; param_tokens.len()];

        for ax in &def.binding.axes {
            if let Some(pid) = param_norm.get(ax.parameter as usize) {
                for (ti, tok) in param_tokens.iter().enumerate() {
                    if pid == tok || pid.starts_with(tok) {
                        if let Some(slot) = self_matched.get_mut(ti) {
                            *slot = true;
                        }
                        if let Some(slot) = chain_matched.get_mut(ti) {
                            *slot = true;
                        }
                    }
                }
            }
        }

        let mut at = def.parent_deformer;
        let mut hops = 0usize;
        while let Some(pi) = at
            && hops < model.deformers.len()
        {
            if let Some(pdef) = model.deformers.get(pi as usize) {
                for ax in &pdef.binding.axes {
                    if let Some(pid) = param_norm.get(ax.parameter as usize) {
                        for (ti, tok) in param_tokens.iter().enumerate() {
                            if (pid == tok || pid.starts_with(tok))
                                && let Some(slot) = chain_matched.get_mut(ti)
                            {
                                *slot = true;
                            }
                        }
                    }
                }
                at = pdef.parent_deformer;
            } else {
                break;
            }
            hops += 1;
        }

        let self_hits = self_matched.iter().filter(|&&b| b).count() as i32;
        let chain_hits = chain_matched.iter().filter(|&&b| b).count() as i32;
        score += chain_hits * 35 + self_hits * 15;

        // Deformer ID match
        let did = normalize_id(&def.id);
        if prefer_part_tokens.iter().any(|tok| did.contains(tok)) {
            score += 25;
        }
        if avoid_part_tokens.iter().any(|tok| did.contains(tok)) {
            score -= 35;
        }
        if SUB_FEATURE_TOKENS
            .iter()
            .any(|tok| did.contains(tok) && !prefer_part_tokens.iter().any(|pt| pt.contains(tok)))
        {
            score -= 40;
        }

        // Direct mesh ownership and subtree part IDs match
        let d_pref = direct_pref_meshes.get(di).copied().unwrap_or(0).min(6);
        let d_avoid = direct_avoid_meshes.get(di).copied().unwrap_or(0).min(4);
        score += d_pref * 8 - d_avoid * 12;

        if let Some(parts) = def_parts.get(di) {
            let pref_hits = parts
                .iter()
                .filter(|p| prefer_part_tokens.iter().any(|tok| p.contains(tok)))
                .count() as i32;
            let avoid_hits = parts
                .iter()
                .filter(|p| avoid_part_tokens.iter().any(|tok| p.contains(tok)))
                .count() as i32;
            score += pref_hits * 12;
            score -= avoid_hits * 10;
        }

        if matches!(def.kind, DeformerKind::Warp(_) | DeformerKind::Rotation(_)) {
            score += 5;
        }
        let d = depth.get(di).copied().unwrap_or(0) as i32;
        score -= d * 2;

        let qualifies = if require_param_hit {
            chain_hits > 0
        } else {
            chain_hits > 0 || score >= 25
        };
        if qualifies && best.is_none_or(|(bscore, _)| score > bscore) {
            best = Some((score, di));
        }
    }

    best.map(|(_, idx)| idx)
}
