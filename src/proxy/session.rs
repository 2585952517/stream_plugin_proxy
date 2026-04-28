use std::sync::{Arc, Mutex};

use crate::plugin::context::PluginContext;

pub struct ProxySession {
    plugin_ctx: Mutex<Option<Arc<PluginContext>>>,
    handled: Mutex<bool>,
}

impl ProxySession {
    pub fn new() -> Self {
        Self {
            plugin_ctx: Mutex::new(None),
            handled: Mutex::new(false),
        }
    }

    pub fn set_plugin_context(&self, ctx: PluginContext) {
        let mut guard = self.plugin_ctx.lock().unwrap();
        *guard = Some(Arc::new(ctx));
    }

    pub fn plugin_context(&self) -> Arc<PluginContext> {
        let guard = self.plugin_ctx.lock().unwrap();
        guard.as_ref().expect("PluginContext not set").clone()
    }

    pub fn set_handled(&self) {
        let mut h = self.handled.lock().unwrap();
        *h = true;
    }

    pub fn is_handled(&self) -> bool {
        *self.handled.lock().unwrap()
    }

    pub fn as_ptr(&self) -> *mut std::ffi::c_void {
        self as *const _ as *mut std::ffi::c_void
    }
}

impl Default for ProxySession {
    fn default() -> Self {
        Self::new()
    }
}
