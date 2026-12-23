//! The firmware-parity audit's variant table (`docs/research/firmware-parity-audit.md`): every
//! `render-patch` flag that switches ONE firmware law or flag on while the engine default keeps it
//! off, written as the CLI argument list so `FirmwareOptions::from_args` is the only parser (a
//! variant means exactly what the same flags mean in `ns4 render-patch`). Offline tooling.
//!
//! The `evidence` column copies the status the repo docs give the underlying law
//! (`docs/research/firmware-flag-audit.md`, `assumed-constants-audit.md`); it is not measured here.

use nord_core::render_opts::FirmwareOptions;

/// One audited variant: the default render against the default plus these flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    /// Stable id used in the JSON and the note.
    pub id: &'static str,
    /// Engine family the flag acts on: `organ`, `piano`, `synth`, `fx`, `sample` or `global`.
    pub scope: &'static str,
    /// CLI arguments passed to `FirmwareOptions::from_args` on top of the engine default.
    pub args: &'static [&'static str],
    /// What the repo docs say about the law behind the flag: `VERIFIED`, `EMPIRICAL`,
    /// `ASSUMED` or `MIXED` (`MIXED`: some words verified, some roles assumed).
    pub evidence: &'static str,
}

/// Flags that exist and are off by default. Aggregates (`firmware_all`) come last.
pub const VARIANTS: &[Variant] = &[
    v(
        "tone_firmware",
        "organ",
        &["--tone-source", "firmware"],
        "MIXED",
    ),
    v(
        "tone_b3wheels",
        "organ",
        &["--tone-source", "b3wheels"],
        "MIXED",
    ),
    v("tone_vox", "organ", &["--tone-source", "vox"], "MIXED"),
    // The organ constructor starts with the tail on (`organ/mod.rs`), so `--b3-tail on` is the default
    // itself; the audited ablation is `off`.
    v("b3_tail_off", "organ", &["--b3-tail", "off"], "MIXED"),
    v(
        "b3_percussion_gain",
        "organ",
        &["--b3-percussion-gain", "on"],
        "MIXED",
    ),
    v(
        "b3_percussion_envelope",
        "organ",
        &["--b3-percussion-envelope", "on"],
        "MIXED",
    ),
    v(
        "farfisa_processor",
        "organ",
        &["--farfisa-processor", "on"],
        "MIXED",
    ),
    v(
        "organ_level_firmware",
        "organ",
        &["--organ-level", "firmware"],
        "EMPIRICAL",
    ),
    v(
        "organ_level_chain",
        "organ",
        &["--organ-level", "chain"],
        "MIXED",
    ),
    v(
        "rotary_scaled",
        "organ",
        &["--rotary-drive", "scaled"],
        "EMPIRICAL",
    ),
    v(
        "rotary_unity",
        "organ",
        &["--rotary-drive", "unity"],
        "EMPIRICAL",
    ),
    v(
        "leslie_firmware",
        "organ",
        &["--leslie", "firmware"],
        "MIXED",
    ),
    v(
        "piano_bus_scale",
        "piano",
        &["--firmware-piano-bus"],
        "ASSUMED",
    ),
    v("piano_slew", "piano", &["--piano-slew-fw"], "MIXED"),
    v("piano_key_up", "piano", &["--piano-keyup-fw"], "MIXED"),
    v("piano_unison", "piano", &["--piano-unison-fw"], "MIXED"),
    v(
        "piano_stream_edges",
        "piano",
        &["--piano-stream-edges"],
        "MIXED",
    ),
    v(
        "piano_type_gating",
        "piano",
        &["--piano-type-gating"],
        "EMPIRICAL",
    ),
    v(
        "piano_timbre_gain",
        "piano",
        &["--firmware-piano-timbre"],
        "MIXED",
    ),
    v(
        "piano_chain_scale",
        "piano",
        &["--firmware-piano-chain"],
        "ASSUMED",
    ),
    v(
        "piano_chain_slew",
        "piano",
        &["--firmware-piano-chain", "--piano-slew-fw"],
        "ASSUMED",
    ),
    v(
        "filter_firmware",
        "synth",
        &["--filter-engine", "firmware"],
        "VERIFIED",
    ),
    v(
        "synth_res_smooth",
        "synth",
        // Main made `--synth-res-smooth` a default after the sweep, so the variant is the
        // ablation now; the recorded 0-moved result is for the opt-in on the old default.
        &["--legacy-synth-res-smooth"],
        "MIXED",
    ),
    v("synth_oracle", "synth", &["--synth-oracle"], "MIXED"),
    v(
        "synth_filter_gain",
        "synth",
        &["--synth-filter-gain"],
        "MIXED",
    ),
    v("synth_stage3", "synth", &["--synth-stage3"], "VERIFIED"),
    v(
        "synth_unison_weights",
        "synth",
        &["--synth-unison-weights"],
        "MIXED",
    ),
    v(
        "synth_fw_env_law",
        "synth",
        &["--synth-fw-env-law"],
        "MIXED",
    ),
    v(
        "synth_fw_adr_law",
        "synth",
        &["--synth-fw-adr-law"],
        "MIXED",
    ),
    v(
        "synth_settled_rates",
        "synth",
        &["--synth-settled-rates"],
        "MIXED",
    ),
    v("synth_fw_fm", "synth", &["--synth-fw-fm"], "ASSUMED"),
    v(
        "synth_sustain_pedal",
        "synth",
        &["--synth-sustain-pedal"],
        "ASSUMED",
    ),
    v("measured_laws", "synth", &["--measured-laws"], "EMPIRICAL"),
    v(
        "sample_pitch_fw",
        "sample",
        &["--sample-pitch", "fw"],
        "ASSUMED",
    ),
    v(
        "fx_reverb_mix",
        "fx",
        &["--firmware-fx-ports", "reverb-mix"],
        "MIXED",
    ),
    v("fx_reverb", "fx", &["--firmware-reverb"], "VERIFIED"),
    v("fx_mod1_unit_calls", "fx", &["--mod1-unit-calls"], "MIXED"),
    v(
        "fx_compressor_first",
        "fx",
        &["--fx-compressor-first"],
        "ASSUMED",
    ),
    v("fx_pump_clock_law", "fx", &["--pump-clock-law"], "VERIFIED"),
    v("fx_defaults", "fx", &["--fx-defaults-firmware"], "VERIFIED"),
    v(
        "fx_defaults_reset",
        "fx",
        &["--fx-defaults-reset-firmware"],
        "ASSUMED", // ablation: reproduces the old overwrite of loaded programs (D347)
    ),
    v(
        "fx_defaults_reset7",
        "fx",
        &["--fx-defaults-reset7-firmware"],
        "ASSUMED", // ablation: as above without reverb_mix (D347)
    ),
    v("fx_idle_skip", "fx", &["--fx-idle-skip"], "ASSUMED"),
    v("firmware_all", "global", &["--firmware-all"], "MIXED"),
];

const fn v(
    id: &'static str,
    scope: &'static str,
    args: &'static [&'static str],
    evidence: &'static str,
) -> Variant {
    Variant {
        id,
        scope,
        args,
        evidence,
    }
}

impl Variant {
    /// The engine options of this variant: the default plus its flags.
    pub fn options(&self) -> Result<FirmwareOptions, String> {
        self.options_on(&[])
    }

    /// The options of this variant on top of the base flags `base` (the variant's flags come
    /// last, so they win), so a delta against that base differs by this flag only.
    pub fn options_on(&self, base: &[String]) -> Result<FirmwareOptions, String> {
        let args: Vec<String> = base
            .iter()
            .cloned()
            .chain(self.args.iter().map(|s| (*s).to_string()))
            .collect();
        FirmwareOptions::from_args(&args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = VARIANTS.iter().map(|v| v.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), VARIANTS.len());
    }

    #[test]
    fn every_variant_parses_and_differs_from_the_default() {
        // `options()` parses through `from_args`, which resolves the file backed defaults (D1152)
        let base = format!("{:?}", FirmwareOptions::from_args(&[]).unwrap());
        for var in VARIANTS {
            // `--b3-bass-processor` style flags need the user's OS image and are not in the table.
            let o = var.options().unwrap_or_else(|e| panic!("{}: {e}", var.id));
            // D410: the firmware reverb is the default, so these two switch nothing on any more
            if matches!(var.id, "fx_reverb" | "fx_reverb_mix") {
                assert_eq!(
                    format!("{o:?}"),
                    base,
                    "{} is the default since D410",
                    var.id
                );
                continue;
            }
            assert_ne!(
                format!("{o:?}"),
                base,
                "{} must change at least one option",
                var.id
            );
        }
    }

    #[test]
    fn options_on_keeps_the_base_flags_and_adds_only_the_variant() {
        let base = vec!["--legacy-fx-rate".to_string()];
        let var = VARIANTS.iter().find(|v| v.id == "piano_slew").unwrap();
        let o = var.options_on(&base).unwrap();
        assert!(!o.fx_rate_match, "the base's legacy FX rate must survive");
        assert!(o.piano_slew);
        assert!(var.options().unwrap().fx_rate_match);
    }

    #[test]
    fn evidence_tags_are_the_provenance_vocabulary() {
        for var in VARIANTS {
            assert!(
                ["VERIFIED", "EMPIRICAL", "ASSUMED", "MIXED"].contains(&var.evidence),
                "{}",
                var.id
            );
        }
    }
}
