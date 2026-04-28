use tokio::task;

use super::hooks::HookType;
use super::loader::{HookFn, PluginLoader};
use crate::plugin::context::PluginContext;

#[derive(Clone)]
pub struct SubmitPlugin {
    pub name: String,
    pub loader: std::sync::Arc<PluginLoader>,
    pub hooks: Vec<HookType>,
}

unsafe impl Send for SubmitPlugin {}
unsafe impl Sync for SubmitPlugin {}

pub struct Submitter {
    pub plugins: Vec<SubmitPlugin>,
}

impl Submitter {
    pub fn new(plugins: Vec<SubmitPlugin>) -> Self {
        Self { plugins }
    }

    pub async fn trigger(&self, hook: HookType, _ctx: &PluginContext) {
        for plugin in &self.plugins {
            if !plugin.hooks.contains(&hook) {
                continue;
            }

            let hook_fn = match plugin.loader.get_hook_fn(hook) {
                Ok(f) => f,
                Err(e) => {
                    tracing::warn!(plugin = %plugin.name, error = %e, "Submit hook not found");
                    continue;
                }
            };

            let plugin_name = plugin.name.clone();
            let hook_type = hook;

            task::spawn_blocking(move || {
                unsafe { run_hook(hook_type, hook_fn); }
                tracing::debug!(plugin = %plugin_name, "Submit hook completed");
            }).await.ok();
        }
    }
}

unsafe fn run_hook(hook: HookType, hook_fn: HookFn) {
    match hook {
        HookType::RequestFilter | HookType::EarlyRequestFilter => {
            type Fn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> i32;
            let f: Fn = unsafe { std::mem::transmute(hook_fn) };
            unsafe { let _ = f(std::ptr::null_mut(), std::ptr::null_mut()); }
        },
        HookType::Logging => {
            type Fn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, i32, *const std::os::raw::c_char) -> i32;
            let f: Fn = unsafe { std::mem::transmute(hook_fn) };
            unsafe { let _ = f(std::ptr::null_mut(), std::ptr::null_mut(), 0, std::ptr::null()); }
        },
        _ => {}
    }
}
