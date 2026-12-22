//! ND Matrix 1 Modern Pro-VST GUI library.

pub mod audio;
pub mod branding;
pub mod clipboard;
pub mod file_picker;
pub mod firmware_panel;
pub mod headless_load;
pub mod idle_repaint;
pub mod library;
pub mod modern_ui;
pub mod os_update_panel;
pub mod panel;
pub mod telemetry;
pub mod update;

#[cfg(test)]
mod identity_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_modern_gui_palette_colors() {
        assert_eq!(modern_ui::theme::BG_CHASSIS.r(), 16);
        assert_eq!(modern_ui::theme::BG_CHASSIS.g(), 19);
        assert_eq!(modern_ui::theme::BG_CHASSIS.b(), 26);
    }
}
