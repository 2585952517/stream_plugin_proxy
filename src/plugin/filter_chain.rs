use std::sync::Arc;

use bytes::Bytes;
use super::hooks::{HookResult, HookType};
use super::loader::{HookFn, PluginLoader};
use crate::plugin::context::PluginContext;

#[derive(Clone)]
pub struct FilterPlugin {
    pub name: String,
    pub loader: Arc<PluginLoader>,
    pub hooks: Vec<HookType>,
}

unsafe impl Send for FilterPlugin {}
unsafe impl Sync for FilterPlugin {}

#[derive(Clone)]
pub struct FilterChain {
    pub plugins: Vec<FilterPlugin>,
}

impl FilterChain {
    pub fn new(plugins: Vec<FilterPlugin>) -> Self {
        Self { plugins }
    }

    pub fn call_hook(&self, hook: HookType, ctx: &PluginContext) -> HookResult {
        let ctx_ptr = ctx as *const PluginContext as *mut std::ffi::c_void;

        for plugin in &self.plugins {
            if !plugin.hooks.contains(&hook) {
                continue;
            }

            let hook_fn = match plugin.loader.get_hook_fn(hook) {
                Ok(HookFn(f)) => f,
                Err(e) => {
                    tracing::error!(plugin = %plugin.name, hook = hook.name(), error = %e,
                        "Failed to get hook function");
                    return HookResult::Skip;
                }
            };

            let result = unsafe { direct_call(hook, ctx_ptr, hook_fn) };
            match result {
                Ok(val) => return HookResult::from_i32(val),
                Err(_) => {
                    tracing::error!(plugin = %plugin.name, hook = hook.name(), "Plugin panicked");
                    return HookResult::Skip;
                }
            }
        }
        HookResult::Continue
    }

    pub fn call_body_hook(&self, hook: HookType, ctx: &PluginContext, body: &mut Option<bytes::Bytes>, end_of_stream: bool) -> HookResult {
        let ctx_ptr = ctx as *const PluginContext as *mut std::ffi::c_void;

        for plugin in &self.plugins {
            if !plugin.hooks.contains(&hook) {
                continue;
            }

            let hook_fn = match plugin.loader.get_hook_fn(hook) {
                Ok(HookFn(f)) => f,
                Err(e) => {
                    tracing::error!(plugin = %plugin.name, hook = hook.name(), error = %e, "Failed to get hook");
                    return HookResult::Skip;
                }
            };

            let result = unsafe { direct_body_call(hook, ctx_ptr, body, end_of_stream, hook_fn) };
            match result {
                Ok(val) => {
                    if val != 0 {
                        return HookResult::Skip;
                    }
                }
                Err(_) => {
                    tracing::error!(plugin = %plugin.name, hook = hook.name(), "Plugin panicked");
                    return HookResult::Skip;
                }
            }
        }
        HookResult::Continue
    }
}

unsafe fn direct_call(hook: HookType, ctx_ptr: *mut std::ffi::c_void, hook_fn: *mut std::ffi::c_void) -> Result<i32, Box<dyn std::any::Any + Send>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match hook {
            HookType::RequestFilter | HookType::EarlyRequestFilter => {
                type Fn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> i32;
                let f: Fn = std::mem::transmute(hook_fn);
                f(ctx_ptr, std::ptr::null_mut())
            },
            HookType::Logging => {
                type Fn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, i32, *const std::os::raw::c_char) -> i32;
                let f: Fn = std::mem::transmute(hook_fn);
                f(ctx_ptr, std::ptr::null_mut(), 0, std::ptr::null())
            },
            _ => 0,
        }
    }))
}

unsafe fn direct_body_call(
    hook: HookType,
    ctx_ptr: *mut std::ffi::c_void,
    body: &mut Option<bytes::Bytes>,
    end_of_stream: bool,
    hook_fn: *mut std::ffi::c_void,
) -> Result<i32, Box<dyn std::any::Any + Send>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match hook {
            HookType::RequestBodyFilter | HookType::UpstreamResponseBodyFilter | HookType::ResponseBodyFilter => {
                type Fn = unsafe extern "C" fn(
                    *mut std::ffi::c_void,
                    *mut std::ffi::c_void,
                    *mut *mut u8,
                    *mut usize,
                    i32,
                ) -> i32;
                let f: Fn = std::mem::transmute(hook_fn);

                let (ptr, len) = if let Some(ref b) = *body {
                    (b.as_ptr() as *mut u8, b.len())
                } else {
                    (std::ptr::null_mut(), 0)
                };

                let mut out_ptr = ptr;
                let mut out_len = len;
                let eos = if end_of_stream { 1 } else { 0 };

                let result = f(ctx_ptr, std::ptr::null_mut(), &mut out_ptr, &mut out_len, eos);

                if !out_ptr.is_null() && out_len > 0 {
                    let data = unsafe { std::slice::from_raw_parts(out_ptr, out_len).to_vec() };
                    *body = Some(bytes::Bytes::from(data));
                } else if out_len == 0 {
                    *body = None;
                }

                result
            },
            _ => 0,
        }
    }))
}