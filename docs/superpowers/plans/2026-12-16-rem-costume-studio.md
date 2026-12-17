# Rem Costume Studio Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a standalone Android application (**Rem Costume Studio**) powered by an MIT-licensed Rust core (`libcostume_core.so`) that modifies existing Live2D `.moc3` models by toggling native parts, importing PNG / layered `.psd` costume items, auto-meshing and binding them to source deformers, previewing live deformations in OpenGL ES 3.0, and exporting self-contained Cubism 4 (`V4_02`) `.zip` bundles compatible with `Rem-assistant`.

**Architecture:** A two-layer workspace at repository root: `rust/` houses vendored MIT crates from `Ayatsuri2D/ayatsuri_2d` (`openmoc3`, `ayatsuri-format`, `ayatsuri-core`, `ayatsuri-import`, `cmo3`), a pure-Rust engine crate (`costume_core`) covering model inspection, deformer auto-binding, shelf atlas packing, auto-meshing, `V4_02` `.moc3` + self-contained `.zip` export, and a thin `cdylib` JNI crate (`costume_core_jni`). `android/` houses a Jetpack Compose Material 3 app (`com.ecosystemku.costumestudio`) with project draft persistence, touch canvas + OpenGL ES 3.0 `GLSurfaceView` powered by `ayatsuri-core`, 3-tab editor controls, optional Cubism 4 WebView validator, and Android SAF ZIP export.

**Tech Stack:** Rust (edition 2024, `openmoc3`, `ayatsuri-format`, `ayatsuri-core`, `ayatsuri-import`, `tinypsd`, `image`, `zip`, `serde_json`, `jni`), Kotlin, Jetpack Compose (Material 3), OpenGL ES 3.0 (`GLSurfaceView`), Android WebView (`live2dcubismcore.min.js` + `cubism4.min.js` for optional export validation), GitHub Actions CI (`cargo-ndk` + Gradle).

**Spec:** `/storage/emulated/0/Download/1DM/Documents/2026-12-16-rem-costume-studio-design.md`

## Global Constraints

- **Target ABI & Platform:** Android `arm64-v8a` (`aarch64-linux-android`, baseline `ARMv8.0-A`), `minSdk = 26`, `targetSdk = 35`, `compileSdk = 35`. Native `.so` packed only in `jniLibs/arm64-v8a/libcostume_core.so`.
- **Cubism 4 Compatibility:** Every exported `.moc3` MUST use `ExportVersion::V4_02` (never `V5_03` / `V5_00` when targeting `Rem-assistant`'s `live2dcubismcore.min.js` + `cubism4.min.js`).
- **Original Texture Preservation:** Never unpack or repack `texture_00.png` (or source model textures); copy source textures verbatim and pack all custom costume items into `textures/texture_01.png` (and `texture_02.png`+ if overflowing) with `>= 4 px` padding (`4 px` minimum, `8 px` recommended for mip/bilinear safety) up to `2048x2048` default (`4096x4096` optional).
- **License Hygiene:** Zero GPL-3.0 crates (`ayatsuri-editor` is excluded). Vendor only MIT crates (`openmoc3`, `format`, `core`, `import`, `cmo3`, `tinypsd`) with `LICENSE` and `NOTICE` preserved.
- **Self-Contained Export:** When source `Character.model3.json` uses relative paths outside its directory (e.g., `../rem/motions/...` in `rem_swimsuit`), copy referenced `.motion3.json` files into `motions/` inside the exported `.zip` and rewrite `FileReferences.Motions` paths to `motions/<file>`.
- **Documentation Sync:** Maintain accurate `README.md` at repo root, `rust/README.md`, and `android/README.md` on every code/interface change.

## Review Focus

1. **Hidden part index preservation:** Deleting elements from `model.parts` or `model.art_meshes` shifts indices used by `deformers`, `masks`, `glues`, and `draw_groups`. Hidden parts/meshes MUST stay in place with `indices.clear()`, `opacities` zeroed, and `visible = false` rather than being removed.
2. **Coordinate & UV Y-axis orientation:** `.moc3` model space is `+Y` up (`PartHead` at `+1191..+1751`, `PartFoot` at `-1758..+80`) and `.moc3` UVs have `v = 0` at the bottom of the PNG (`v = 1.0 - py / page_h`), whereas `image` RGBA buffers and `automesh::generate` are top-down (`y = 0` at top). Both exporter UVs and OpenGL ES preview shader must agree without inverting textures.
3. **WarpDeformer local `[0,1]x[0,1]` domain:** Inserting an `ArtMesh` directly with `parent_deformer = Some(warp_idx)` using canvas coordinates puts the mesh outside the warp grid. Always insert at `parent_deformer = None` first and call `ayatsuri_core::edit::set_parent(model, Child::Mesh(idx), Some(warp_idx))` so `ayatsuri-core` transforms vertices through the inverse deformer chain at rest.
4. **Oversized or fully transparent PNG / PSD layers:** A user importing a `4096px+` PNG or blank PSD layer must never OOM or panic in `automesh`. Downscale oversized item images (`> 2048px` longest side) before storing/packing, and gracefully skip or reject empty alpha masks (`alpha == 0` everywhere) with a structured error.
5. **Non-`Rem` `.moc3` deformer naming & `noexec`/SAF path limits:** Models other than Rem may use `ParamAngleX` / `ParamBodyAngleX` (Cubism 4 camelCase) instead of `PARAM_ANGLE_X`, or lack a dedicated upper-body warp deformer; `auto_bind` must match both naming conventions case-insensitively and fall back cleanly to `ROOT` (`None`) + allow manual deformer selection.

---

### Task 1: Vendor MIT Ayatsuri2D Crates & Initialize Rust Workspace

**Files:**
- Create: `rust/Cargo.toml`
- Create: `rust/vendor/ayatsuri_mit/LICENSE`
- Create: `rust/vendor/ayatsuri_mit/NOTICE`
- Create: `rust/vendor/ayatsuri_mit/crates/{openmoc3,format,core,import,cmo3}/...` (copied cleanly from `Ayatsuri2D/ayatsuri_2d`)
- Create: `rust/costume_core/Cargo.toml`
- Create: `rust/costume_core/src/lib.rs`
- Create: `rust/README.md`

**Interfaces:**
- Produces: Workspace crates `openmoc3`, `ayatsuri-format`, `ayatsuri-core`, `ayatsuri-import`, `cmo3`, and `costume_core`.

- [ ] **Step 1: Copy MIT crates and license notices into `rust/vendor/ayatsuri_mit/`**
  Copy `crates/{openmoc3,format,core,import,cmo3}` and `crates/openmoc3/{LICENSE,NOTICE}` from the cloned `Ayatsuri2D/ayatsuri_2d` repo (`8e2f6b12c3c6225f16f3dc6d6d40d7e59c490c25`), excluding `crates/editor`, `crates/render`, `crates/capi`, `crates/godot*`, `apps/`, and GPL `LICENSE` root.
- [ ] **Step 2: Create `rust/Cargo.toml` workspace**
  Configure workspace members (`vendor/ayatsuri_mit/crates/*` + `costume_core` + `costume_core_jni`), `edition = "2024"`, `[workspace.dependencies]`, and `[workspace.lints]` matching upstream safety rules (`unsafe_code = "forbid"` at workspace level, overridden only in `costume_core_jni` for `extern "C"` JNI entrypoints).
- [ ] **Step 3: Create minimal `rust/costume_core/Cargo.toml` and smoke test in `rust/costume_core/src/lib.rs`**
  Write a smoke test verifying `ayatsuri_import::from_moc3` opens `Character.moc3`.
- [ ] **Step 4: Run `cargo test -p costume_core`**
  Expected: PASS (compiles `openmoc3`, `ayatsuri-format`, `ayatsuri-core`, `ayatsuri-import`).
- [ ] **Step 5: Commit**
  `git add rust/ && git commit -m "chore: vendor MIT ayatsuri crates and init rust workspace"`

---

### Task 2: Model Inspector & Deformer Auto-Bind (`costume_core::inspect`)

**Files:**
- Create: `rust/costume_core/src/inspect.rs`
- Modify: `rust/costume_core/src/lib.rs`
- Test: `rust/costume_core/tests/inspect_rem.rs`

**Interfaces:**
- Consumes: `ayatsuri_format::model::Model`
- Produces:
  - `pub enum AttachTarget { Head, Body, Neck, ArmL, ArmR, Root, CustomDeformer(String) }`
  - `pub struct ModelSummary { pub canvas: CanvasSummary, pub parts: Vec<PartInfo>, pub deformers: Vec<DeformerInfo>, pub parameters: Vec<ParamInfo>, pub resolved_anchors: HashMap<String, Option<usize>> }`
  - `pub fn summarize_model(model: &Model) -> ModelSummary`
  - `pub fn resolve_anchor_deformer(model: &Model, target: &AttachTarget) -> Option<usize>`

- [ ] **Step 1: Write failing tests in `rust/costume_core/tests/inspect_rem.rs`**
  Assert that on `rem_swimsuit/Character.moc3` and `rem/Character.moc3`:
  - `summarize_model` lists `PartUpperBody`, `PartLowerBody`, `PartHead`, `PartArmL`, `PartArmR`, `PartFoot`.
  - `resolve_anchor_deformer` finds distinct valid deformer indices for `Head` (bound to `PARAM_ANGLE_X`/`ParamAngleX`) and `Body` (bound to `PARAM_BODY_ANGLE_X`/`ParamBodyAngleX`/`PARAM_BREATH`), and returns `None` for `Root` and unknown `CustomDeformer`.
  - Also test synthetic camelCase `ParamAngleX` / `ParamBodyAngleX` fallback and empty deformer list returning `None` safely (Review Focus #5).
- [ ] **Step 2: Run test to verify it fails**
  Run: `cargo test -p costume_core --test inspect_rem` -> Expected: FAIL (`inspect` module missing).
- [ ] **Step 3: Implement `inspect.rs`**
  Walk `model.parameters` (matching both `PARAM_*` and `Param*` case-insensitively), score deformers by binding axis overlap + descendant/child mesh part names (`PartHead` vs `PartUpperBody` vs `PartArmL`/`PartArmR` vs `PartNeck`), picking the highest-level valid deformer for each anchor preset.
- [ ] **Step 4: Run tests to verify pass**
  Run: `cargo test -p costume_core --test inspect_rem` -> Expected: PASS.
- [ ] **Step 5: Commit**

---

### Task 3: Texture Atlas Packer & Image Loader (`costume_core::atlas`)

**Files:**
- Create: `rust/costume_core/src/atlas.rs`
- Test: `rust/costume_core/tests/atlas_tests.rs`

**Interfaces:**
- Produces:
  - `pub struct AtlasInput<'a> { pub id: &'a str, pub rgba: &'a [u8], pub width: u32, pub height: u32 }`
  - `pub struct AtlasPlacement { pub id: String, pub page_index: usize, pub x: u32, pub y: u32, pub width: u32, pub height: u32, pub page_width: u32, pub page_height: u32 }`
  - `pub struct PackedAtlas { pub pages_png: Vec<Vec<u8>>, pub placements: Vec<AtlasPlacement> }`
  - `pub fn decode_and_normalize_image(bytes: &[u8], max_side: u32) -> Result<(u32, u32, Vec<u8>), CoreError>`
  - `pub fn pack_atlas(items: &[AtlasInput<'_>], max_page_size: u32, padding: u32) -> Result<PackedAtlas, CoreError>`

- [ ] **Step 1: Write failing tests in `rust/costume_core/tests/atlas_tests.rs`**
  - Shelf bin-packing places multiple items with `>= 4 px` padding without overlap into minimal power-of-two pages (`512`, `1024`, `2048`), spilling to `page_index = 1` when `max_page_size` is exceeded.
  - `decode_and_normalize_image` downscales a `3000x3000` synthetic PNG to `<= 2048px` preserving aspect ratio (Review Focus #4).
  - Empty item list returns `pages_png: vec![]` cleanly.
- [ ] **Step 2: Run test to verify it fails** -> Expected: FAIL.
- [ ] **Step 3: Implement `atlas.rs`**
  Trim transparent borders or keep full padded bounds (keep exact trimmed bounds + crop offset so UV + vertex coordinates stay aligned, or keep item bounds with `padding`), sort tallest-first, pack onto `512/1024/2048` (or `4096`) RGBA pages, encode PNG via `image`.
- [ ] **Step 4: Run tests to verify pass** -> Expected: PASS.
- [ ] **Step 5: Commit**

---

### Task 4: Costume Injection, Part Hiding, & `V4_02` `.moc3` + `.zip` Exporter (`costume_core::pipeline`)

**Files:**
- Create: `rust/costume_core/src/project.rs` (serde schema for `CostumeProject`, `CostumeItem`, `MeshPreset`, `DrawOrderAnchor`, `ItemTransform`)
- Create: `rust/costume_core/src/pipeline.rs`
- Test: `rust/costume_core/tests/export_roundtrip.rs`

**Interfaces:**
- Consumes: `inspect`, `atlas`, `ayatsuri_core::automesh`, `ayatsuri_core::edit`, `ayatsuri_import::{from_moc3, to_moc3, ExportVersion}`
- Produces:
  - `pub fn build_modified_model(base_moc3: &[u8], project: &CostumeProject, item_rgba: &HashMap<String, (u32, u32, Vec<u8>)>) -> Result<ModifiedBundle, CoreError>`
  - `pub fn export_costume_zip(base_dir: &Path, project: &CostumeProject, out_zip_path: &Path) -> Result<ExportReport, CoreError>`

- [ ] **Step 1: Write failing tests in `rust/costume_core/tests/export_roundtrip.rs`**
  - Load `rem_swimsuit/Character.moc3`.
  - Hide `PartUpperBody`.
  - Add synthetic hoodie PNG (`256x256` RGBA shirt silhouette) with `AttachTarget::Body`, `MeshPreset::Standard`, `DrawOrderAnchor::AfterPart("PartUpperBody")`.
  - Assert:
    1. Hidden part's meshes remain in `model.art_meshes` (index count preserved, Review Focus #1) with `indices.is_empty()` and `opacities` zeroed.
    2. New `PartCustomCostume` and `ArtMesh` exist with `texture == 1`, `uvs` in `[0,1]` with bottom-origin `v = 1.0 - py / page_h` (Review Focus #2), and vertex positions transformed into `Body` deformer local space via `edit::set_parent` (Review Focus #3).
    3. Changing `PARAM_BODY_ANGLE_X` from `0` to `10` in `ayatsuri_core::Puppet` actually moves the new hoodie mesh's evaluated vertices!
    4. Exported `V4_02` `.moc3` reloads cleanly via `ayatsuri_import::from_moc3` with 0 errors and all parameters intact.
    5. `export_costume_zip` on `rem_swimsuit` copies `textures/texture_00.png`, writes `textures/texture_01.png`, copies `Character.physics3.json`, copies `../rem/motions/*.motion3.json` into `motions/`, and rewrites `Character.model3.json` paths to `motions/*.motion3.json`.
    6. Empty/fully transparent PNG returns `Err(CoreError::EmptyAlpha)` cleanly without panicking (Review Focus #4).
- [ ] **Step 2: Run test to verify it fails** -> Expected: FAIL.
- [ ] **Step 3: Implement `project.rs` and `pipeline.rs`**
  - Implement `hide_parts_and_meshes` (preserving indices, clearing `indices` and zeroing `opacities`).
  - Implement `automesh` -> canvas transform (`(px - w/2)*sx`, `-(py - h/2)*sy`, rotate, translate by `(center_x, center_y)` / `ppu`) -> `edit::insert_art_mesh` -> `edit::set_parent` -> relative draw order assignment -> `to_moc3(&model, ExportVersion::V4_02)` -> `.model3.json` & `.zip` packager.
- [ ] **Step 4: Run tests to verify pass + Node `live2dcubismcore.min.js` smoke validation**
  Run `cargo test -p costume_core --test export_roundtrip` and validate exported `.moc3` bytes with `live2dcubismcore.min.js` in Node.
- [ ] **Step 5: Commit**

---

### Task 5: Live Preview Session & PSD Layer Extractor (`costume_core::session` & `costume_core::psd`)

**Files:**
- Create: `rust/costume_core/src/psd.rs`
- Create: `rust/costume_core/src/session.rs`
- Test: `rust/costume_core/tests/session_and_psd.rs`

**Interfaces:**
- Produces:
  - `pub struct PsdLayerInfo { pub index: usize, pub name: String, pub groups: Vec<String>, pub width: u32, pub height: u32, pub visible: bool }`
  - `pub fn list_psd_layers(psd_bytes: &[u8]) -> Result<Vec<PsdLayerInfo>, CoreError>`
  - `pub fn extract_psd_layers_to_png(psd_bytes: &[u8], indices: &[usize], out_dir: &Path, max_side: u32) -> Result<Vec<ExtractedLayerPng>, CoreError>`
  - `pub struct PreviewSession` wrapping `ayatsuri_core::Puppet` + cached textures + `evaluate_frame(&mut self, param_overrides: &[(String, f32)], hidden_parts: &[String], hidden_meshes: &[String], dt: f32) -> FramePacket` (flat vertex positions `[x, y, u, v]`, indices, drawables with texture index, opacity, blend flags, mask indices).

- [ ] **Step 1: Write failing tests in `rust/costume_core/tests/session_and_psd.rs`**
  - Verify `PreviewSession` loads `rem_swimsuit/Character.moc3`, evaluates default pose producing non-empty drawables, hides `PartUpperBody` drawables when requested, and moves vertices when `PARAM_ANGLE_X = 30.0` or `PARAM_BODY_ANGLE_X = 10.0`.
  - Verify `list_psd_layers` and `extract_psd_layers_to_png` against a minimal valid `.psd` fixture (or `tinypsd` test bytes).
- [ ] **Step 2: Run test to verify it fails** -> Expected: FAIL.
- [ ] **Step 3: Implement `psd.rs` and `session.rs`**
- [ ] **Step 4: Run tests to verify pass** -> Expected: PASS.
- [ ] **Step 5: Commit**

---

### Task 6: JNI Bridge Crate (`costume_core_jni`) & `libcostume_core.so` ARM64 Build

**Files:**
- Create: `rust/costume_core_jni/Cargo.toml`
- Create: `rust/costume_core_jni/src/lib.rs`
- Modify: `rust/Cargo.toml`

**Interfaces:**
- Produces `com.ecosystemku.costumestudio.core.CostumeCoreBridge` JNI symbols:
  - `nativeInspectModel(moc3Path: String): String` (JSON `ModelSummary`)
  - `nativeCreateSession(modelDir: String): Long`
  - `nativeDestroySession(handle: Long)`
  - `nativeUpdateProjectOnSession(handle: Long, projectJson: String): String` (rebuilds modified puppet with custom items + hidden parts for instant preview!)
  - `nativeEvaluateFrame(handle: Long, paramsJson: String, dt: Float): ByteBuffer` / `FloatArray` + `IntArray` metadata (fast binary buffer for `GLSurfaceView`)
  - `nativeListPsdLayers(psdPath: String): String` (JSON array of `PsdLayerInfo`)
  - `nativeExtractPsdLayers(psdPath: String, indices: IntArray, outDir: String, maxSide: Int): String`
  - `nativeNormalizePng(srcPath: String, dstPath: String, maxSide: Int): String`
  - `nativeExportZip(baseDir: String, projectJson: String, outZipPath: String): String`

- [ ] **Step 1: Implement `costume_core_jni` with `jni = "0.21"` and panic-safe error envelopes**
- [ ] **Step 2: Build `libcostume_core.so` for `aarch64-linux-android` (`--release`) and verify exported JNI symbols with `nm -D`**
- [ ] **Step 3: Commit**

---

### Task 7: Android Project Scaffold, Data Layer & `ProjectListScreen`

**Files:**
- Create: `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`, `android/gradle/libs.versions.toml`
- Create: `android/app/build.gradle.kts`, `android/app/src/main/AndroidManifest.xml`, `android/app/src/main/res/...`
- Create: `android/app/src/main/jniLibs/arm64-v8a/libcostume_core.so`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/core/CostumeCoreBridge.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/model/ProjectModels.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/data/ProjectRepository.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/ProjectListScreen.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/MainActivity.kt`
- Test: `android/app/src/test/java/com/ecosystemku/costumestudio/ProjectRepositoryTest.kt`

- [ ] **Step 1: Scaffold Gradle + Kotlin Compose project (`com.ecosystemku.costumestudio`, `minSdk = 26`, `targetSdk = 35`)**
- [ ] **Step 2: Implement `ProjectModels.kt`, `ProjectRepository.kt` (safe zip import with Zip-Slip protection, `project.json` auto-save, duplicate/delete)**
- [ ] **Step 3: Write JUnit unit tests for `ProjectRepository` (Zip-Slip rejection, project JSON roundtrip, template import)**
- [ ] **Step 4: Implement `ProjectListScreen.kt` (draft list, "+ Buat Kostum Baru" importing base model `.zip` via SAF)**
- [ ] **Step 5: Commit**

---

### Task 8: OpenGL ES 3.0 `GLSurfaceView` Live Preview & Touch Gizmo Canvas

**Files:**
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/gl/Live2DPreviewRenderer.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/gl/Live2DPreviewView.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/EditorViewModel.kt`

- [ ] **Step 1: Implement OpenGL ES 3.0 shader + renderer**
  Render `FramePacket` drawables in back-to-front order with:
  - Straight alpha & additive/multiplicative blending matching `AY2D_FLAG_*`
  - Clipping mask pass (stencil / offscreen FBO alpha mask for meshes with `masks`)
  - V-flip handling (`v = 1.0 - uv.y` when bitmap loaded top-down via `GLUtils.texImage2D` or `BitmapFactory`)
  - Multi-page texture cache (`texture_00.png` + dynamic `texture_01.png` custom atlas)
- [ ] **Step 2: Implement touch gestures & gizmo overlay**
  1-finger drag to move selected custom item (`centerX`, `centerY`), 2-finger pinch-scale & rotate (`scaleX`, `scaleY`, `rotationDeg`), camera zoom/pan when no item is selected, bounding box gizmo + quick reset/mirror buttons.
- [ ] **Step 3: Implement `EditorViewModel.kt`**
  Manage `StateFlow<EditorUiState>`, Undo/Redo command stack (`ArrayDeque`), debounced `project.json` auto-save, and background dispatcher JNI calls.
- [ ] **Step 4: Commit**

---

### Task 9: `EditorScreen` 3-Tab Controls, PSD Layer Picker, Cubism 4 WebView Validator, & `ExportSheet`

**Files:**
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/EditorScreen.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/tabs/ItemTab.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/tabs/PartTab.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/tabs/MotionTestTab.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/PsdLayerPickerDialog.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/ExportSheet.kt`
- Create: `android/app/src/main/java/com/ecosystemku/costumestudio/ui/WebViewValidatorDialog.kt`
- Create: `android/app/src/main/assets/validator/validator.html` (plus `live2dcubismcore.min.js`, `pixi.min.js`, `cubism4.min.js`)
- Create: `.github/workflows/android-apk.yml`
- Create: `README.md`, `android/README.md`

- [ ] **Step 1: Build `EditorScreen.kt` + 3 bottom tabs (`Item`, `Part Asli` with quick "Sembunyikan Baju Lama" filter, `Uji Gerak` with 5 parameter sliders + Reset + Cek Validasi)**
- [ ] **Step 2: Build `PsdLayerPickerDialog.kt` (checklist of layers parsed by `nativeListPsdLayers`) and `ExportSheet.kt` (atlas resolution 1024/2048, SAF `CreateDocument("application/zip")`)**
- [ ] **Step 3: Build optional `WebViewValidatorDialog.kt` loading exported `.moc3` via `WebViewAssetLoader` into `cubism4.min.js` + `live2dcubismcore.min.js`**
- [ ] **Step 4: Add `.github/workflows/android-apk.yml` + `README.md` + `android/README.md`**
- [ ] **Step 5: Run all local tests (`cargo test` + Node Cubism Core check) and commit**
