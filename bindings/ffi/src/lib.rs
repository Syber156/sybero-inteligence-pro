//! Sybero Inteligence Pro — bindings nativos: C ABI (Desktop/Flutter via dart:ffi) e JNI (Android).
//! Desenvolvido por Marcelo de Oliveira Lima
//!
//! Contrato: todas as chamadas usam JSON UTF-8 (ver core/sybero-core/src/api.rs).

pub use sybero_core::*;

use std::ffi::{c_char, CStr, CString};
use std::sync::{Arc, RwLock};
use sybero_core::api::Engine;

static ENGINE: RwLock<Option<Arc<Engine>>> = RwLock::new(None);

fn engine() -> Option<Arc<Engine>> {
    ENGINE.read().ok()?.clone()
}

/// Inicializa o motor com o caminho do banco SQLite. Retorna JSON {ok, error?}.
pub fn init(db_path: &str) -> String {
    match Engine::new(db_path) {
        Ok(e) => {
            if let Ok(mut g) = ENGINE.write() {
                *g = Some(Arc::new(e));
            }
            r#"{"ok":true}"#.to_string()
        }
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    }
}

pub fn call(request: &str) -> String {
    match engine() {
        Some(e) => e.handle(request),
        None => r#"{"ok":false,"error":"motor não inicializado"}"#.to_string(),
    }
}

/// Analisa frame RGBA (captura ao vivo autorizada ou imagem decodificada pela plataforma).
pub fn vision_rgba(data: &[u8], w: u32, h: u32, stride: u32, params: &str, live: bool) -> String {
    let Some(e) = engine() else { return r#"{"ok":false,"error":"motor não inicializado"}"#.into() };
    let p: serde_json::Value = serde_json::from_str(params).unwrap_or(serde_json::Value::Null);
    let r = sybero_core::vision::Frame::from_rgba(w, h, stride, data).and_then(|f| e.vision_frame(f, &p, live));
    envelope(r)
}

/// Analisa imagem codificada (PNG/JPEG) em memória (ex.: arquivo escolhido via SAF no Android).
pub fn vision_image(bytes: &[u8], params: &str) -> String {
    let Some(e) = engine() else { return r#"{"ok":false,"error":"motor não inicializado"}"#.into() };
    let p: serde_json::Value = serde_json::from_str(params).unwrap_or(serde_json::Value::Null);
    envelope(sybero_core::vision::Frame::decode(bytes).and_then(|f| e.vision_frame(f, &p, false)))
}

fn envelope(r: Result<serde_json::Value, String>) -> String {
    match r {
        Ok(v) => serde_json::json!({"ok": true, "result": v}).to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e}).to_string(),
    }
}

/// # Safety
/// `data` deve apontar para `len` bytes válidos; `params` string C UTF-8. Liberar retorno com `sybero_free`.
#[no_mangle]
pub unsafe extern "C" fn sybero_vision_image(data: *const u8, len: usize, params: *const c_char) -> *mut c_char {
    if data.is_null() {
        return out(r#"{"ok":false,"error":"buffer nulo"}"#.into());
    }
    out(vision_image(std::slice::from_raw_parts(data, len), &cstr(params).unwrap_or_default()))
}

unsafe fn cstr(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    CStr::from_ptr(p).to_str().ok().map(|s| s.to_string())
}
fn out(s: String) -> *mut c_char {
    CString::new(s).unwrap_or_else(|_| CString::new("{\"ok\":false,\"error\":\"nul\"}").unwrap()).into_raw()
}

/// # Safety
/// `db_path` deve ser uma string C válida (UTF-8). Liberar o retorno com `sybero_free`.
#[no_mangle]
pub unsafe extern "C" fn sybero_init(db_path: *const c_char) -> *mut c_char {
    out(init(&cstr(db_path).unwrap_or_else(|| ":memory:".into())))
}

/// # Safety
/// `request` deve ser uma string C válida (UTF-8). Liberar o retorno com `sybero_free`.
#[no_mangle]
pub unsafe extern "C" fn sybero_call(request: *const c_char) -> *mut c_char {
    match cstr(request) {
        Some(r) => out(call(&r)),
        None => out(r#"{"ok":false,"error":"requisição nula"}"#.into()),
    }
}

/// Cancela análises em andamento (seguro chamar de qualquer thread).
#[no_mangle]
pub extern "C" fn sybero_cancel() {
    let _ = engine().map(|e| e.handle(r#"{"method":"session.cancel"}"#));
}

/// # Safety
/// `p` deve ter sido retornado por uma função `sybero_*` e ainda não liberado.
#[no_mangle]
pub unsafe extern "C" fn sybero_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

#[cfg(feature = "jni")]
mod android {
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;
    use jni::JNIEnv;

    fn ret(env: &mut JNIEnv, s: String) -> jstring {
        env.new_string(s).map(|x| x.into_raw()).unwrap_or(std::ptr::null_mut())
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sybero_inteligencepro_core_NativeCore_init(mut env: JNIEnv, _c: JClass, path: JString) -> jstring {
        let p: String = env.get_string(&path).map(|s| s.into()).unwrap_or_else(|_| ":memory:".into());
        let r = super::init(&p);
        ret(&mut env, r)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sybero_inteligencepro_core_NativeCore_call(mut env: JNIEnv, _c: JClass, req: JString) -> jstring {
        let r: String = match env.get_string(&req) {
            Ok(s) => s.into(),
            Err(_) => return ret(&mut env, r#"{"ok":false,"error":"jni"}"#.into()),
        };
        let o = super::call(&r);
        ret(&mut env, o)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sybero_inteligencepro_core_NativeCore_analyzeImage(
        mut env: JNIEnv,
        _c: JClass,
        bytes: jni::objects::JByteArray,
        params: JString,
    ) -> jstring {
        let data = env.convert_byte_array(&bytes).unwrap_or_default();
        let p: String = env.get_string(&params).map(|s| s.into()).unwrap_or_default();
        let o = super::vision_image(&data, &p);
        ret(&mut env, o)
    }

    /// Frame da captura (MediaProjection/ImageReader), via ByteBuffer direto sem cópia extra.
    #[no_mangle]
    pub extern "system" fn Java_com_sybero_inteligencepro_core_NativeCore_analyzeRgba(
        mut env: JNIEnv,
        _c: JClass,
        buf: jni::objects::JByteBuffer,
        w: jni::sys::jint,
        h: jni::sys::jint,
        stride: jni::sys::jint,
        params: JString,
    ) -> jstring {
        let p: String = env.get_string(&params).map(|s| s.into()).unwrap_or_default();
        let (ptr, cap) = match (env.get_direct_buffer_address(&buf), env.get_direct_buffer_capacity(&buf)) {
            (Ok(a), Ok(c)) => (a, c),
            _ => return ret(&mut env, r#"{"ok":false,"error":"buffer não direto"}"#.into()),
        };
        // SAFETY: buffer direto válido durante a chamada JNI.
        let data = unsafe { std::slice::from_raw_parts(ptr, cap) };
        let o = super::vision_rgba(data, w as u32, h as u32, stride as u32, &p, true);
        ret(&mut env, o)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sybero_inteligencepro_core_NativeCore_cancel(_env: JNIEnv, _c: JClass) {
        super::sybero_cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn c_abi_roundtrip() {
        unsafe {
            let p = CString::new(":memory:").unwrap();
            let r = sybero_init(p.as_ptr());
            assert!(CStr::from_ptr(r).to_str().unwrap().contains("true"));
            sybero_free(r);
            let q = CString::new(r#"{"method":"app.info"}"#).unwrap();
            let r = sybero_call(q.as_ptr());
            assert!(CStr::from_ptr(r).to_str().unwrap().contains("Sybero Inteligence Pro"));
            sybero_free(r);
            let r = sybero_call(std::ptr::null());
            assert!(CStr::from_ptr(r).to_str().unwrap().contains("nula"));
            sybero_free(r);
        }
    }
}
