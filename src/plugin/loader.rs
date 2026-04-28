use libloading::{Library, Symbol};
use std::ffi::CStr;
use std::os::raw::c_char;

use super::hooks::HookType;

unsafe extern "C" {
    fn free(ptr: *mut std::ffi::c_void);
}

pub struct PluginLoader {
    lib: Library,
}

impl PluginLoader {
    pub fn new(path: &str) -> Result<Self, LoaderError> {
        let lib = unsafe { Library::new(path) }
            .map_err(|e| LoaderError::Load(e.to_string()))?;
        Ok(Self { lib })
    }

    pub fn get_plugin_info(&self) -> Result<(String, String), LoaderError> {
        let name_fn: Symbol<unsafe extern "C" fn() -> *const c_char> =
            unsafe { self.lib.get(b"plugin_name") }
                .map_err(|e| LoaderError::Symbol("plugin_name".into(), e.to_string()))?;
        let version_fn: Symbol<unsafe extern "C" fn() -> *const c_char> =
            unsafe { self.lib.get(b"plugin_version") }
                .map_err(|e| LoaderError::Symbol("plugin_version".into(), e.to_string()))?;

        let name_ptr = unsafe { name_fn() };
        let name = unsafe { CStr::from_ptr(name_ptr).to_string_lossy().into_owned() };
        unsafe { free(name_ptr as *mut std::ffi::c_void) };

        let version_ptr = unsafe { version_fn() };
        let version = unsafe { CStr::from_ptr(version_ptr).to_string_lossy().into_owned() };
        unsafe { free(version_ptr as *mut std::ffi::c_void) };

        Ok((name, version))
    }

    pub fn init_plugin(&self, config_json: Option<&str>) -> Result<(), LoaderError> {
        type InitFn = unsafe extern "C" fn(*const c_char) -> i32;
        let init_fn: Symbol<InitFn> = unsafe { self.lib.get(b"init") }
            .map_err(|e| LoaderError::Symbol("init".into(), e.to_string()))?;

        let config_ptr = config_json.map(|s| s.as_ptr() as *const c_char);
        let result = unsafe { init_fn(config_ptr.unwrap_or(std::ptr::null())) };

        if result == 0 {
            Ok(())
        } else {
            Err(LoaderError::Init(result))
        }
    }

    pub fn get_hook_fn(&self, hook: HookType) -> Result<HookFn, LoaderError> {
        let name = hook.name();
        let get_hook: Symbol<unsafe extern "C" fn(*const c_char) -> *mut std::ffi::c_void> =
            unsafe { self.lib.get(b"get_hook") }
                .map_err(|e| LoaderError::Symbol("get_hook".into(), e.to_string()))?;

        let hook_name = std::ffi::CString::new(name).expect("hook name has no null bytes");
        let ptr = unsafe { get_hook(hook_name.as_ptr()) };

        if ptr.is_null() {
            Err(LoaderError::HookNotFound(name.into()))
        } else {
            Ok(HookFn(ptr))
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LoaderError {
    #[error("Failed to load library: {0}")]
    Load(String),
    #[error("Failed to get symbol '{0}': {1}")]
    Symbol(String, String),
    #[error("Init returned error code: {0}")]
    Init(i32),
    #[error("Hook '{0}' not found")]
    HookNotFound(String),
}

unsafe impl Send for LoaderError {}
unsafe impl Sync for LoaderError {}

pub struct HookFn(pub *mut std::ffi::c_void);

unsafe impl Send for HookFn {}
unsafe impl Sync for HookFn {}