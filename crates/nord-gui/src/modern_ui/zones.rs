//! Per-layer KB ZONE, Aux KB and focus state of the Modern UI strips (manual p.18, p.23, p.27-28, p.39).
//!
//! The hardware assigns the *focused* layer of a section to keyboard zones; the four zone LEDs show
//! that layer's set, and only once a split is on. Each layer keeps its own set, so the strips edit
//! the focused layer instead of always layer A.
//!
//! Layer order is the engine's `LayerId` order: Organ A, B, Piano A, B, Synth A, B, C.

use nord_core::engine::zone_code;

/// A section of the instrument with its own layer strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Organ,
    Piano,
    Synth,
}

impl Section {
    /// Section position (organ 0, piano 1, synth 2).
    const fn index(self) -> usize {
        match self {
            Section::Organ => 0,
            Section::Piano => 1,
            Section::Synth => 2,
        }
    }

    /// Number of layers of the section.
    pub const fn layers(self) -> usize {
        match self {
            Section::Organ | Section::Piano => 2,
            Section::Synth => 3,
        }
    }

    /// Index of the section's layer A in the 7-layer arrays.
    pub const fn first_layer(self) -> usize {
        match self {
            Section::Organ => 0,
            Section::Piano => 2,
            Section::Synth => 4,
        }
    }
}

/// Zone sets, Aux KB flags and focus of every layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerKb {
    /// Zone LED set per layer (bit `u` = zone `u + 1`), never empty.
    zones: [u8; 7],
    /// Aux KB flag per layer.
    aux: [bool; 7],
    /// Focused layer of each section (0 = A).
    focus: [usize; 3],
}

impl Default for LayerKb {
    /// Every layer on all four zones: the engine default, so an untouched strip sends nothing.
    fn default() -> Self {
        Self {
            zones: [0b1111; 7],
            aux: [false; 7],
            focus: [0; 3],
        }
    }
}

/// The zone set after a click on zone button `z` (0-based) while `mask` is assigned.
///
/// Toggles the zone when the result is a set the firmware can store (`zone_code` finds a
/// `kKbZone` code for it). Otherwise the click selects that single zone. The last zone of a layer
/// cannot be switched off: a layer always keeps one zone (engine rule of `set_layer_zone_leds`).
pub fn toggle_zone(mask: u8, z: u8) -> u8 {
    let bit = 1u8 << (z & 3);
    let toggled = (mask ^ bit) & 0b1111;
    if toggled == 0 {
        mask & 0b1111
    } else if zone_code(toggled).is_some() {
        toggled
    } else {
        bit
    }
}

impl LayerKb {
    /// Focused layer of `section` (0 = A).
    pub fn focus(&self, section: Section) -> usize {
        self.focus[section.index()].min(section.layers() - 1)
    }

    /// Handles a click on layer button `layer` of `section`; returns whether the layer's ON state
    /// must flip. An off layer is turned on and focused, an on layer that is not focused only takes
    /// the focus, and a click on the focused layer turns it off (the hardware uses a long press).
    pub fn click_layer(&mut self, section: Section, layer: usize, active: bool) -> bool {
        let layer = layer.min(section.layers() - 1);
        let focused = self.focus(section) == layer;
        self.focus[section.index()] = layer;
        !active || focused
    }

    fn slot(&self, section: Section) -> usize {
        section.first_layer() + self.focus(section)
    }

    /// Zone set of the focused layer of `section`.
    pub fn zones(&self, section: Section) -> u8 {
        self.zones[self.slot(section)]
    }

    /// Sets the zone set of the focused layer of `section`; an empty set is ignored.
    pub fn set_zones(&mut self, section: Section, leds: u8) {
        if leds & 0b1111 != 0 {
            let i = self.slot(section);
            self.zones[i] = leds & 0b1111;
        }
    }

    /// Aux KB flag of the focused layer of `section`.
    pub fn aux(&self, section: Section) -> bool {
        self.aux[self.slot(section)]
    }

    /// Sets the Aux KB flag of the focused layer of `section`.
    pub fn set_aux(&mut self, section: Section, on: bool) {
        let i = self.slot(section);
        self.aux[i] = on;
    }

    /// Zones used by any layer of `section` (for the footer split rail).
    pub fn section_zones(&self, section: Section) -> u8 {
        let b = section.first_layer();
        self.zones[b..b + section.layers()]
            .iter()
            .fold(0, |acc, z| acc | z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_put_every_layer_on_all_zones_like_the_engine() {
        let kb = LayerKb::default();
        for s in [Section::Organ, Section::Piano, Section::Synth] {
            assert_eq!(kb.zones(s), 0b1111);
            assert_eq!(kb.focus(s), 0);
        }
    }

    #[test]
    fn zones_belong_to_the_focused_layer() {
        let mut kb = LayerKb::default();
        assert!(
            kb.click_layer(Section::Synth, 1, false),
            "off layer turns on"
        );
        kb.set_zones(Section::Synth, 0b1100);
        assert_eq!(kb.zones(Section::Synth), 0b1100);
        kb.click_layer(Section::Synth, 0, true);
        assert_eq!(kb.zones(Section::Synth), 0b1111, "layer A is untouched");
        kb.click_layer(Section::Synth, 2, true);
        assert_eq!(kb.zones(Section::Synth), 0b1111, "layer C is untouched");
        assert_eq!(kb.section_zones(Section::Synth), 0b1111);
        kb.click_layer(Section::Synth, 1, true);
        assert_eq!(kb.zones(Section::Synth), 0b1100);
        assert_eq!(kb.zones(Section::Organ), 0b1111, "other sections too");
    }

    #[test]
    fn a_click_focuses_an_unfocused_layer_and_only_the_focused_one_turns_off() {
        let mut kb = LayerKb::default();
        assert!(
            !kb.click_layer(Section::Piano, 1, true),
            "active, unfocused: focus only"
        );
        assert_eq!(kb.focus(Section::Piano), 1);
        assert!(
            kb.click_layer(Section::Piano, 1, true),
            "focused: turns off"
        );
        assert!(
            kb.click_layer(Section::Piano, 0, false),
            "off layer: turns on"
        );
        assert_eq!(kb.focus(Section::Piano), 0);
    }

    #[test]
    fn aux_flag_is_per_layer() {
        let mut kb = LayerKb::default();
        kb.click_layer(Section::Organ, 1, true);
        kb.set_aux(Section::Organ, true);
        kb.click_layer(Section::Organ, 0, true);
        assert!(!kb.aux(Section::Organ));
        kb.click_layer(Section::Organ, 1, true);
        assert!(kb.aux(Section::Organ));
    }

    #[test]
    fn an_empty_zone_set_is_ignored() {
        let mut kb = LayerKb::default();
        kb.set_zones(Section::Piano, 0);
        assert_eq!(kb.zones(Section::Piano), 0b1111);
    }

    #[test]
    fn toggle_only_yields_sets_the_firmware_can_store() {
        assert_eq!(
            toggle_zone(0b1111, 0),
            0b1110,
            "drop zone 1: zones 2-4 (code exists)"
        );
        assert_eq!(toggle_zone(0b0011, 2), 0b0111, "extend 1-2 to 1-3");
        assert_eq!(
            toggle_zone(0b0001, 2),
            0b0100,
            "1 + 3 has no code: select zone 3 alone"
        );
        assert_eq!(
            toggle_zone(0b1111, 1),
            0b0010,
            "2 + 3 + 4 minus 2 is 1,3,4: no code"
        );
        assert_eq!(toggle_zone(0b0100, 2), 0b0100, "the last zone stays");
        for mask in 1u8..16 {
            for z in 0..4 {
                let r = toggle_zone(mask, z);
                assert!(
                    r != 0 && zone_code(r).is_some() || r == mask,
                    "{mask:04b} z{z}"
                );
            }
        }
    }
}
