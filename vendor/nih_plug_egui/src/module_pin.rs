//! Keeps the plugin DLL and `opengl32.dll` mapped until the host process exits (Windows only).
//!
//! NOTE (nd matrix 1): issue #629. VSTHost 1.7 still crashed on closing the plugin after the editor
//! window was destroyed synchronously (items 4 and 6 of `README-VENDORED.md`). The 0.1.8 report
//! shows RDX = 0x1C (`WM_ACTIVATEAPP`) and RIP in no loaded module, reached through MFC's
//! `_AfxActivationWndProc`, which MFC installs only on TOP-LEVEL windows created on its thread. Our
//! editor is a `WS_CHILD` window, so the leftover window belongs to code loaded through this DLL
//! (the OpenGL driver that `opengl32.dll` loads, or this DLL itself), and it outlived the
//! `FreeLibrary` that unloaded that code. Renoise keeps OpenGL loaded for its own UI, which fits it
//! not crashing. Pinning removes the whole class: after the first editor open no code this plugin
//! brought in can be unmapped while a window of it may still receive messages.

use std::ffi::c_void;

/// `GET_MODULE_HANDLE_EX_FLAG_PIN`: the module stays loaded until the process ends.
/// VERIFIED: value 0x1 = Windows SDK `libloaderapi.h`, checked by `pin_keeps_a_module_mapped`.
const FLAG_PIN: u32 = 0x1;
/// `GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS`: the name argument is an address inside the module.
/// VERIFIED: value 0x4 = Windows SDK `libloaderapi.h`, checked by `pin_by_address_keeps_a_module_mapped`.
const FLAG_FROM_ADDRESS: u32 = 0x4;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
}

/// Pin this DLL (the module that contains this function) and `opengl32.dll`. Called on every
/// editor open; pinning an already pinned module is a no-op. Returns whether both were pinned.
pub fn pin_plugin_modules() -> bool {
    let this = pin_module_containing(pin_plugin_modules as *const () as *const c_void);
    let gl = pin_loaded_module("opengl32.dll");
    this && gl
}

/// Pin the module that contains `address`.
pub fn pin_module_containing(address: *const c_void) -> bool {
    let mut module = std::ptr::null_mut();
    // SAFETY: with FROM_ADDRESS the name argument is only used as an address to look up.
    unsafe { GetModuleHandleExW(FLAG_PIN | FLAG_FROM_ADDRESS, address as *const u16, &mut module) != 0 }
}

/// Pin an already loaded module by file name. A module that is not loaded is not loaded here.
pub fn pin_loaded_module(name: &str) -> bool {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut module = std::ptr::null_mut();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
    unsafe { GetModuleHandleExW(FLAG_PIN, wide.as_ptr(), &mut module) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn is_loaded(name: &str) -> bool {
        !unsafe { GetModuleHandleW(wide(name).as_ptr()) }.is_null()
    }

    /// Load `name`, run `pin`, free it, and report whether it is still mapped. `name` must not be
    /// loaded by anything else in the test process, so the control (no pin) unloads it.
    fn survives_free(name: &str, pin: impl FnOnce(*mut c_void) -> bool) -> bool {
        assert!(!is_loaded(name), "{name} is already loaded, pick another DLL for this test");
        let module = unsafe { LoadLibraryW(wide(name).as_ptr()) };
        assert!(!module.is_null(), "LoadLibraryW({name}) failed");
        assert!(pin(module), "pin of {name} failed");
        assert!(unsafe { FreeLibrary(module) } != 0);
        is_loaded(name)
    }

    /// Control: without a pin the DLL unloads, which is what happens to the plugin in VSTHost.
    #[test]
    fn unpinned_module_unloads() {
        assert!(!survives_free("hid.dll", |_| true));
    }

    #[test]
    fn pin_keeps_a_module_mapped() {
        assert!(survives_free("cabinet.dll", |_| pin_loaded_module("cabinet.dll")));
    }

    #[test]
    fn pin_by_address_keeps_a_module_mapped() {
        assert!(survives_free("wtsapi32.dll", |module| {
            let address = unsafe { GetProcAddress(module, c"WTSFreeMemory".as_ptr().cast()) };
            assert!(!address.is_null());
            pin_module_containing(address)
        }));
    }

    #[test]
    fn a_module_that_is_not_loaded_is_not_pinned() {
        assert!(!pin_loaded_module("this-dll-does-not-exist-629.dll"));
    }

    #[test]
    fn pin_plugin_modules_pins_this_module() {
        // `opengl32.dll` is not loaded by the test binary, so only this module can be pinned here.
        let gl_loaded = is_loaded("opengl32.dll");
        assert_eq!(pin_plugin_modules(), gl_loaded);
        assert!(pin_module_containing(pin_plugin_modules as *const () as *const c_void));
    }
}
