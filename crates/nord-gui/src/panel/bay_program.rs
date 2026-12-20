//! Program, catalog, morph, split, clock, store, and menu state models shared with
//! [`crate::modern_ui`], [`crate::library`], and `nord-plugin`.

#![cfg_attr(test, allow(clippy::field_reassign_with_default))]

pub mod actions;
pub mod catalog;
pub mod clock;
pub mod edited;
pub mod frame;
pub mod fw_messages;
pub mod host_requests;
pub mod import;
pub mod list;
pub mod menu_actions;
pub mod menu_labels;
pub mod model;
pub mod morph;
pub mod name;
pub mod nav;
pub mod organize;
pub mod organize_presets;
pub mod popups;
pub mod preset_browse;
pub mod preset_store;
pub mod preset_user;
pub mod soft;
pub mod split;
pub mod store;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_display_name_strips_extension() {
        assert_eq!(catalog::display_name("Programs/Grand.ns4p"), "Grand");
    }
}
