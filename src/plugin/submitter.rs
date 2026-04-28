use std::panic::catch_unwind;
use std::sync::Arc;

use super::hooks::HookType;
use super::loader::PluginLoader;

#[derive(Clone)]
pub struct SubmitPlugin {
    pub name: String,
    pub loader: Arc<PluginLoader>,
    pub hooks: Vec<HookType>,
}

pub struct Submitter {
    pub plugins: Vec<SubmitPlugin>,
}

impl Submitter {
    pub fn new(plugins: Vec<SubmitPlugin>) -> Self {
        Self { plugins }
    }

    pub fn trigger(&self, hook: HookType, ctx_ptr: *mut std::ffi::c_void) {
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

            let ctx = ctx_ptr;
            std::thread::spawn(move || {
                let _ = catch_unwind_ignore(|| {
                    type Fn = unsafe extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> i32;
                    let f: Fn = unsafe { std::mem::transmute(hook_fn) };
                    unsafe { let _ = f(ctx, std::ptr::null_mut()); }
                });
            });
        }
    }
}

fn catch_unwind_ignore<F, R>(f: F) -> Option<R>
where
    F: FnOnce() -> R + std::panic::UnwindSafe,
{
    catch_unwind(f).ok()
}
