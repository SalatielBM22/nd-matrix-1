//! Program-area edits with a host parameter: TRANSP, LAYER SCENE II and the keyboard split.
//!
//! Other `ProgramEdit`s (undo, morph clear, pedal tap, master tempo, snapshots, copy / paste)
//! act on engine state and have no host parameter; `map_command` reports them as unmapped.

use super::map::flag;
use super::write::ParamWrite as W;
use nord_core::morph::CrossfadeWidth;
use nord_gui::audio::{ProgramEdit, SplitCfg};

/// Host split crossfade index (`core_sync`: 1 small, 2 large, otherwise off).
fn crossfade_index(w: CrossfadeWidth) -> f32 {
    match w {
        CrossfadeWidth::Off => 0.0,
        CrossfadeWidth::Small => 1.0,
        CrossfadeWidth::Large => 2.0,
    }
}

const SPLIT_NOTES: [&str; 3] = ["split_1_note", "split_2_note", "split_3_note"];
const SPLIT_FADES: [&str; 3] = [
    "split_1_crossfade",
    "split_2_crossfade",
    "split_3_crossfade",
];

/// The host has one `split_enabled` switch for all three points (`sync_to_engine` applies it to
/// each), so the per-point `enabled` flags of `SplitCfg` collapse into `on`.
fn map_split(cfg: &SplitCfg, out: &mut Vec<W>) {
    out.push(W::global("split_enabled", flag(cfg.on)));
    // Switching the split off keeps the notes and crossfades the host has; only enabling applies
    // the chip's fixed points.
    if !cfg.on {
        return;
    }
    for i in 0..3 {
        out.push(W::global(SPLIT_NOTES[i], f32::from(cfg.notes[i])));
        out.push(W::global(SPLIT_FADES[i], crossfade_index(cfg.xfade[i])));
    }
}

/// Writes of `e`; `false` when the edit has no host parameter.
pub(super) fn map_program(e: &ProgramEdit, out: &mut Vec<W>) -> bool {
    match e {
        // `prog_transpose` is -6..=6 semitones, like the engine clamp.
        ProgramEdit::Transpose(s) => {
            out.push(W::global("prog_transpose", f32::from((*s).clamp(-6, 6))))
        }
        ProgramEdit::LayerScene2(on) => out.push(W::global("layer_scene_ii", flag(*on))),
        ProgramEdit::Split(cfg) => map_split(cfg, out),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(e: ProgramEdit) -> (bool, Vec<W>) {
        let mut out = Vec::new();
        let known = map_program(&e, &mut out);
        (known, out)
    }

    #[test]
    fn transpose_and_scene_ii_are_global_parameters() {
        assert_eq!(
            run(ProgramEdit::Transpose(-9)).1,
            vec![W::global("prog_transpose", -6.0)]
        );
        assert_eq!(
            run(ProgramEdit::LayerScene2(true)).1,
            vec![W::global("layer_scene_ii", 1.0)]
        );
    }

    #[test]
    fn split_writes_switch_notes_and_crossfades() {
        let (known, w) = run(ProgramEdit::Split(SplitCfg {
            on: true,
            enabled: [true; 3],
            notes: [48, 60, 72],
            xfade: [
                CrossfadeWidth::Off,
                CrossfadeWidth::Small,
                CrossfadeWidth::Large,
            ],
        }));
        assert!(known);
        assert_eq!(w.len(), 7);
        assert_eq!(w[0], W::global("split_enabled", 1.0));
        assert!(w.contains(&W::global("split_3_note", 72.0)));
        assert!(w.contains(&W::global("split_2_crossfade", 1.0)));
        assert!(w.contains(&W::global("split_3_crossfade", 2.0)));
    }

    #[test]
    fn engine_only_program_edits_are_unmapped() {
        assert_eq!(run(ProgramEdit::Undo), (false, vec![]));
    }
}

#[cfg(test)]
mod split_off_tests {
    use super::*;

    #[test]
    fn switching_the_split_off_writes_only_the_switch() {
        let mut out = Vec::new();
        map_program(
            &ProgramEdit::Split(SplitCfg {
                on: false,
                enabled: [true; 3],
                notes: [48, 60, 72],
                xfade: [CrossfadeWidth::Off; 3],
            }),
            &mut out,
        );
        assert_eq!(out, vec![W::global("split_enabled", 0.0)]);
    }
}
