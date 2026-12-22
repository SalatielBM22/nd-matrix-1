//! The parameter groups of the program hold (`ProgramHold`, D218) and the id-to-group map.
//!
//! `hold_armed` in the saved project (`library_state.rs`, D264) stores these as bit positions:
//! the order of [`Group`] is a persisted format. Append new groups at the end, never reorder or
//! remove one (pinned by `group_bit_positions_are_a_persisted_format`).

/// A set of host parameters that the block sync writes together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Group {
    /// Layer enables, scene II switch and the split points.
    Layers,
    /// The seven layer levels, the master level (the engine level is their product) and the
    /// master compressor, which a program also stores.
    Levels,
    /// Organ model, drawbars, percussion, rotary (`organ_*`, `drawbar_*`, `rotary_*`).
    Organ,
    /// Piano category, timbre, string resonance, pedal noise (Touch has its own rule, D169).
    Piano,
    /// The shared synth oscillator mode, filter and envelope (`synth_*`).
    Synth,
    Morph,
    LayerFx,
    LayerFxSelectors,
    LayerFxExtra,
    LayerFxSharing,
    LayerFxVariation,
    PianoLayers,
    SynthLayers,
    SynthMod,
    SynthGate,
    SynthPattern,
    Pedals,
    PedalAssign,
    System,
    AuxKb,
    OrganLayers,
    OrganLive,
    OrganExtra,
    PianoExtra,
    MidiMenu,
    Output,
    MenuExtras,
    /// `fwx_*`: the firmware-law switches, also set by the firmware panel.
    Firmware,
    /// `prog_*`: transpose and program level.
    ProgramArea,
    /// Transport tempo, wheels and the MIDI routing mode: always the host's.
    Live,
    /// `synth_b_osc_mode` alone, so an edit of one layer's mode leaves the Synth group held.
    SynthModeB,
    /// `synth_c_osc_mode` alone.
    SynthModeC,
}

impl Group {
    /// Groups a program load holds: everything except [`Group::Live`] and [`Group::Firmware`].
    ///
    /// The firmware switches are engine behaviour flags, not program data (`firmware_params.rs`):
    /// a program load leaves them alone, only the firmware panel holds them.
    pub const PROGRAM: u32 = ALL & !(1 << Group::Live as u32) & !(1 << Group::Firmware as u32);
    /// Groups a firmware-options load holds.
    pub const FIRMWARE: u32 = 1 << Group::Firmware as u32;

    pub(crate) const fn bit(self) -> u32 {
        1 << self as u32
    }
}

pub(super) const ALL: u32 = u32::MAX >> (31 - Group::SynthModeC as u32);

/// Group of a host parameter id (the part before the first `_` names the family).
///
/// Every id of `Stage4Params` must map to something other than `None`;
/// `tests::every_host_parameter_belongs_to_a_group` fails for a family added without a choice.
pub fn group_of(id: &str) -> Option<Group> {
    let family = id.split('_').next()?;
    let tail = |suffix: &str| id.ends_with(suffix);
    // Rack power is a bypass switch of the host, not program data: it never joins the FX-extra group
    // (a rack toggle would release the loaded FX-extra settings of all seven layers).
    if id.starts_with("fxx_rack_on_") {
        return Some(Group::Live);
    }
    match id {
        "synth_b_osc_mode" => return Some(Group::SynthModeB),
        "synth_c_osc_mode" => return Some(Group::SynthModeC),
        _ => {}
    }
    Some(match family {
        "master" if id == "master_level" || id == "master_compressor" => Group::Levels,
        // `library_program` picks the program itself: a load must not re-arm anything.
        "master" | "midi" | "mod" | "control" | "aftertouch" | "library" => Group::Live,
        "split" | "layer" => Group::Layers,
        "organ" | "piano" | "synth" if tail("_enabled") => Group::Layers,
        "organ" | "piano" | "synth" if tail("_level") => Group::Levels,
        "organ" | "drawbar" | "rotary" => Group::Organ,
        "piano" => Group::Piano,
        "synth" => Group::Synth,
        "morph" => Group::Morph,
        "fx" => Group::LayerFx,
        "fxsel" => Group::LayerFxSelectors,
        "fxx" => Group::LayerFxExtra,
        "fxy" => Group::LayerFxSharing,
        "fxz" => Group::LayerFxVariation,
        "pianox" => Group::PianoLayers,
        "synthx" => Group::SynthLayers,
        "synthm" => Group::SynthMod,
        "synthg" => Group::SynthGate,
        "synthp" => Group::SynthPattern,
        "ped" => Group::Pedals,
        "pedx" => Group::PedalAssign,
        "sys" => Group::System,
        "auxkb" => Group::AuxKb,
        "organx" => Group::OrganLayers,
        "organz" => Group::OrganLive,
        "organy" => Group::OrganExtra,
        "pianoy" => Group::PianoExtra,
        "midix" => Group::MidiMenu,
        "outx" => Group::Output,
        "menx" => Group::MenuExtras,
        "fwx" => Group::Firmware,
        "prog" => Group::ProgramArea,
        _ => return None,
    })
}

/// Bit of a `Levels` parameter in the per-parameter moved mask (D328): master level, master
/// compressor, then the seven layer levels in engine order.
pub const LEVEL_MASTER: u32 = 1;
pub const LEVEL_COMPRESSOR: u32 = 1 << 1;
/// Bit of layer level `i` (engine order: organ A/B, piano A/B, synth A/B/C).
pub const fn level_layer_bit(i: usize) -> u32 {
    1 << (2 + i)
}
pub const LEVEL_LAYERS: u32 = 0x7F << 2;

/// Moved-mask bit of a `Levels` parameter id, `0` for every other id.
pub fn level_bit(id: &str) -> u32 {
    match id {
        "master_level" => LEVEL_MASTER,
        "master_compressor" => LEVEL_COMPRESSOR,
        "organ_a_level" => level_layer_bit(0),
        "organ_b_level" => level_layer_bit(1),
        "piano_a_level" => level_layer_bit(2),
        "piano_b_level" => level_layer_bit(3),
        "synth_a_level" => level_layer_bit(4),
        "synth_b_level" => level_layer_bit(5),
        "synth_c_level" => level_layer_bit(6),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::Stage4Params;

    #[test]
    fn level_bits_cover_exactly_the_levels_group() {
        use nih_plug::prelude::Params;
        let p = Stage4Params::default();
        let mut all = 0;
        for (id, _, _) in p.param_map() {
            let b = level_bit(&id);
            assert_eq!(b != 0, group_of(&id) == Some(Group::Levels), "{id}");
            assert_eq!(all & b, 0, "{id} reuses a bit");
            all |= b;
        }
        assert_eq!(all, LEVEL_MASTER | LEVEL_COMPRESSOR | LEVEL_LAYERS);
    }
    use nih_plug::prelude::Params;

    #[test]
    fn every_host_parameter_belongs_to_a_group() {
        let p = Stage4Params::default();
        let unmapped: Vec<_> = p
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .filter(|id| group_of(id).is_none())
            .collect();
        assert!(unmapped.is_empty(), "no hold group for {unmapped:?}");
    }

    #[test]
    fn top_level_families_map_as_documented() {
        let g = |id| group_of(id).unwrap();
        assert_eq!(g("master_level"), Group::Levels);
        assert_eq!(g("master_compressor"), Group::Levels);
        assert_eq!(g("master_bpm"), Group::Live);
        assert_eq!(g("mod_wheel"), Group::Live);
        assert_eq!(g("organ_a_enabled"), Group::Layers);
        assert_eq!(g("synth_c_level"), Group::Levels);
        assert_eq!(g("drawbar_b_9_1"), Group::Organ);
        assert_eq!(g("piano_category"), Group::Piano);
        assert_eq!(g("synth_attack"), Group::Synth);
        assert_eq!(g("synthx_glide_1"), Group::SynthLayers);
        assert_eq!(g("fwx_arp_walk"), Group::Firmware);
        assert_eq!(g("fx_drive_3"), Group::LayerFx);
        assert_eq!(group_of("unknown_thing"), None);
    }

    #[test]
    fn a_program_load_holds_everything_but_live_and_firmware() {
        assert_eq!(Group::PROGRAM & Group::Live.bit(), 0);
        assert_eq!(Group::PROGRAM & Group::Firmware.bit(), 0);
        assert_ne!(Group::PROGRAM & Group::Organ.bit(), 0);
        assert_ne!(Group::PROGRAM & Group::LayerFx.bit(), 0);
    }

    #[test]
    fn group_bit_positions_are_a_persisted_format() {
        // Saved projects store `1 << position`; these must never move.
        let pinned = [
            (Group::Layers, 0),
            (Group::Levels, 1),
            (Group::Organ, 2),
            (Group::Piano, 3),
            (Group::Synth, 4),
            (Group::Morph, 5),
            (Group::LayerFx, 6),
            (Group::Live, 29),
            (Group::SynthModeB, 30),
            (Group::SynthModeC, 31),
        ];
        for (g, bit) in pinned {
            assert_eq!(g as u32, bit, "{g:?}");
        }
        assert_eq!(Group::SynthModeC as u32 + 1, ALL.count_ones());
    }
}
