# `costume-core` (Rust Engine + JNI)

MIT-licensed native engine for **Rem Costume Studio** powered by vendored MIT crates from [Ayatsuri2D](https://github.com/Ayatsuri2D/ayatsuri_2d) (`openmoc3`, `ayatsuri-format`, `ayatsuri-core`, `ayatsuri-import`, `cmo3`, `tinypsd`).

## Crates

- `vendor/ayatsuri_mit/`: Clean MIT crates + `LICENSE` / `NOTICE` attribution (no GPL `ayatsuri-editor`).
- `costume_core`: Model inspector, deformer auto-binder (`HEAD`, `BODY`, `NECK`, `ARM_L`, `ARM_R`, `ROOT`), shelf texture atlas packer (`texture_01.png`+), auto-meshing & `V4_02` `.moc3` / self-contained `.zip` exporter, PSD layer extractor (`tinypsd`), and live preview evaluator (`PreviewSession`).
- `costume_core_jni`: Thin `cdylib` JNI bridge producing `libcostume_core.so` for `arm64-v8a`.

## Commands

```bash
# Run Rust unit & integration tests
cargo test -p costume_core

# Build ARM64 shared library on Android host
cargo build -p costume_core_jni --release

# Build ARM64 shared library from desktop/CI using cargo-ndk
cargo ndk -t arm64-v8a --platform 26 -o ../android/app/src/main/jniLibs build --release -p costume_core_jni
```
