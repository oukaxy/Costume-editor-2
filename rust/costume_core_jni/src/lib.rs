use std::collections::HashMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::Mutex;

use costume_core::atlas::{decode_and_normalize_image, encode_rgba_to_png};
use costume_core::inspect::summarize_model;
use costume_core::pipeline::export_costume_zip;
use costume_core::project::CostumeProject;
use costume_core::psd::{extract_psd_layers_to_png, list_psd_layers};
use costume_core::session::{PreviewDrawable, PreviewSession};
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JIntArray, JObjectArray, JString};
use jni::sys::{jbyteArray, jfloat, jint, jlong, jobjectArray, jstring};
use serde::Serialize;

#[derive(Serialize)]
struct JsonEnvelope<T: Serialize> {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn ok_json<T: Serialize>(data: T) -> String {
    serde_json::to_string(&JsonEnvelope {
        ok: true,
        data: Some(data),
        error: None,
    })
    .unwrap_or_else(|e| err_json(e.to_string()))
}

fn err_json(msg: impl Into<String>) -> String {
    serde_json::to_string(&JsonEnvelope::<()> {
        ok: false,
        data: None,
        error: Some(msg.into()),
    })
    .unwrap_or_else(|_| r#"{"ok":false,"error":"serialization failed"}"#.to_string())
}

fn jstr_to_string(env: &mut JNIEnv<'_>, s: &JString<'_>) -> Result<String, String> {
    env.get_string(s)
        .map(|js| js.into())
        .map_err(|e| format!("JNI get_string failed: {e}"))
}

fn to_jstring(env: &mut JNIEnv<'_>, text: &str) -> jstring {
    env.new_string(text)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn guarded_json<F>(env: &mut JNIEnv<'_>, f: F) -> jstring
where
    F: FnOnce(&mut JNIEnv<'_>) -> Result<String, String>,
{
    let result = catch_unwind(AssertUnwindSafe(|| f(env)));
    let payload = match result {
        Ok(Ok(json)) => json,
        Ok(Err(e)) => err_json(e),
        Err(_) => err_json("Unexpected panic in native costume core"),
    };
    to_jstring(env, &payload)
}

fn write_drawable_bytes(out: &mut Vec<u8>, d: &PreviewDrawable) {
    out.extend_from_slice(&d.mesh_index.to_le_bytes());
    out.extend_from_slice(&d.texture_index.to_le_bytes());
    out.extend_from_slice(&d.flags.to_le_bytes());
    out.extend_from_slice(&d.opacity.to_le_bytes());
    out.extend_from_slice(&d.vertex_count.to_le_bytes());
    out.extend_from_slice(&d.index_count.to_le_bytes());
    out.extend_from_slice(&(d.mask_indices.len() as u32).to_le_bytes());
    for &m in &d.mask_indices {
        out.extend_from_slice(&m.to_le_bytes());
    }
    for &v in &d.positions_xy {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for &uv in &d.uvs {
        out.extend_from_slice(&uv.to_le_bytes());
    }
    for &idx in &d.indices {
        out.extend_from_slice(&idx.to_le_bytes());
    }
}

struct SessionHandle {
    session: Mutex<PreviewSession>,
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeInspectModel(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    moc3_path: JString<'_>,
) -> jstring {
    guarded_json(&mut env, |env| {
        let path = jstr_to_string(env, &moc3_path)?;
        let bytes = fs::read(&path).map_err(|e| format!("Failed reading moc3: {e}"))?;
        let model = ayatsuri_import::from_moc3(&bytes).map_err(|e| e.to_string())?;
        let summary = summarize_model(&model);
        Ok(ok_json(summary))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeCreateSession(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    model_dir: JString<'_>,
) -> jlong {
    let res = catch_unwind(AssertUnwindSafe(|| {
        let dir = jstr_to_string(&mut env, &model_dir).ok()?;
        let session = PreviewSession::open(Path::new(&dir)).ok()?;
        let boxed = Box::new(SessionHandle {
            session: Mutex::new(session),
        });
        Some(Box::into_raw(boxed) as jlong)
    }));
    res.ok().flatten().unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeDestroySession(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) {
    if handle == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        drop(Box::from_raw(handle as *mut SessionHandle));
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeGetSessionSummary(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jstring {
    guarded_json(&mut env, |_env| {
        if handle == 0 {
            return Err("Invalid session handle".into());
        }
        let h = unsafe { &*(handle as *const SessionHandle) };
        let guard = h.session.lock().map_err(|_| "Session lock poisoned".to_string())?;
        Ok(ok_json(guard.summary()))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeUpdateProjectOnSession(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    project_json: JString<'_>,
) -> jstring {
    guarded_json(&mut env, |env| {
        if handle == 0 {
            return Err("Invalid session handle".into());
        }
        let raw = jstr_to_string(env, &project_json)?;
        let project: CostumeProject =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid project JSON: {e}"))?;
        let h = unsafe { &*(handle as *const SessionHandle) };
        let mut guard = h.session.lock().map_err(|_| "Session lock poisoned".to_string())?;
        guard.apply_project(&project).map_err(|e| e.to_string())?;
        Ok(ok_json(guard.custom_atlas_pngs().len()))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeGetBaseTexturePaths(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jobjectArray {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    let h = unsafe { &*(handle as *const SessionHandle) };
    let Ok(guard) = h.session.lock() else {
        return std::ptr::null_mut();
    };
    let paths = guard.base_texture_paths();
    let Ok(str_cls) = env.find_class("java/lang/String") else {
        return std::ptr::null_mut();
    };
    let Ok(arr) = env.new_object_array(paths.len() as i32, str_cls, JString::default()) else {
        return std::ptr::null_mut();
    };
    for (i, p) in paths.iter().enumerate() {
        if let Ok(js) = env.new_string(p) {
            let _ = env.set_object_array_element(&arr, i as i32, js);
        }
    }
    arr.into_raw()
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeGetCustomAtlasPages(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
) -> jobjectArray {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    let h = unsafe { &*(handle as *const SessionHandle) };
    let Ok(guard) = h.session.lock() else {
        return std::ptr::null_mut();
    };
    let pages = guard.custom_atlas_pngs();
    let Ok(byte_arr_cls) = env.find_class("[B") else {
        return std::ptr::null_mut();
    };
    let Ok(arr) = env.new_object_array(pages.len() as i32, byte_arr_cls, JByteArray::default()) else {
        return std::ptr::null_mut();
    };
    for (i, png) in pages.iter().enumerate() {
        if let Ok(jb) = env.byte_array_from_slice(png) {
            let _ = env.set_object_array_element(&arr, i as i32, jb);
        }
    }
    arr.into_raw()
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeEvaluateFrame(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle: jlong,
    params_json: JString<'_>,
    dt_seconds: jfloat,
) -> jbyteArray {
    if handle == 0 {
        return std::ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let raw = jstr_to_string(&mut env, &params_json).unwrap_or_else(|_| "{}".to_string());
        let params: HashMap<String, f32> = serde_json::from_str(&raw).unwrap_or_default();
        let h = unsafe { &*(handle as *const SessionHandle) };
        let mut guard = h.session.lock().ok()?;
        let frame = guard.evaluate_frame(&params, dt_seconds);

        let mut buf = Vec::with_capacity(64 * 1024);
        buf.extend_from_slice(&frame.canvas_width.to_le_bytes());
        buf.extend_from_slice(&frame.canvas_height.to_le_bytes());
        buf.extend_from_slice(&frame.pixels_per_unit.to_le_bytes());
        buf.extend_from_slice(&(frame.drawables.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(frame.mask_geometries.len() as u32).to_le_bytes());

        for d in &frame.drawables {
            write_drawable_bytes(&mut buf, d);
        }
        for m in &frame.mask_geometries {
            write_drawable_bytes(&mut buf, m);
        }
        env.byte_array_from_slice(&buf).ok().map(|b| b.into_raw())
    }));
    res.ok().flatten().unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeNormalizePng(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    src_path: JString<'_>,
    dst_path: JString<'_>,
    max_side: jint,
) -> jstring {
    guarded_json(&mut env, |env| {
        let src = jstr_to_string(env, &src_path)?;
        let dst = jstr_to_string(env, &dst_path)?;
        let bytes = fs::read(&src).map_err(|e| format!("Failed reading image: {e}"))?;
        let (w, h, rgba) =
            decode_and_normalize_image(&bytes, max_side.max(64) as u32).map_err(|e| e.to_string())?;
        let has_alpha = rgba.chunks_exact(4).any(|px| px.get(3).copied().unwrap_or(0) > 0);
        if !has_alpha {
            return Err("Image is fully transparent".into());
        }
        let out_png = encode_rgba_to_png(w, h, &rgba).map_err(|e| e.to_string())?;
        if let Some(parent) = Path::new(&dst).parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dst, out_png).map_err(|e| format!("Failed writing PNG: {e}"))?;
        #[derive(Serialize)]
        struct ImageSize {
            width: u32,
            height: u32,
        }
        Ok(ok_json(ImageSize { width: w, height: h }))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeListPsdLayers(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    psd_path: JString<'_>,
) -> jstring {
    guarded_json(&mut env, |env| {
        let path = jstr_to_string(env, &psd_path)?;
        let bytes = fs::read(&path).map_err(|e| format!("Failed reading PSD: {e}"))?;
        let layers = list_psd_layers(&bytes).map_err(|e| e.to_string())?;
        Ok(ok_json(layers))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeExtractPsdLayers(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    psd_path: JString<'_>,
    indices: JIntArray<'_>,
    out_dir: JString<'_>,
    max_side: jint,
    canvas_width: jfloat,
    canvas_height: jfloat,
) -> jstring {
    guarded_json(&mut env, |env| {
        let path = jstr_to_string(env, &psd_path)?;
        let dir = jstr_to_string(env, &out_dir)?;
        let len = env.get_array_length(&indices).map_err(|e| e.to_string())? as usize;
        let mut raw_idx = vec![0i32; len];
        env.get_int_array_region(&indices, 0, &mut raw_idx)
            .map_err(|e| e.to_string())?;
        let idx_usize: Vec<usize> = raw_idx.into_iter().filter(|&v| v >= 0).map(|v| v as usize).collect();
        let bytes = fs::read(&path).map_err(|e| format!("Failed reading PSD: {e}"))?;
        let extracted = extract_psd_layers_to_png(
            &bytes,
            &idx_usize,
            Path::new(&dir),
            max_side.max(64) as u32,
            canvas_width,
            canvas_height,
        )
        .map_err(|e| e.to_string())?;
        Ok(ok_json(extracted))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ecosystemku_costumestudio_core_CostumeCoreBridge_nativeExportZip(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    base_dir: JString<'_>,
    project_json: JString<'_>,
    out_zip_path: JString<'_>,
) -> jstring {
    guarded_json(&mut env, |env| {
        let base = jstr_to_string(env, &base_dir)?;
        let raw_proj = jstr_to_string(env, &project_json)?;
        let out_zip = jstr_to_string(env, &out_zip_path)?;
        let project: CostumeProject =
            serde_json::from_str(&raw_proj).map_err(|e| format!("Invalid project JSON: {e}"))?;
        let report = export_costume_zip(Path::new(&base), &project, Path::new(&out_zip))
            .map_err(|e| e.to_string())?;
        Ok(ok_json(report))
    })
}

#[allow(dead_code)]
fn _unused_keep(_: JObjectArray<'_>) {}
