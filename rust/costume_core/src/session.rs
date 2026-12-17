use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use ayatsuri_core::Puppet;
use ayatsuri_format::model::flags;
use ayatsuri_import::from_moc3;
use serde::Serialize;

use crate::CoreError;
use crate::inspect::{ModelSummary, summarize_model};
use crate::pipeline::{
    build_modified_model, find_model3_json, load_project_items_rgba, resolve_safe_rel_path,
};
use crate::project::CostumeProject;

#[derive(Debug, Clone)]
pub struct PreviewDrawable {
    pub mesh_index: u32,
    pub texture_index: u32,
    pub flags: u32,
    pub opacity: f32,
    pub vertex_count: u32,
    pub index_count: u32,
    pub mask_indices: Vec<u32>,
    pub positions_xy: Vec<f32>,
    pub uvs: Vec<f32>,
    pub indices: Vec<u16>,
}

#[derive(Debug, Clone)]
pub struct FramePacket {
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub pixels_per_unit: f32,
    pub drawables: Vec<PreviewDrawable>,
    pub mask_geometries: Vec<PreviewDrawable>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTexturesInfo {
    pub base_texture_paths: Vec<String>,
    pub custom_atlas_pngs: Vec<Vec<u8>>,
}

pub struct PreviewSession {
    base_dir: PathBuf,
    base_moc3: Vec<u8>,
    base_texture_paths: Vec<String>,
    puppet: Puppet,
    param_index: HashMap<String, usize>,
    custom_atlas_pngs: Vec<Vec<u8>>,
    summary: ModelSummary,
}

impl PreviewSession {
    pub fn open(base_dir: &Path) -> Result<Self, CoreError> {
        let model3_path = find_model3_json(base_dir)?;
        let model3_raw = fs::read_to_string(&model3_path)?;
        let model3_json: serde_json::Value = serde_json::from_str(&model3_raw)?;

        let moc_rel = model3_json
            .get("FileReferences")
            .and_then(|fr| fr.get("Moc"))
            .and_then(|v| v.as_str())
            .unwrap_or("Character.moc3");
        let moc_path = resolve_safe_rel_path(base_dir, moc_rel)?;
        let moc_bytes = fs::read(&moc_path)?;

        let texture_rels: Vec<String> = model3_json
            .get("FileReferences")
            .and_then(|fr| fr.get("Textures"))
            .and_then(|arr| arr.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let mut base_texture_paths = Vec::with_capacity(texture_rels.len());
        for rel in &texture_rels {
            let resolved = resolve_safe_rel_path(base_dir, rel)?;
            base_texture_paths.push(resolved.to_string_lossy().to_string());
        }

        let model = from_moc3(&moc_bytes)?;
        let summary = summarize_model(&model);
        let param_index = model
            .parameters
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), i))
            .collect();
        let mut puppet = Puppet::new(model);
        puppet.update();

        Ok(Self {
            base_dir: base_dir.to_path_buf(),
            base_moc3: moc_bytes,
            base_texture_paths,
            puppet,
            param_index,
            custom_atlas_pngs: Vec::new(),
            summary,
        })
    }

    pub fn summary(&self) -> &ModelSummary {
        &self.summary
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn base_texture_paths(&self) -> &[String] {
        &self.base_texture_paths
    }

    pub fn custom_atlas_pngs(&self) -> &[Vec<u8>] {
        &self.custom_atlas_pngs
    }

    pub fn apply_project(&mut self, project: &CostumeProject) -> Result<(), CoreError> {
        let item_rgba = load_project_items_rgba(project)?;
        let modified = build_modified_model(
            &self.base_moc3,
            self.base_texture_paths.len().max(1),
            project,
            &item_rgba,
        )?;
        self.custom_atlas_pngs = modified.atlas_pages_png;
        self.param_index = modified
            .model
            .parameters
            .iter()
            .enumerate()
            .map(|(i, p)| (p.id.clone(), i))
            .collect();
        self.puppet = Puppet::new(modified.model);
        self.puppet.update();
        Ok(())
    }

    pub fn evaluate_frame(
        &mut self,
        param_overrides: &HashMap<String, f32>,
        dt_seconds: f32,
    ) -> FramePacket {
        for (i, p) in self.summary.parameters.iter().enumerate() {
            self.puppet.set_value(i, p.default);
        }
        for (pid, &val) in param_overrides {
            if let Some(&idx) = self.param_index.get(pid) {
                self.puppet.set_value(idx, val);
            }
        }
        if dt_seconds > 0.0 && self.puppet.has_physics() {
            self.puppet.step_physics(dt_seconds.clamp(0.001, 0.05));
        }
        self.puppet.update();

        let model = self.puppet.model();
        let canvas = model.canvas;
        let mut drawables = Vec::new();
        let mut needed_masks: std::collections::HashSet<u32> = std::collections::HashSet::new();

        for d in self.puppet.drawables() {
            let Some(geom) = self.puppet.mesh_geometry(d.mesh) else {
                continue;
            };
            if geom.indices.is_empty() || d.opacity <= 0.001 {
                continue;
            }
            let Some(art) = model.art_meshes.get(d.mesh) else {
                continue;
            };
            for &m_idx in &art.masks {
                needed_masks.insert(m_idx);
            }
            let mut flag_bits = 0u32;
            if art.flags & flags::BLEND_ADDITIVE != 0 {
                flag_bits |= 1;
            }
            if art.flags & flags::BLEND_MULTIPLICATIVE != 0 {
                flag_bits |= 2;
            }
            if art.flags & flags::DOUBLE_SIDED != 0 {
                flag_bits |= 4;
            }
            if art.flags & flags::INVERTED_MASK != 0 {
                flag_bits |= 8;
            }
            drawables.push(PreviewDrawable {
                mesh_index: d.mesh as u32,
                texture_index: art.texture,
                flags: flag_bits,
                opacity: d.opacity,
                vertex_count: (geom.positions.len() / 2) as u32,
                index_count: geom.indices.len() as u32,
                mask_indices: art.masks.clone(),
                positions_xy: geom.positions.to_vec(),
                uvs: geom.uvs.to_vec(),
                indices: geom.indices.to_vec(),
            });
        }

        let mut mask_geometries = Vec::with_capacity(needed_masks.len());
        let mut mask_ids: Vec<u32> = needed_masks.into_iter().collect();
        mask_ids.sort_unstable();
        for m_idx in mask_ids {
            let Some(geom) = self.puppet.mesh_geometry(m_idx as usize) else {
                continue;
            };
            if geom.indices.is_empty() {
                continue;
            }
            let Some(art) = model.art_meshes.get(m_idx as usize) else {
                continue;
            };
            mask_geometries.push(PreviewDrawable {
                mesh_index: m_idx,
                texture_index: art.texture,
                flags: 0,
                opacity: 1.0,
                vertex_count: (geom.positions.len() / 2) as u32,
                index_count: geom.indices.len() as u32,
                mask_indices: Vec::new(),
                positions_xy: geom.positions.to_vec(),
                uvs: geom.uvs.to_vec(),
                indices: geom.indices.to_vec(),
            });
        }

        FramePacket {
            canvas_width: canvas.width,
            canvas_height: canvas.height,
            pixels_per_unit: if canvas.pixels_per_unit > 0.0 {
                canvas.pixels_per_unit
            } else {
                1.0
            },
            drawables,
            mask_geometries,
        }
    }
}
