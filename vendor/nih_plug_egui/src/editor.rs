//! An [`Editor`] implementation for egui.

use crate::dpi;
use crate::egui::Vec2;
use crate::egui::ViewportCommand;
use crate::EguiState;
use baseview::gl::GlConfig;
use baseview::PhySize;
use baseview::{Size, WindowHandle, WindowOpenOptions, WindowScalePolicy};
use crossbeam::atomic::AtomicCell;
use egui_baseview::egui::Context;
use egui_baseview::EguiWindow;
use nih_plug::prelude::{Editor, GuiContext, ParamSetter, ParentWindowHandle};
use parking_lot::RwLock;
use raw_window_handle::{HasRawWindowHandle, RawWindowHandle};
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// An [`Editor`] implementation that calls an egui draw loop.
pub(crate) struct EguiEditor<T> {
    pub(crate) egui_state: Arc<EguiState>,
    /// The plugin's state. This is kept in between editor openenings.
    pub(crate) user_state: Arc<RwLock<T>>,

    /// The user's build function. Applied once at the start of the application.
    pub(crate) build: Arc<dyn Fn(&Context, &mut T) + 'static + Send + Sync>,
    /// The user's update function.
    pub(crate) update: Arc<dyn Fn(&Context, &ParamSetter, &mut T) + 'static + Send + Sync>,

    /// The scaling factor reported by the host, if any. On macOS this will never be set and we
    /// should use the system scaling factor instead.
    pub(crate) scaling_factor: AtomicCell<Option<f32>>,

    /// NOTE (nd matrix 1): issue #994. The Windows DPI scale, used while the host set no factor.
    /// `None` until the editor has been attached to a window.
    pub(crate) window_scale: AtomicCell<Option<f32>>,
    /// Work area of the monitor the editor was last attached on, in physical pixels.
    pub(crate) work_area: AtomicCell<Option<(u32, u32)>>,
    /// The window size `size()` last told the host, in physical pixels.
    pub(crate) reported_size: AtomicCell<Option<(u32, u32)>>,
}

impl<T> EguiEditor<T> {
    /// `(window scale, size() multiplier, work area)`. Before the editor is attached the values come
    /// from the primary monitor. Only Windows reports anything; elsewhere nothing changes.
    fn display(&self) -> (f32, f32, Option<(u32, u32)>) {
        #[cfg(windows)]
        let (system, work_area) = (
            self.window_scale.load().unwrap_or_else(win32::system_scale),
            self.work_area.load().or_else(win32::primary_work_area),
        );
        #[cfg(not(windows))]
        let (system, work_area) = (
            self.window_scale.load().unwrap_or(1.0),
            self.work_area.load(),
        );
        let (window, report) = dpi::scales(self.scaling_factor.load(), system);
        (window, report, work_area)
    }
}

/// This version of `baseview` uses a different version of `raw_window_handle than NIH-plug, so we
/// need to adapt it ourselves.
struct ParentWindowHandleAdapter(nih_plug::editor::ParentWindowHandle);

unsafe impl HasRawWindowHandle for ParentWindowHandleAdapter {
    fn raw_window_handle(&self) -> RawWindowHandle {
        match self.0 {
            ParentWindowHandle::X11Window(window) => {
                let mut handle = raw_window_handle::XcbWindowHandle::empty();
                handle.window = window;
                RawWindowHandle::Xcb(handle)
            }
            ParentWindowHandle::AppKitNsView(ns_view) => {
                let mut handle = raw_window_handle::AppKitWindowHandle::empty();
                handle.ns_view = ns_view;
                RawWindowHandle::AppKit(handle)
            }
            ParentWindowHandle::Win32Hwnd(hwnd) => {
                let mut handle = raw_window_handle::Win32WindowHandle::empty();
                handle.hwnd = hwnd;
                RawWindowHandle::Win32(handle)
            }
        }
    }
}

impl<T> Editor for EguiEditor<T>
where
    T: 'static + Send + Sync,
{
    fn spawn(
        &self,
        parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn std::any::Any + Send> {
        let build = self.build.clone();
        let update = self.update.clone();
        let state = self.user_state.clone();
        let egui_state = self.egui_state.clone();

        // NOTE (nd matrix 1): issue #994. Read the DPI and screen of the parent's monitor, shrink
        // the window to fit, and ask the host to resize if it was told another size before.
        #[cfg(windows)]
        if let ParentWindowHandle::Win32Hwnd(hwnd) = parent {
            self.window_scale.store(Some(win32::window_scale(hwnd)));
            self.work_area.store(win32::monitor_work_area(hwnd));
            egui_state.set_host_stretch(win32::host_stretch(hwnd));
        }
        let (window_scale, _, work_area) = self.display();
        let (unscaled_width, unscaled_height) =
            dpi::fit_logical(self.egui_state.size(), window_scale, work_area);
        self.egui_state
            .size
            .store((unscaled_width, unscaled_height));
        if dpi::needs_resize(
            self.reported_size.load(),
            (unscaled_width, unscaled_height),
            window_scale,
        ) {
            self.egui_state
                .set_requested_size((unscaled_width, unscaled_height));
        }
        // Windows renders at the scale `size()` was computed with; elsewhere the host's factor, or
        // the system scale on macOS.
        #[cfg(windows)]
        let scaling_factor = Some(window_scale);
        #[cfg(not(windows))]
        let scaling_factor = self.scaling_factor.load();
        let window = EguiWindow::open_parented(
            &ParentWindowHandleAdapter(parent),
            WindowOpenOptions {
                title: String::from("egui window"),
                // Baseview should be doing the DPI scaling for us
                size: Size::new(unscaled_width as f64, unscaled_height as f64),
                // NOTE: For some reason passing 1.0 here causes the UI to be scaled on macOS but
                //       not the mouse events.
                scale: scaling_factor
                    .map(|factor| WindowScalePolicy::ScaleFactor(factor as f64))
                    .unwrap_or(WindowScalePolicy::SystemScaleFactor),

                #[cfg(feature = "opengl")]
                gl_config: Some(GlConfig {
                    version: (3, 2),
                    red_bits: 8,
                    blue_bits: 8,
                    green_bits: 8,
                    alpha_bits: 8,
                    depth_bits: 24,
                    stencil_bits: 8,
                    samples: None,
                    srgb: true,
                    double_buffer: true,
                    vsync: true,
                    ..Default::default()
                }),
            },
            Default::default(),
            state,
            move |egui_ctx, _queue, state| build(egui_ctx, &mut state.write()),
            move |egui_ctx, queue, state| {
                let setter = ParamSetter::new(context.as_ref());

                // If the window was requested to resize
                // NOTE (nd matrix 1): upstream took the request out of `requested_size` before
                // calling `request_resize()`, which reads `Editor::size()`; that then returned the
                // OLD size, so the host was asked to keep its size while egui drew at the new one.
                // The request now stays set during the call.
                if let Some(new_size) = egui_state.requested_size.load() {
                    let ok = context.request_resize();
                    egui_state.requested_size.store(None);
                    if ok {
                        // Resize the content of egui window
                        let ppp = egui_ctx.native_pixels_per_point().unwrap_or(1.0);
                        queue.resize(PhySize::new(
                            (new_size.0 as f32 * ppp).round() as u32,
                            (new_size.1 as f32 * ppp).round() as u32,
                        ));
                        egui_ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                            new_size.0 as f32,
                            new_size.1 as f32,
                        )));

                        // Update the state
                        egui_state.size.store(new_size);
                    }
                }

                // For now, just always redraw. Most plugin GUIs have meters, and those almost always
                // need a redraw. Later we can try to be a bit more sophisticated about this. Without
                // this we would also have a blank GUI when it gets first opened because most DAWs open
                // their GUI while the window is still unmapped.
                // An editor that installed a change probe says itself when a pass is needed
                // (D463); the window's heartbeat covers the unmapped-window case.
                if egui_baseview::pass_gate::ChangeProbe::of(egui_ctx).is_none() {
                    egui_ctx.request_repaint();
                }
                (update)(egui_ctx, &setter, &mut state.write());
            },
        );

        // NOTE (nd matrix 1): issue #629. The window and its GL context exist now (baseview creates
        // both inside `open_parented` on this thread), so pin this DLL and `opengl32.dll`: the host
        // may unload the plugin while a top-level window of the GL driver or of this DLL is still
        // alive, and the next message to it would run unmapped code. See `module_pin.rs`.
        #[cfg(windows)]
        crate::module_pin::pin_plugin_modules();

        self.egui_state.open.store(true, Ordering::Release);
        Box::new(EguiEditorHandle {
            egui_state: self.egui_state.clone(),
            window,
        })
    }

    /// Size of the editor window
    fn size(&self) -> (u32, u32) {
        let (window_scale, report, work_area) = self.display();
        // This method will be used to ask the host for new size.
        // If the editor is currently being resized and new size hasn't been consumed and set yet, return new requested size.
        let logical = dpi::logical_size(
            self.egui_state.requested_size.load(),
            self.egui_state.size(),
            self.egui_state.is_open(),
            window_scale,
            work_area,
        );
        self.reported_size
            .store(Some(dpi::scaled(logical, window_scale)));
        dpi::scaled(logical, report)
    }

    fn set_scale_factor(&self, factor: f32) -> bool {
        // If the editor is currently open then the host must not change the current HiDPI scale as
        // we don't have a way to handle that. Ableton Live does this.
        if self.egui_state.is_open() {
            return false;
        }

        self.scaling_factor.store(Some(factor));
        true
    }

    fn param_value_changed(&self, _id: &str, _normalized_value: f32) {
        // As mentioned above, for now we'll always force a redraw to allow meter widgets to work
        // correctly. In the future we can use an `Arc<AtomicBool>` and only force a redraw when
        // that boolean is set.
    }

    fn param_modulation_changed(&self, _id: &str, _modulation_offset: f32) {}

    fn param_values_changed(&self) {
        // Same
    }
}

/// The window handle used for [`EguiEditor`].
struct EguiEditorHandle {
    egui_state: Arc<EguiState>,
    window: WindowHandle,
}

/// The window handle enum stored within 'WindowHandle' contains raw pointers. Is there a way around
/// having this requirement?
unsafe impl Send for EguiEditorHandle {}

impl Drop for EguiEditorHandle {
    fn drop(&mut self) {
        self.egui_state.open.store(false, Ordering::Release);

        // NOTE (nd matrix 1): `WindowHandle::close()` only POSTS a close message, so on Windows the
        // window (and its `wnd_proc`, which lives in this DLL) was destroyed later by the host's
        // message pump. Hosts such as VSTHost unload the plugin right after `removed()`, so the next
        // message called a window proc in unmapped code (0xC0000005 on closing the VST3, issue #629).
        // Destroy it synchronously here: `removed()` runs on the thread that created the window. If
        // that fails (a host dropping the handle on another thread), the window procedure is
        // replaced by `DefWindowProcW` instead of falling back to the posted close.
        #[cfg(windows)]
        if self.window.is_open() {
            if let RawWindowHandle::Win32(handle) = self.window.raw_window_handle() {
                win32::close_window_now(handle.hwnd);
                return;
            }
        }

        // XXX: This should automatically happen when the handle gets dropped, but apparently not
        self.window.close();
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    use crate::close_plan::{plan, CloseStep};
    use crate::dpi::scale_from_dpi;

    const SPI_GETWORKAREA: u32 = 0x0030;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    impl Rect {
        fn extent(&self) -> Option<(u32, u32)> {
            let (w, h) = (self.right - self.left, self.bottom - self.top);
            (w > 0 && h > 0).then_some((w as u32, h as u32))
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct MonitorInfo {
        size: u32,
        monitor: Rect,
        work: Rect,
        flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetDpiForSystem() -> u32;
        fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, ini: u32) -> i32;
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    }

    /// Both DPI queries answer 96 to a DPI-unaware caller, whose window Windows stretches itself.
    pub fn system_scale() -> f32 {
        // SAFETY: takes no arguments.
        scale_from_dpi(unsafe { GetDpiForSystem() })
    }

    pub fn window_scale(hwnd: *mut c_void) -> f32 {
        // SAFETY: accepts any handle value and returns 0 for an invalid one.
        scale_from_dpi(unsafe { GetDpiForWindow(hwnd) })
    }

    pub fn primary_work_area() -> Option<(u32, u32)> {
        let mut rect = Rect::default();
        // SAFETY: `SPI_GETWORKAREA` writes one `RECT`.
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut Rect).cast(), 0)
        };
        (ok != 0).then(|| rect.extent()).flatten()
    }

    pub fn monitor_work_area(hwnd: *mut c_void) -> Option<(u32, u32)> {
        let mut info = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a `MONITORINFO` with its size set.
        let ok = unsafe {
            GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut info,
            )
        };
        (ok != 0).then(|| info.work.extent()).flatten()
    }

    const MDT_EFFECTIVE_DPI: i32 = 0;
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

    #[link(name = "user32")]
    extern "system" {
        fn SetThreadDpiAwarenessContext(context: isize) -> isize;
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(monitor: *mut c_void, kind: i32, x: *mut u32, y: *mut u32) -> i32;
    }

    /// See [`crate::dpi::host_stretch`]. The monitor is asked as a per-monitor aware thread, because
    /// Windows answers 96 to an unaware one, which is what an auto-scaling host's thread is.
    pub fn host_stretch(hwnd: *mut c_void) -> Option<f32> {
        let (mut x, mut y) = (0u32, 0u32);
        // SAFETY: the calls accept any handle value, `x` and `y` are valid for writes, and the
        // thread's previous awareness is restored before returning.
        let window_dpi = unsafe {
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) != 0 {
                x = 0;
            }
            if previous != 0 {
                SetThreadDpiAwarenessContext(previous);
            }
            GetDpiForWindow(hwnd)
        };
        crate::dpi::host_stretch(window_dpi, x)
    }

    const GWLP_WNDPROC: i32 = -4;

    #[link(name = "user32")]
    extern "system" {
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn IsWindow(hwnd: *mut c_void) -> i32;
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> isize;
        fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    }

    /// Close `hwnd` so that no message can reach this DLL afterwards: destroy it, and if it survives
    /// (`DestroyWindow` only works on the creating thread) replace its procedure with user32's
    /// `DefWindowProcW`. The baseview state of a neutralised window is leaked on purpose.
    pub fn close_window_now(hwnd: *mut c_void) {
        let destroyed = destroy_window_now(hwnd);
        // SAFETY: `IsWindow` accepts any handle value.
        let alive = !hwnd.is_null() && unsafe { IsWindow(hwnd) } != 0;
        if plan(destroyed, alive) == CloseStep::Neutralise {
            // SAFETY: changing a window procedure of a window of this process is allowed from any
            // thread; `DefWindowProcW` lives in user32, which stays mapped.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, DefWindowProcW as *const () as usize as isize) };
        }
    }

    /// Destroy `hwnd` before returning (baseview's own close is asynchronous). Returns whether the
    /// window was destroyed; `WM_NCDESTROY` frees the baseview window state inside this call.
    pub fn destroy_window_now(hwnd: *mut c_void) -> bool {
        if hwnd.is_null() {
            return false;
        }
        // SAFETY: `hwnd` came from a live baseview window created on this thread.
        unsafe { DestroyWindow(hwnd) != 0 }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[link(name = "user32")]
        extern "system" {
            fn CreateWindowExW(
                ex: u32,
                class: *const u16,
                name: *const u16,
                style: u32,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                parent: *mut c_void,
                menu: *mut c_void,
                inst: *mut c_void,
                param: *mut c_void,
            ) -> *mut c_void;
        }

        fn wide(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        }

        /// The window is gone when the call returns (a posted close message would leave it alive).
        #[test]
        fn destroy_window_now_destroys_synchronously() {
            let class = wide("STATIC");
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0,
                    0,
                    0,
                    10,
                    10,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            assert!(!hwnd.is_null(), "test window not created");
            assert_eq!(unsafe { IsWindow(hwnd) }, 1);
            assert!(destroy_window_now(hwnd));
            assert_eq!(unsafe { IsWindow(hwnd) }, 0, "window outlived the call");
        }

        #[test]
        fn destroy_window_now_rejects_null() {
            assert!(!destroy_window_now(std::ptr::null_mut()));
        }
    }
}
