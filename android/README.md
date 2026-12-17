# Android App (`com.ecosystemku.costumestudio`)

Jetpack Compose + Material 3 + OpenGL ES 3.0 frontend for Rem Costume Studio.

## Key Packages

- `core/CostumeCoreBridge.kt`: JNI bindings & compact binary `FramePacket` decoder.
- `data/ProjectRepository.kt`: Draft persistence (`project.json`), safe ZIP import (anti Zip-Slip, backslash normalization, texture validation/auto-repair), duplicate/delete.
- `gl/Live2DPreviewRenderer.kt` & `Live2DPreviewView.kt`: OpenGL ES 3.0 renderer (alpha masks, additive/multiply blends) + touch transform gestures & gizmo overlay.
- `ui/`: `ProjectListScreen`, `EditorScreen`, `tabs/{ItemTab (layer presets, part anchor picker, scale/rotate controls),PartTab (per-part & per-mesh visibility),MotionTestTab}`, `PsdLayerPickerDialog`, `ExportSheet`, `WebViewValidatorDialog`.

## Build & Signing

Requires `arm64-v8a/libcostume_core.so` in `app/src/main/jniLibs/arm64-v8a/` (built via `rust/` or CI).
Debug builds sign with the committed `app/debug.keystore` (PKCS12, alias `androiddebugkey`, pass `android`) so CI APK updates install cleanly over existing builds without uninstalling:

```bash
gradle :app:testDebugUnitTest :app:assembleDebug --no-daemon
```
