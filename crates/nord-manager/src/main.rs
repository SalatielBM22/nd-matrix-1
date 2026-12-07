//! `nord-manager`: window of the offline sound library manager (Portuguese name:
//! "Gerenciador ND"). All the logic lives in the library; see `nord_manager::ui`.

#![cfg_attr(not(test), windows_subsystem = "windows")]

use eframe::egui;
use nord_manager::ui::{ManagerApp, DISPLAY_NAME};
use std::path::Path;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(DISPLAY_NAME)
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    let mut app = ManagerApp::new();
    for arg in std::env::args().skip(1) {
        app.open_path(Path::new(&arg));
    }
    eframe::run_native(DISPLAY_NAME, options, Box::new(|_| Ok(Box::new(app))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_named_for_the_product() {
        assert_eq!(DISPLAY_NAME, "ND Manager");
    }
}
