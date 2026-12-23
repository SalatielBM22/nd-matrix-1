//! Window scale and size decisions (portable, so they are unit-tested on every OS).
//!
//! NOTE (nd matrix 1): issue #994. Upstream assumed scale 1.0 on Windows until the host called
//! `setContentScaleFactor` (a tiny UI in hosts that never do, or do it too late), and asked for
//! the default logical size even when, multiplied by the scale, it did not fit on the screen.
//! `nord-plugin` includes this file in its tests, because vendored crates are not tested by CI.

/// VERIFIED: the Windows DPI of 100 % scaling = `USER_DEFAULT_SCREEN_DPI` (winuser.h), checked by
/// `dpi_maps_to_the_windows_scale`.
#[cfg_attr(not(windows), allow(dead_code))]
const BASE_DPI: f32 = 96.0;

/// ASSUMED: share of the monitor work area the editor may cover, so the host's plugin window frame
/// and title bar still fit around it. A check in real hosts would confirm it.
const WORK_AREA_SHARE: f32 = 0.9;

/// The scale factor for a Windows DPI value; `0` means the query failed.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn scale_from_dpi(dpi: u32) -> f32 {
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / BASE_DPI
    }
}

/// How much Windows stretches the editor: the monitor DPI over the DPI of the host's window, or
/// `None` when nothing is stretched (or a query failed, `0`). A DPI-unaware window reads 96, so
/// Windows draws its bitmap enlarged and blurry, and no child window in it can opt out (issue #994).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn host_stretch(window_dpi: u32, monitor_dpi: u32) -> Option<f32> {
    (window_dpi != 0 && monitor_dpi > window_dpi).then(|| monitor_dpi as f32 / window_dpi as f32)
}

/// The scales in effect: `(window, report)`. `window` is what the window renders at, `report` what
/// `Editor::size()` multiplies the logical size by. The plugin wrapper multiplies `size()` by the
/// factor the host set, or by 1.0 if it set none, in which case the editor applies `system` itself.
pub(crate) fn scales(host: Option<f32>, system: f32) -> (f32, f32) {
    match host {
        Some(factor) => (factor, 1.0),
        None => (system, system),
    }
}

/// `logical` shrunk per axis so that at `scale` it fits in `work_area` (physical pixels).
pub(crate) fn fit_logical(
    logical: (u32, u32),
    scale: f32,
    work_area: Option<(u32, u32)>,
) -> (u32, u32) {
    let Some((width, height)) = work_area else {
        return logical;
    };
    if scale <= 0.0 || width == 0 || height == 0 {
        return logical;
    }
    let limit = |pixels: u32| (pixels as f32 * WORK_AREA_SHARE / scale).floor().max(1.0) as u32;
    (logical.0.min(limit(width)), logical.1.min(limit(height)))
}

/// The logical size `Editor::size()` reports: a pending resize request, else the stored size. The
/// stored size is shrunk to the work area only while the editor is closed (opening it applies that
/// size). An open window keeps the size it has, so a drag past the limit is reported as applied.
pub(crate) fn logical_size(
    requested: Option<(u32, u32)>,
    stored: (u32, u32),
    open: bool,
    scale: f32,
    work_area: Option<(u32, u32)>,
) -> (u32, u32) {
    match requested {
        Some(requested) => requested,
        None if open => stored,
        None => fit_logical(stored, scale, work_area),
    }
}

/// `logical` in the units of `Editor::size()`.
pub(crate) fn scaled(logical: (u32, u32), report: f32) -> (u32, u32) {
    (
        (logical.0 as f32 * report).round() as u32,
        (logical.1 as f32 * report).round() as u32,
    )
}

/// Whether the window about to open differs from the one the host was told about. `told` is in
/// physical pixels, because the wrapper's multiplier can change between `size()` and the open.
pub(crate) fn needs_resize(told: Option<(u32, u32)>, logical: (u32, u32), scale: f32) -> bool {
    told.is_some_and(|told| told != scaled(logical, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_maps_to_the_windows_scale() {
        assert_eq!(scale_from_dpi(96), 1.0);
        assert_eq!(scale_from_dpi(144), 1.5);
        assert_eq!(scale_from_dpi(288), 3.0);
        assert_eq!(scale_from_dpi(0), 1.0);
    }

    /// Issue #994, still blurry: Ableton Live with auto-scale on, 300 % display.
    #[test]
    fn a_window_below_the_monitor_dpi_is_stretched() {
        assert_eq!(host_stretch(96, 288), Some(3.0));
        assert_eq!(host_stretch(144, 288), Some(2.0));
        assert_eq!(host_stretch(288, 288), None);
        assert_eq!(host_stretch(192, 96), None);
        assert_eq!(host_stretch(0, 288), None);
        assert_eq!(host_stretch(96, 0), None);
    }

    /// Issue #994, small UI: a 300 % display and a host that never sets the factor.
    #[test]
    fn without_a_host_factor_the_system_scale_renders_and_sizes_the_window() {
        let (window, report) = scales(None, 3.0);
        assert_eq!(window, 3.0);
        assert_eq!(scaled((1000, 600), report), (3000, 1800));
    }

    #[test]
    fn a_host_factor_wins_and_is_not_applied_twice() {
        let (window, report) = scales(Some(2.0), 3.0);
        assert_eq!(window, 2.0);
        assert_eq!(scaled((1280, 820), report), (1280, 820));
    }

    /// Issue #994, clipped UI: 1280 x 820 at 300 % is 3840 x 2460, larger than a 4K screen.
    #[test]
    fn a_size_larger_than_the_screen_is_shrunk_to_fit() {
        let fitted = fit_logical((1280, 820), 3.0, Some((3840, 2088)));
        assert_eq!(fitted, (1152, 626));
        assert!(fitted.0 * 3 < 3840 && fitted.1 * 3 < 2088);
    }

    /// A drag past the limit is reported as applied; a closed editor reports the size it will
    /// open with.
    #[test]
    fn only_a_closed_editor_shrinks_the_stored_size() {
        let screen = Some((1920, 1040));
        let big = (1850, 1000);
        assert_eq!(logical_size(Some(big), (800, 600), true, 1.0, screen), big);
        assert_eq!(logical_size(None, big, true, 1.0, screen), big);
        assert_eq!(logical_size(None, big, false, 1.0, screen), (1728, 936));
    }

    /// The host asked for the size before it set its factor: the same logical size is now twice as
    /// many pixels, so the host must be asked to resize. An unchanged pixel size needs no request.
    #[test]
    fn a_resize_is_needed_when_the_pixel_size_changed() {
        let logical = (1280, 820);
        let told = scaled(logical, 1.0);
        assert!(needs_resize(Some(told), logical, 2.0));
        assert!(!needs_resize(Some(scaled(logical, 3.0)), logical, 3.0));
        assert!(!needs_resize(None, logical, 2.0));
    }

    #[test]
    fn a_size_that_fits_or_an_unknown_screen_is_left_alone() {
        assert_eq!(
            fit_logical((1280, 820), 1.0, Some((1920, 1040))),
            (1280, 820)
        );
        assert_eq!(fit_logical((1280, 820), 3.0, None), (1280, 820));
        assert_eq!(fit_logical((1280, 820), 3.0, Some((0, 0))), (1280, 820));
    }
}
