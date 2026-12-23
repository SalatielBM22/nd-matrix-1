//! B3 Bass stage: the firmware generator `0x121BBE` and processor `0x122296` at the DSP rate (opt-in).
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.9. Research: `docs/research/organ-farfisa-bass.md`
//! s15. Opt-in (`OrganLayer::set_b3_bass_processor`, `--b3-bass-processor on`), only on the `B3`
//! model in Bass mode and without a processor tail (the stage is the tail of this model).
//!
//! The stage runs the decoded firmware routines (`b3_bass_fw`: scanner, lattice sections, delay
//! taps, biquads, DC blocker, 40 bit float) on a DM image of the installed model 5, both built at
//! setup time from the user's own OS update file (D128, no file: no stage), and feeds them
//! the key-down state the ARM would write: the weight windows and `G`
//! ([`super::b3_fw_keys`]), the generator weights ([`super::b3_bass_gen`]) and the voice records
//! ([`super::b3_bass_voice`]). Two output samples per call at the DSP frame rate
//! ([`super::farfisa_wheels::DSP_FRAME_RATE`]) are resampled to the host rate (cubic Hermite).
//!
//! Tags: routines and window / weight / `G` state VERIFIED (bit exact against `sharc-chain` for the
//! recorded states), drawbar and percussion harmonic tables VERIFIED (ARM runs, D466); voice record
//! jitter, the slot reuse, `DM 0xB44CB`, the voice records of other drawbar groups, a registration
//! change under held keys and the `G` resync after a key-up ASSUMED.

use super::b3_bass_fw::{from_env, BassImage, Machine, B3_INSTALL_DELTA};
use super::b3_bass_gen::GenWeights;
use super::b3_bass_voice::{word_addr, VoiceTable, SLOTS};
use super::b3_fw_keys::B3Keys;
use super::b3_perc_fw::for_each_perc_word;
use super::farfisa_wheels::DSP_FRAME_RATE;
use super::{OrganLayer, OrganModel, ToneWheelSource};

/// Keys `24..=108` carry key-down tables.
const MIN_KEY: i32 = 24;
const MAX_KEY: i32 = 108;
/// Window 1 / window 2 / generator weight / `G` words (VERIFIED, research s11 / s12).
const W1_ADDR: u32 = 0x9_51F1;
const W2_ADDR: u32 = 0x9_5241;
const GEN_ADDR: u32 = 0x9_5122;
const G_ADDR: u32 = 0xB_44C9;
/// Generator weight wheels `36..=114`.
const GEN_NOTES: std::ops::RangeInclusive<usize> = 36..=114;
/// Percussion gate `DM 0xB44C2` of the B3 processor: the envelope recharges while it is positive.
/// VERIFIED: the ARM writes 0 while keys are held and this word after the last key-up (D465).
const GATE_ADDR: u32 = 0xB_44C2;
const GATE_RELEASED: u32 = 0x3400_0000;
/// Percussion envelope `DM 0xB44B4`; its charge law has a fixed point above 1 and clamps there
/// (VERIFIED, `b3_bass_fw::perc_env_oracle`).
const ENV_ADDR: u32 = 0xB_44B4;
/// ASSUMED: calls to keep running after the last key-up (about 0.46 s) before the stage idles.
const RING_DOWN_CALLS: u32 = 10_000;

/// Catmull-Rom interpolation between `h[1]` and `h[2]` at `mu` in `[0, 1)`.
pub(super) fn cubic(h: &[f32; 4], mu: f32) -> f32 {
    let (a, b, c, d) = (h[0], h[1], h[2], h[3]);
    let m1 = 0.5 * (c - a);
    let m2 = 0.5 * (d - b);
    let (mu2, mu3) = (mu * mu, mu * mu * mu);
    (2.0 * mu3 - 3.0 * mu2 + 1.0) * b
        + (mu3 - 2.0 * mu2 + mu) * m1
        + (-2.0 * mu3 + 3.0 * mu2) * c
        + (mu3 - mu2) * m2
}

/// State of the stage: the firmware machine, the key tables and the resampler.
#[derive(Debug, Clone)]
pub(super) struct B3BassStage {
    machine: Machine,
    gen: GenWeights,
    voices: VoiceTable,
    /// Key-down tables of the model: window words and `G` per drawbar footage.
    pub(super) tables: B3Keys,
    /// The stage runs the B3 processor `0x121E2B`, not the Bass.
    pub(super) is_b3: bool,
    /// Percussion on the 3rd harmonic.
    third: bool,
    /// B3 percussion `(enabled, fast, soft)` written into the coefficient block.
    percussion: (bool, bool, bool),
    /// Transposed key registered by `note_on` of each note (`-1` = none).
    keys: [i16; 128],
    /// Key-downs since the last idle period (selects the voice slot).
    presses: usize,
    /// Calls left to run after the last key-up.
    cooldown: u32,
    /// Output samples of the last call not yet consumed (`pending` of them, oldest first).
    queue: [f32; 2],
    pending: usize,
    hist: [f32; 4],
    /// Position of the next host sample between `hist[1]` and `hist[2]`.
    pos: f64,
}

impl B3BassStage {
    /// Builds the machine from the image of the user's OS update file (setup time only:
    /// allocates and compiles the rows).
    pub(super) fn new(image: &BassImage) -> Self {
        let mut machine = Machine::new();
        machine.load_image(&image.csv);
        machine.set_programs(Some(&image.gen), &image.proc);
        machine.enable_native();
        Self {
            machine,
            gen: GenWeights::new(),
            voices: VoiceTable::new(),
            tables: B3Keys::new_bass(),
            is_b3: false,
            third: false,
            percussion: (false, false, false),
            keys: [-1; 128],
            presses: 0,
            cooldown: 0,
            queue: [0.0; 2],
            pending: 0,
            hist: [0.0; 4],
            pos: 0.0,
        }
    }

    /// Switches the fast (f64) mode of the native Bass routines on or off (D299).
    pub(super) fn set_fast(&mut self, fast: bool) {
        self.machine.set_native_fast(fast);
    }

    /// The B3 stage: generator `0x121BBE` and processor `0x121E2B` on the Bass image plus the
    /// model 0 install delta (research `b3-stage-fw.md`).
    pub(super) fn new_b3(image: &BassImage) -> Self {
        let mut s = Self::new(image);
        s.machine.load_image(B3_INSTALL_DELTA);
        s.machine.set_programs(Some(&image.gen), &image.b3);
        // the generator is the Bass one: native; the B3 processor stays interpreted
        s.machine.enable_native();
        s.voices = VoiceTable::new_b3();
        s.tables = B3Keys::new();
        s.is_b3 = true;
        s
    }

    /// Writes the held-key state words into the machine DM.
    fn push_state(&mut self) {
        let m = &mut self.machine;
        let (w1, w2) = self.tables.windows();
        for (k, &v) in w1.iter().enumerate() {
            m.wr_f(W1_ADDR + k as u32, v);
        }
        for (k, &v) in w2.iter().enumerate() {
            m.wr_f(W2_ADDR + k as u32, v);
        }
        for note in GEN_NOTES {
            m.wr_f(GEN_ADDR + (note - 36) as u32, self.gen.weight(note));
        }
        m.wr_f(G_ADDR, self.tables.g());
    }

    /// Percussion settings of the B3 processor: the coefficient block the ARM sends for them
    /// ([`for_each_perc_word`]). Off is level 0 and dry gain 1.0, which the installed image holds.
    pub(super) fn set_percussion(&mut self, enabled: bool, fast: bool, soft: bool) {
        let next = (enabled, enabled && fast, enabled && soft);
        if !self.is_b3 || next == self.percussion {
            return;
        }
        self.percussion = next;
        if enabled {
            let machine = &mut self.machine;
            for_each_perc_word(true, fast, soft, |word, value| machine.wr(word, value));
        } else {
            for (word, value) in [(0xB_44BE, 0), (0xB_44C0, 1.0f32.to_bits()), (0xB_44EB, 0)] {
                self.machine.wr(word, value);
            }
        }
    }

    /// Drawbar levels and percussion harmonic of the key tables; held keys are replayed into the
    /// machine at once (a move or the first render after a key-down must reach the DM words).
    pub(super) fn set_registration(&mut self, d: &[u8; 9], third: bool) {
        self.third = third;
        if self.tables.set_registration(d, self.third) {
            self.push_state();
        }
    }

    /// The firmware machine (tests).
    #[cfg(test)]
    pub(super) fn machine(&self) -> &Machine {
        &self.machine
    }

    /// The firmware machine, writable (oracle tests).
    #[cfg(test)]
    pub(super) fn machine_mut(&mut self) -> &mut Machine {
        &mut self.machine
    }

    /// Key-down of `note` at the transposed `key`.
    pub(super) fn note_on(&mut self, note: usize, key: i32) {
        if !(MIN_KEY..=MAX_KEY).contains(&key) || self.keys[note] >= 0 {
            return;
        }
        // The instrument's processor runs all the time, so between keys the envelope is charged.
        // An idle stage does not run: start such a key-down from the full envelope.
        if self.is_b3 && self.cooldown == 0 {
            self.machine.wr_f(ENV_ADDR, 1.0);
        }
        if !self.keys.iter().any(|&k| k >= 0) {
            self.presses = 0;
        }
        self.keys[note] = key as i16;
        self.tables.key_down(key as u8);
        self.gen.key_down(key as usize);
        if let Some(words) = self.voices.words(key as usize, self.third) {
            let slot = self.presses % SLOTS;
            for (i, &w) in words.iter().enumerate() {
                self.machine.wr(word_addr(slot, i), w);
            }
        }
        self.presses += 1;
        self.push_state();
        if self.is_b3 {
            self.machine.wr(GATE_ADDR, 0);
        }
        self.cooldown = u32::MAX;
    }

    /// Key-up of `note` (the key registered at its key-down).
    pub(super) fn note_off(&mut self, note: usize) {
        let key = self.keys[note];
        if key < 0 {
            return;
        }
        self.keys[note] = -1;
        self.tables.key_up(key as u8);
        self.gen.key_up(key as usize);
        self.push_state();
        if !self.keys.iter().any(|&k| k >= 0) {
            if self.is_b3 {
                self.machine.wr(GATE_ADDR, GATE_RELEASED);
            }
            self.cooldown = RING_DOWN_CALLS;
        }
    }

    /// Releases every key and drops the pending output (a stage handed to another layer). The
    /// filter memory of the machine stays, as it does when the option is switched off and on.
    pub(super) fn release_all(&mut self) {
        for note in 0..self.keys.len() {
            self.note_off(note);
        }
        self.cooldown = 0;
        self.pending = 0;
        self.hist = [0.0; 4];
        self.pos = 0.0;
    }

    /// `true` while a key is held or the machine still rings down.
    pub(super) fn active(&self) -> bool {
        self.cooldown > 0
    }

    /// One call of the firmware (two output samples at the DSP rate).
    fn call(&mut self) -> [f32; 2] {
        if self.cooldown != u32::MAX {
            self.cooldown = self.cooldown.saturating_sub(1);
        }
        self.machine.step()
    }

    /// Next output sample at the DSP rate.
    fn dsp_sample(&mut self) -> f32 {
        if self.pending == 0 {
            self.queue = self.call();
            self.pending = 2;
        }
        let v = self.queue[2 - self.pending];
        self.pending -= 1;
        v
    }

    /// One output sample (before the level law) at the host rate.
    pub(super) fn process(&mut self, sample_rate: f32) -> f32 {
        if self.cooldown == 0 && self.pending == 0 {
            return 0.0;
        }
        while self.pos >= 1.0 {
            self.hist = [self.hist[1], self.hist[2], self.hist[3], self.dsp_sample()];
            self.pos -= 1.0;
        }
        let y = cubic(&self.hist, self.pos as f32);
        self.pos += DSP_FRAME_RATE / f64::from(sample_rate);
        y
    }

    /// `n` raw output samples at the DSP rate (tests).
    #[cfg(test)]
    pub(super) fn dsp_block(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.dsp_sample()).collect()
    }
}

impl OrganLayer {
    /// Switches the Bass processor stage (setup time: allocates the stage on first use). Turning
    /// it on selects the plain wheel tables (no B3 tail): the stage replaces the tail for this
    /// model.
    ///
    /// The routines and their DM image come from the user's own OS update file, named by
    /// `NS4_WAVE_TABLES` or the saved app setting (D128, D129). Without a readable file the stage
    /// is not built: `b3_bass_processor` stays as requested, [`Self::b3_bass_firmware_loaded`] is
    /// `false`, the tail is left alone and the layer plays the stage-off model (D22).
    pub fn set_b3_bass_processor(&mut self, on: bool) {
        if on && self.b3_bass.is_none() {
            self.b3_bass = self.parts.b3_bass.take();
            if let Some(stage) = self.b3_bass.as_mut() {
                stage.set_fast(!self.b3_bass_exact);
            }
        }
        let image = if on && self.b3_bass.is_none() && self.parts.may_load() {
            from_env().ok().flatten()
        } else {
            None
        };
        self.set_b3_bass_processor_with(on, image.as_deref());
    }

    /// [`Self::set_b3_bass_processor`] with an explicit image (`None`: no OS update file).
    pub(super) fn set_b3_bass_processor_with(&mut self, on: bool, image: Option<&BassImage>) {
        self.b3_bass_processor = on;
        if on {
            if let (None, Some(image)) = (&self.b3_bass, image) {
                let mut stage = B3BassStage::new(image);
                stage.set_fast(!self.b3_bass_exact);
                self.b3_bass = Some(Box::new(stage));
            }
            if self.b3_bass.is_some() {
                self.set_b3_tail(false);
            }
        }
    }

    /// Chooses the exact (bit identical, slower) native Bass routines instead of the fast f64
    /// ones, which are the default when the stage is on (`--b3-bass-exact on`, D299).
    pub fn set_b3_bass_exact(&mut self, exact: bool) {
        self.b3_bass_exact = exact;
        if let Some(stage) = self.b3_bass.as_mut() {
            stage.set_fast(!exact);
        }
    }

    /// Whether the exact Bass routines are chosen (`--b3-bass-exact on`).
    pub fn b3_bass_exact_on(&self) -> bool {
        self.b3_bass_exact
    }

    /// `true` when the firmware Bass stage exists (the OS update file was read); `false` when it
    /// was switched on without one and the stage-off model plays.
    pub fn b3_bass_firmware_loaded(&self) -> bool {
        self.b3_bass.is_some()
    }

    /// Whether the Bass processor stage is switched on (`--b3-bass-processor on`).
    pub fn b3_bass_processor_on(&self) -> bool {
        self.b3_bass_processor
    }

    /// `true` when the Bass stage replaces the drawbar sum of this layer.
    pub(super) fn b3_bass_active(&self) -> bool {
        self.b3_bass_processor
            && self.b3_bass.is_some()
            && self.model == OrganModel::B3
            && self.b3_bass_mode
            && !self.b3_tail
            && self.effective_tone_source() == ToneWheelSource::B3Wheels
    }

    /// `true` while the stage still carries signal.
    pub(super) fn b3_bass_sounding(&self) -> bool {
        self.b3_bass_active() && self.b3_bass.as_ref().is_some_and(|b| b.active())
    }

    /// Key event hook of `note_on` / `note_off`.
    pub(super) fn b3_bass_key(&mut self, note: usize, down: bool) {
        let oct = i32::from(self.octave_shift.clamp(-2, 2)) * 12;
        let drawbars = *self.active_drawbars();
        let third = self.percussion_third_harmonic;
        if let Some(b) = self.b3_bass.as_mut() {
            if down {
                b.set_registration(&drawbars, third);
                b.note_on(note, note as i32 + oct);
            } else {
                b.note_off(note);
            }
        }
    }

    /// Output of the Bass stage (level law of the B3 weight path).
    pub(super) fn sum_b3_bass(&mut self) -> f32 {
        let level = super::b3_weights::DRY_GAIN * self.level_law().bus_gain();
        let fs = self.sample_rate;
        let drawbars = *self.active_drawbars();
        let third = self.percussion_third_harmonic;
        level
            * self.b3_bass.as_mut().map_or(0.0, |b| {
                b.set_registration(&drawbars, third);
                b.process(fs)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_reproduces_a_line_and_the_end_points() {
        let h = [0.0, 1.0, 2.0, 3.0];
        assert!((cubic(&h, 0.5) - 1.5).abs() < 1e-6);
        assert_eq!(cubic(&h, 0.0), 1.0);
        assert!((cubic(&h, 0.999_999) - 2.0).abs() < 1e-4);
    }

    #[test]
    fn voice_slots_cycle_over_five_presses() {
        let mut s = B3BassStage::new(&super::super::b3_bass_fw::synthetic_image());
        for (n, k) in [
            (60usize, 60i32),
            (64, 64),
            (67, 67),
            (72, 72),
            (76, 76),
            (79, 79),
        ] {
            s.note_on(n, k);
        }
        // the sixth press reuses slot 0: the record of key 79 sits at `0x954E6`
        let first = s.machine.rd(super::super::b3_bass_voice::word_addr(0, 4));
        let want = s.voices.words(79, false).unwrap()[4];
        assert_eq!(first, want);
        assert!(s.active());
    }
}
