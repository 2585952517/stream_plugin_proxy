use std::collections::HashMap;
use std::sync::Arc;

use bytes::Bytes;
use super::hooks::{HookResult, HookType};
use super::loader::PluginLoader;
use crate::plugin::context::PluginContext;


pub struct FilterPlugin {
    pub name: String,
    pub loader: Arc<PluginLoader>,
    pub hooks: Vec<HookType>,
    // Cached hook function pointers (stored as usize to allow Clone/Send/Sync)
    cached_hooks: HashMap<HookType, usize>,
}

impl FilterPlugin {
    pub fn new(name: String, loader: Arc<PluginLoader>, hooks: Vec<HookType>) -> Self {
        let mut cached_hooks = HashMap::new();
        for &hook in &hooks {
            match loader.get_hook_fn(hook) {
                Ok(f) => { cached_hooks.insert(hook, f.0 as usize); }
                Err(e) => tracing::warn!(plugin = %name, hook = hook.name(), error = %e, "Hook not found at load time"),
            }
        }
        Self { name, loader, hooks, cached_hooks }
    }

    fn get_cached_hook(&self, hook: HookType) -> Option<*mut std::ffi::c_void> {
        self.cached_hooks.get(&hook).map(|&addr| addr as *mut std::ffi::c_void)
    }
}

impl Clone for FilterPlugin {
    fn clone(&self) -> Self {
        Self::new(self.name.clone(), self.loader.clone(), self.hooks.clone())
    }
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

            let hook_fn = match plugin.get_cached_hook(hook) {
                Some(f) => f,
                None => {
                    tracing::error!(plugin = %plugin.name, hook = hook.name(), "Hook not in cache");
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

    pub fn call_body_hook(&self, hook: HookType, ctx: &PluginContext, body: &mut Option<Bytes>, end_of_stream: bool) -> HookResult {
        let ctx_ptr = ctx as *const PluginContext as *mut std::ffi::c_void;
        tracing::debug!(hook = hook.name(), body_len = body.as_ref().map(|b| b.len()), eos = end_of_stream, "call_body_hook invoked");

        for plugin in &self.plugins {
            if !plugin.hooks.contains(&hook) {
                continue;
            }

            let hook_fn = match plugin.get_cached_hook(hook) {
                Some(f) => f,
                None => {
                    tracing::error!(plugin = %plugin.name, hook = hook.name(), "Hook not in cache");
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
                let f: Fn = unsafe { std::mem::transmute(hook_fn) };
                unsafe { f(ctx_ptr, std::ptr::null_mut()) }
            },
            HookType::Logging => {
                type Fn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, i32, *const std::os::raw::c_char) -> i32;
                let f: Fn = unsafe { std::mem::transmute(hook_fn) };
                unsafe { f(ctx_ptr, std::ptr::null_mut(), 0, std::ptr::null()) }
            },
            _ => 0,
        }
    }))
}

unsafe fn direct_body_call(
    hook: HookType,
    ctx_ptr: *mut std::ffi::c_void,
    body: &mut Option<Bytes>,
    end_of_stream: bool,
    hook_fn: *mut std::ffi::c_void,
) -> Result<i32, Box<dyn std::any::Any + Send>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match hook {
            HookType::RequestBodyFilter | HookType::UpstreamResponseBodyFilter | HookType::ResponseBodyFilter => {
                type Fn = unsafe extern "C" fn(
                    *mut std::ffi::c_void,  // ctx
                    *mut std::ffi::c_void,  // session
                    *mut *mut u8,           // body_ptr (in/out)
                    *mut usize,             // body_len (in/out)
                    *mut Option<unsafe extern "C" fn(*mut std::ffi::c_void)>, // free_fn (out)
                    i32,                    // eos
                ) -> i32;
                let f: Fn = unsafe { std::mem::transmute(hook_fn) };

                let (ptr, len) = if let Some(ref b) = *body {
                    (b.as_ptr() as *mut u8, b.len())
                } else {
                    (std::ptr::null_mut(), 0)
                };

                let mut out_ptr = ptr;
                let mut out_len = len;
                let mut free_fn: Option<unsafe extern "C" fn(*mut std::ffi::c_void)> = None;
                let eos = if end_of_stream { 1 } else { 0 };

                let result = unsafe { f(ctx_ptr, std::ptr::null_mut(), &mut out_ptr, &mut out_len, &mut free_fn, eos) };

                if !out_ptr.is_null() && out_len > 0 {
                    let data = unsafe { std::slice::from_raw_parts(out_ptr, out_len).to_vec() };
                    if let Some(free) = free_fn {
                        unsafe { free(out_ptr as *mut std::ffi::c_void) };
                    }
                    *body = Some(Bytes::from(data));
                } else if out_len == 0 {
                    *body = None;
                }

                result
            },
            _ => 0,
        }
    }))
}
