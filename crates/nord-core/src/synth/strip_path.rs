//! Firmware strip chain of a synth voice (opt-in `SynthLayer::chain = FirmwareStrip`).
//!
//! Per voice, the order of the Core2 strip: firmware saw (`SawModel::FirmwareSy`) -> ADR record
//! chain (`fw_adr_chain.rs`, coefficients from `fw_env_rates.rs`) -> four-pole filter stage
//! (`fw_filter.rs`, cutoff through the strip word 3 law of `fw_strip_cutoff.rs`) -> gain
//! de-zipper (`gain_dezip.rs`). Panel values reach the stages through `strip_map.rs` (ASSUMED
//! mappings); the stages themselves are VERIFIED against the SHARC oracle in their own modules.
//!
//! Spec: `docs/specs/synth-engine.md` section 4.2. No heap use: the records are plain values and
//! the parameter cache is recomputed only when a panel value changes.

use super::strip_map::{
    attack_index_with, decay_index_with, strip_word_for_cutoff, DECAY_TAU_FRACTION,
    STRIP_PASS_FRAMES,
};
use super::*;

/// Which per-voice signal chain a synth layer runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SynthChain {
    /// Classic engine (default): analytic envelopes, `filter_engine` filter, saw per `saw_model`.
    #[default]
    Legacy,
    /// Firmware strip: firmware saw, ADR record chain, strip-law cutoff, firmware filter, gain
    /// de-zipper. Forces `SawModel::FirmwareSy` and `FilterEngine::Firmware` while selected.
    FirmwareStrip,
}

/// Records of one ADR envelope (`[a, b, thr]` of the three phases).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripEnvRecords {
    pub attack: FwAdrRecord,
    pub decay: FwAdrRecord,
    pub release: FwAdrRecord,
}

impl StripEnvRecords {
    /// Records for panel times (seconds); `sustain` is the decay record threshold (`0` falls to
    /// silence, `1` is Hold).
    ///
    /// ASSUMED: attack time = time to full scale of the linear ramp; decay and release time
    /// constants = [`DECAY_TAU_FRACTION`] x the displayed time; the 3 ms floor of decay and
    /// release is the classic OS v1.66 floor.
    pub fn from_panel(attack_sec: f32, decay_sec: f32, release_sec: f32, sustain: f32) -> Self {
        Self::from_panel_with(attack_sec, decay_sec, release_sec, sustain, DEFAULT_TABLES)
    }

    /// [`Self::from_panel`] with explicit rate tables (D212: legacy or settled).
    pub fn from_panel_with(
        attack_sec: f32,
        decay_sec: f32,
        release_sec: f32,
        sustain: f32,
        tables: RateTables,
    ) -> Self {
        let hold = decay_sec >= 44.0;
        let atk = (tables.attack)(attack_index_with(attack_sec, tables) as f32);
        let dec_idx = if hold {
            RATE_INDEX_MAX
        } else {
            decay_index_with(decay_sec.max(0.003) * DECAY_TAU_FRACTION, tables)
        };
        let rel_idx = decay_index_with(release_sec.max(0.003) * DECAY_TAU_FRACTION, tables);
        Self {
            attack: FwAdrRecord {
                a: 1.0,
                b: atk,
                thr: 0.0,
            },
            decay: FwAdrRecord {
                a: (tables.decay_release)(dec_idx as f32),
                b: 0.0,
                thr: if hold { 1.0 } else { sustain.clamp(0.0, 1.0) },
            },
            release: FwAdrRecord {
                a: (tables.decay_release)(rel_idx as f32),
                b: 0.0,
                thr: 0.0,
            },
        }
    }
}

impl StripEnvRecords {
    /// The settled attack coefficient of the stored attack index `word` (`fw_adr_law.rs`). The
    /// engine's amp envelope takes only this part of the oracle law (D1153).
    pub fn with_oracle_attack(mut self, attack_word: i32) -> Self {
        self.attack.b = super::fw_adr_law::attack_b(attack_word);
        self
    }

    /// The oracle chain law: [`Self::with_oracle_attack`] and the decay record stopping at 0.5
    /// (also in Hold).
    pub fn with_oracle_law(mut self, attack_word: i32) -> Self {
        self.decay.thr = super::fw_adr_law::FW_DECAY_SUSTAIN;
        self.with_oracle_attack(attack_word)
    }

    /// Records straight from the stored rate knobs (`fw_knob_laws.rs`: rate index = knob - 64,
    /// VERIFIED run); decay knob 127 is Hold. No time search, no displayed-time assumption.
    pub fn from_knobs(k: EnvKnobs, sustain: f32) -> Self {
        Self::from_knobs_with(k, sustain, DEFAULT_TABLES)
    }

    /// [`Self::from_knobs`] with explicit rate tables (D212: legacy or settled).
    pub fn from_knobs_with(k: EnvKnobs, sustain: f32, tables: RateTables) -> Self {
        let hold = k.decay >= 127;
        let dec = if hold {
            RATE_INDEX_MAX
        } else {
            rate_index_for_knob(k.decay)
        };
        Self {
            attack: FwAdrRecord {
                a: 1.0,
                b: (tables.attack)(rate_index_for_knob(k.attack) as f32),
                thr: 0.0,
            },
            decay: FwAdrRecord {
                a: (tables.decay_release)(dec as f32),
                b: 0.0,
                thr: if hold { 1.0 } else { sustain.clamp(0.0, 1.0) },
            },
            release: FwAdrRecord {
                a: (tables.decay_release)(rate_index_for_knob(k.release) as f32),
                b: 0.0,
                thr: 0.0,
            },
        }
    }
}

/// Everything the render loop reads for the strip chain; rebuilt when a panel value changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripParams {
    pub amp: StripEnvRecords,
    pub filter: StripEnvRecords,
    /// Engine frames per envelope pass (`STRIP_PASS_FRAMES * fs / F`).
    pub period_frames: f32,
}

/// Cache key: the panel values `StripParams` is a function of.
pub(super) type StripKey = [f32; 17];

impl SynthLayer {
    fn strip_key(&self) -> StripKey {
        let k = self.active_knobs().map_or([-1.0; 7], |k| {
            let e = |v: EnvKnobs| {
                [
                    f32::from(v.attack),
                    f32::from(v.decay),
                    f32::from(v.release),
                ]
            };
            let (a, f) = (e(k.amp), e(k.filter));
            [1.0, a[0], a[1], a[2], f[0], f[1], f[2]]
        });
        [
            self.attack_sec,
            self.decay_sec,
            self.release_sec,
            self.sustain_level,
            self.filter_env_attack_sec,
            self.filter_env_decay_sec,
            self.filter_env_release_sec,
            self.sample_rate,
            k[0],
            k[1],
            k[2],
            k[3],
            k[4],
            k[5],
            k[6],
            if self.fw_adr_law { 1.0 } else { 0.0 },
            if self.settled_rates { 1.0 } else { 0.0 },
        ]
    }

    /// The envelope knobs the chain uses: only with `knob_laws` on and a program that carries them.
    pub(super) fn active_knobs(&self) -> Option<StripKnobs> {
        self.strip_knobs.filter(|_| self.knob_laws)
    }

    /// Strip parameters of the current panel values (recomputed only when they changed).
    pub(super) fn strip_params(&mut self) -> StripParams {
        let key = self.strip_key();
        if let Some((k, p)) = self.strip_cache {
            if k == key {
                return p;
            }
        }
        // The oracle law reads the settled rate tables (D212); the default the stale sweep.
        let tables = if self.fw_adr_law || self.settled_rates {
            SETTLED_TABLES
        } else {
            DEFAULT_TABLES
        };
        let (amp, filter) = match self.active_knobs() {
            Some(k) => (
                StripEnvRecords::from_knobs_with(k.amp, self.sustain_level, tables),
                StripEnvRecords::from_knobs_with(k.filter, 0.0, tables),
            ),
            None => (
                StripEnvRecords::from_panel_with(
                    self.attack_sec,
                    self.decay_sec,
                    self.release_sec,
                    self.sustain_level,
                    tables,
                ),
                StripEnvRecords::from_panel_with(
                    self.filter_env_attack_sec,
                    self.filter_env_decay_sec,
                    self.filter_env_release_sec,
                    0.0,
                    tables,
                ),
            ),
        };
        let (amp, filter) = if self.fw_adr_law {
            (
                // The amp chain level is used as the audible gain: no 0.5 floor there.
                amp.with_oracle_attack(self.amp_attack_word()),
                filter.with_oracle_law(self.filter_attack_word()),
            )
        } else {
            (amp, filter)
        };
        let p = StripParams {
            amp,
            filter,
            period_frames: STRIP_PASS_FRAMES * self.sample_rate / SY_FRAME_RATE_HZ,
        };
        self.strip_cache = Some((key, p));
        p
    }

    /// True when the layer runs the firmware strip chain.
    #[inline]
    pub fn strip_chain(&self) -> bool {
        self.chain == SynthChain::FirmwareStrip
    }

    /// Strip word 3 the ARM would write for the layer's cutoff (diagnostics and tests).
    pub fn cutoff_strip_word(&self) -> i32 {
        strip_word_for_cutoff(self.cutoff_hz)
    }
}

/// Phase of one ADR chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum EnvPhase {
    #[default]
    Attack,
    Decay,
    Release,
}

/// State of one envelope chain: the level and the active record.
#[derive(Debug, Clone, Copy, Default)]
struct EnvChain {
    y: f32,
    phase: EnvPhase,
}

impl EnvChain {
    #[inline]
    fn step(&mut self, recs: &StripEnvRecords) {
        let rec = match self.phase {
            EnvPhase::Attack => &recs.attack,
            EnvPhase::Decay => &recs.decay,
            EnvPhase::Release => &recs.release,
        };
        let (y, action) = fw_adr_step(self.y, rec);
        self.y = y;
        if action == FwAdrAction::Link && self.phase == EnvPhase::Attack {
            self.phase = EnvPhase::Decay;
        }
    }
}

/// Per-voice strip state (`Copy`, no heap): amp and filter chains plus the pass clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct StripVoice {
    amp: EnvChain,
    filter: EnvChain,
    clock: f32,
    released: bool,
    /// Attack coefficient of this voice's amp chain (`fw_adr_law`); `None` uses the shared record.
    pub amp_attack_b: Option<f32>,
}

impl StripVoice {
    /// A voice whose amp attack record is the table entry of `amp_attack_index(word, key_byte)`
    /// (`fw_adr_law.rs`).
    pub fn with_scaled_amp_attack(word: i32, key_byte: u8) -> Self {
        let idx = super::fw_adr_law::amp_attack_index(word, key_byte);
        Self {
            amp_attack_b: Some(super::fw_adr_law::attack_b(idx)),
            ..Self::default()
        }
    }

    /// Advances one engine frame; steps both chains once per pass. Returns `(amp, filter)` levels.
    ///
    /// Gate off moves both chains to their release record once (the controller `T` change of the
    /// firmware loop, `synth-adr-and-strip-law.md` section 2).
    #[inline]
    pub fn advance(&mut self, p: &StripParams, gate: bool) -> (f32, f32) {
        if !gate && !self.released {
            self.released = true;
            self.amp.phase = EnvPhase::Release;
            self.filter.phase = EnvPhase::Release;
        }
        self.clock += 1.0;
        while self.clock >= p.period_frames {
            self.clock -= p.period_frames;
            match self.amp_attack_b {
                Some(b) => {
                    let mut recs = p.amp;
                    recs.attack.b = b;
                    self.amp.step(&recs);
                }
                None => self.amp.step(&p.amp),
            }
            self.filter.step(&p.filter);
        }
        (self.amp.y, self.filter.y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_layer() -> SynthLayer {
        let mut s = SynthLayer::new(48_000.0);
        s.chain = SynthChain::FirmwareStrip;
        s.attack_sec = 0.005;
        s.decay_sec = 0.3;
        s.sustain_level = 0.0;
        s.release_sec = 0.2;
        s.filter_env_dedicated = false;
        s
    }

    #[test]
    fn default_chain_is_the_firmware_strip_and_legacy_is_one_call_away() {
        assert_eq!(SynthLayer::new(48_000.0).chain, SynthChain::FirmwareStrip);
        assert!(SynthLayer::new(48_000.0).strip_chain());
        let l = SynthLayer::legacy(48_000.0);
        assert_eq!(l.chain, SynthChain::Legacy);
        assert!(!l.strip_chain() && l.p_table.is_none() && !l.strip_stages);
    }

    #[test]
    fn records_use_the_table_coefficients() {
        let r = StripEnvRecords::from_panel(0.01, 1.0, 0.5, 0.0);
        assert_eq!(r.attack.a, 1.0);
        assert!(r.attack.b > 1e-5 && r.attack.b < 0.1);
        assert!(r.decay.a < 1.0 && r.decay.a > 0.99);
        assert!(r.release.a > r.decay.a - 0.1 && r.release.thr == 0.0);
        let hold = StripEnvRecords::from_panel(0.01, 45.0, 0.5, 0.0);
        assert_eq!(hold.decay.thr, 1.0);
        assert_eq!(hold.decay.a, decay_release_coeff(64.0));
    }

    #[test]
    fn params_are_cached_until_a_value_changes() {
        let mut s = strip_layer();
        let a = s.strip_params();
        assert_eq!(a, s.strip_params());
        assert!((a.period_frames - 2.0 * 48_000.0 / SY_FRAME_RATE_HZ).abs() < 1e-6);
        s.attack_sec = 1.0;
        assert_ne!(a.amp.attack, s.strip_params().amp.attack);
    }

    #[test]
    fn envelope_equals_the_record_step_iteration() {
        let mut s = strip_layer();
        let p = s.strip_params();
        let mut v = StripVoice::default();
        let (mut y, mut phase_decay) = (0.0f32, false);
        let mut clock = 0.0f32;
        for n in 0..4_000 {
            let (amp, _) = v.advance(&p, true);
            clock += 1.0;
            while clock >= p.period_frames {
                clock -= p.period_frames;
                let rec = if phase_decay {
                    &p.amp.decay
                } else {
                    &p.amp.attack
                };
                let (ny, act) = fw_adr_step(y, rec);
                y = ny;
                if act == FwAdrAction::Link {
                    phase_decay = true;
                }
            }
            assert_eq!(amp, y, "frame {n}");
        }
        assert!(phase_decay, "attack finished");
    }

    #[test]
    fn gate_off_releases_to_silence() {
        let mut s = strip_layer();
        let p = s.strip_params();
        let mut v = StripVoice::default();
        for _ in 0..2_000 {
            v.advance(&p, true);
        }
        let held = v.advance(&p, true).0;
        let mut last = held;
        for _ in 0..48_000 {
            last = v.advance(&p, false).0;
        }
        assert!(last < held * 0.05, "released from {held} to {last}");
    }

    #[test]
    fn hold_keeps_full_level() {
        let mut s = strip_layer();
        s.decay_sec = 45.0;
        s.sustain_level = 1.0;
        let p = s.strip_params();
        let mut v = StripVoice::default();
        let mut y = 0.0;
        for _ in 0..96_000 {
            y = v.advance(&p, true).0;
        }
        assert!(y > 0.999, "hold level {y}");
    }
}
