use bytes::BytesMut;
use std::collections::HashMap;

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

#[derive(Debug, Clone, Default)]
pub struct PluginContext {
    ctx_data: HashMap<String, TypedValue>,
    response_body: BytesMut,
}

impl PluginContext {
    pub fn new() -> Self {
        Self {
            ctx_data: HashMap::new(),
            response_body: BytesMut::new(),
        }
    }

    pub fn update_ctx(&mut self, key: &str, value: TypedValue) {
        if value.vtype == TypedValueType::Null {
            self.ctx_data.remove(key);
        } else if self.ctx_data.len() < 256 || self.ctx_data.contains_key(key) {
            self.ctx_data.insert(key.to_string(), value);
        } else {
            tracing::warn!(key = key, "PluginContext key limit reached (256), dropping update");
        }
    }

    pub fn get_ctx(&self, key: &str) -> Option<&TypedValue> {
        self.ctx_data.get(key)
    }

    pub fn get_body_len(&self) -> usize {
        self.response_body.len()
    }

    pub fn modify_body(&mut self, data: &[u8]) {
        self.response_body.clear();
        self.response_body.extend_from_slice(data);
    }

    pub fn get_body(&self) -> Vec<u8> {
        self.response_body.to_vec()
    }

    pub fn as_ptr(&self) -> *mut std::ffi::c_void {
        self as *const _ as *mut std::ffi::c_void
    }
}
