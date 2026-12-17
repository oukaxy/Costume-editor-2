# Rem Costume Studio

Standalone Android `.moc3` Live2D Costume Modder powered by an MIT-licensed Rust core (`libcostume_core.so`) and Jetpack Compose + OpenGL ES 3.0.

## Features

- **Model Modification without Re-Rigging:** Opens existing Cubism 4 `.model3.json` + `.moc3` ZIP packages, preserves all facial rigs, expressions, physics, and motions.
- **Native Part Visibility:** Toggle base parts (e.g. `PartUpperBody`, `PartLowerBody`) without shifting `.moc3` indices.
- **PNG & Layered `.psd` Import:** Import transparent PNG accessories/outfits or select individual layers from multi-layer `.psd` files via `tinypsd`.
- **Auto-Mesh & Auto-Bind:** Generates triangular `ArtMesh`es (`Light` / `Standard` / `Dense`), packs custom textures onto separate `textures/texture_01.png` pages (leaving `texture_00.png` untouched), and binds items to source deformers (`Head`, `Body`, `Neck`, `ArmL`, `ArmR`, `Root`, or custom).
- **Live OpenGL ES 3.0 Preview + Cubism 4 WebView Validator:** Touch drag/pinch-scale/rotate on canvas with real-time pose sliders (`PARAM_ANGLE_X/Y/Z`, `PARAM_BODY_ANGLE_X`, `PARAM_BREATH`).
- **Self-Contained Cubism 4 (`V4_02`) Export:** Produces portable `.zip` bundles ready for `Rem-assistant`.

## Structure

- [`rust/`](rust/README.md) — Vendored MIT `ayatsuri_2d` crates, `costume_core` engine, and `costume_core_jni` bridge.
- [`android/`](android/README.md) — Jetpack Compose + OpenGL ES 3.0 Android app (`com.ecosystemku.costumestudio`).
- [`docs/superpowers/plans/`](docs/superpowers/plans/2026-12-16-rem-costume-studio.md) — Implementation plan.
