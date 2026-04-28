use bytes::BytesMut;
use std::collections::HashMap;
use std::os::raw::c_char;
use std::sync::{Arc, Mutex};

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedValueType {
    Null = 0,
    Str = 1,
    Raw = 2,
    I64 = 3,
    F64 = 4,
}

#[derive(Debug, Clone)]
pub struct TypedValue {
    pub vtype: TypedValueType,
    pub str_val: Option<Box<str>>,
    pub raw_val: Option<Box<[u8]>>,
    pub i64_val: Option<i64>,
    pub f64_val: Option<f64>,
}

impl TypedValue {
    pub fn null() -> Self {
        Self { vtype: TypedValueType::Null, str_val: None, raw_val: None, i64_val: None, f64_val: None }
    }

    pub fn from_str(s: &str) -> Self {
        Self { vtype: TypedValueType::Str, str_val: Some(s.into()), raw_val: None, i64_val: None, f64_val: None }
    }

    pub fn from_i64(v: i64) -> Self {
        Self { vtype: TypedValueType::I64, str_val: None, raw_val: None, i64_val: Some(v), f64_val: None }
    }
}

pub struct PluginContext {
    ctx_data: Arc<Mutex<HashMap<String, TypedValue>>>,
    response_body: Arc<Mutex<BytesMut>>,
}

impl Clone for PluginContext {
    fn clone(&self) -> Self {
        Self {
            ctx_data: Arc::clone(&self.ctx_data),
            response_body: Arc::clone(&self.response_body),
        }
    }
}

impl PluginContext {
    pub fn new() -> Self {
        Self {
            ctx_data: Arc::new(Mutex::new(HashMap::new())),
            response_body: Arc::new(Mutex::new(BytesMut::new())),
        }
    }

    pub fn update_ctx(&self, key: &str, value: TypedValue) {
        let mut ctx = self.ctx_data.lock().unwrap();
        if value.vtype == TypedValueType::Null {
            ctx.remove(key);
        } else if ctx.len() < 256 || ctx.contains_key(key) {
            ctx.insert(key.to_string(), value);
        } else {
            tracing::warn!(key = key, "PluginContext key limit reached (256), dropping update");
        }
    }

    pub fn get_ctx(&self, key: &str) -> Option<TypedValue> {
        let ctx = self.ctx_data.lock().unwrap();
        ctx.get(key).cloned()
    }

    pub fn get_body_len(&self) -> usize {
        let body = self.response_body.lock().unwrap();
        body.len()
    }

    pub fn modify_body(&self, data: &[u8]) -> bool {
        let mut body = self.response_body.lock().unwrap();
        body.clear();
        body.extend_from_slice(data);
        true
    }

    pub fn get_body(&self) -> Vec<u8> {
        let body = self.response_body.lock().unwrap();
        body.to_vec()
    }
}

unsafe impl Send for PluginContext {}
unsafe impl Sync for PluginContext {}

#[repr(C)]
pub struct PluginContextAPI {
    pub update_ctx: unsafe extern "C" fn(*mut std::ffi::c_void, *const c_char, *const TypedValue),
    pub get_ctx: unsafe extern "C" fn(*mut std::ffi::c_void, *const c_char) -> *const TypedValue,
    pub get_body_len: unsafe extern "C" fn(*mut std::ffi::c_void) -> usize,
    pub modify_body: unsafe extern "C" fn(*mut std::ffi::c_void, *const c_char, usize) -> i32,
}