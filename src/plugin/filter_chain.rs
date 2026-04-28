use std::panic::catch_unwind;
use std::sync::Arc;

use super::hooks::{HookResult, HookType};
use super::loader::PluginLoader;

#[derive(Clone)]
pub struct FilterPlugin {
    pub name: String,
    pub loader: Arc<PluginLoader>,
    pub hooks: Vec<HookType>,
}

#[derive(Clone)]
pub struct FilterChain {
    pub plugins: Vec<FilterPlugin>,
}

impl FilterChain {
    pub fn new(plugins: Vec<FilterPlugin>) -> Self {
        Self { plugins }
    }

    pub fn call_hook(&self, hook: HookType, ctx_ptr: *mut std::ffi::c_void) -> HookResult {
        for plugin in &self.plugins {
            if !plugin.hooks.contains(&hook) {
                continue;
            }

            let result = self::safe_call(plugin, hook, ctx_ptr);
            match result {
                HookResult::Skip => return HookResult::Skip,
                HookResult::Continue => continue,
            }
        }
        HookResult::Continue
    }
}

fn safe_call(plugin: &FilterPlugin, hook: HookType, ctx_ptr: *mut std::ffi::c_void) -> HookResult {
    let hook_fn = match plugin.loader.get_hook_fn(hook) {
        Ok(f) => f,
        Err(e) => {
            tracing::error!(plugin = %plugin.name, hook = hook.name(), error = %e,
                "Failed to get hook function");
            return HookResult::Skip;
        }
    };

    let result = catch_unwind(|| {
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
    });

    match result {
        Ok(val) => HookResult::from_i32(val),
        Err(_) => {
            tracing::error!(plugin = %plugin.name, hook = hook.name(), "Plugin panicked");
            HookResult::Skip
        }
    }
}
