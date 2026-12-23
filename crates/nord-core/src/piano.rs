//! 2-Layer Piano Engine & Modal Sympathetic String Resonance (`DSPF`).
//!
//! Spec: `docs/specs/piano-engine.md`

use crate::cbin::piano_sample::NpnoInstrument;
use crate::phase_wrap::wrap_pos;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

/// Stroke cache key of an SFZ load: sample path, root key, loop mode, loop opcodes, `offset`
/// (frames) and `volume` (centi-dB).
type SfzStrokeKey = (
    String,
    u8,
    Option<sfz::LoopMode>,
    Option<usize>,
    Option<usize>,
    usize,
    i32,
);

/// Largest sample file `from_sfz_path` reads (1 GiB).
const MAX_SAMPLE_FILE_BYTES: u64 = 1 << 30;

pub mod category;
mod default_grand;
pub mod downstream;
pub mod ext40;
pub mod label;
pub mod level_q23;
pub mod npno_level;
pub mod q31_kernel;
pub mod smp_page;
pub mod smp_slew;
pub mod smp_unpack;
pub mod smp_voice;
pub mod step_q32;
pub mod timbre_gain;
pub mod touch_curve;
pub mod velocity_curve;
pub mod velocity_level;

mod audio_decode;
#[cfg(test)]
mod bus_gap;
mod extra_voice;
mod gating;
#[cfg(test)]
mod interp_switch;
#[cfg(test)]
mod layer_chain;
#[cfg(test)]
mod loop_tests;
mod pedal_restrike;
mod pedal_voices;
mod sample_loop;
mod sfz;
#[cfg(test)]
mod sfz_bank;
mod sfz_cc;
mod slew_voice;
mod smp_unit;
mod soft_pedal;
pub mod stream_edge;
#[cfg(test)]
mod stream_edge_tests;
mod tail_fade;
mod timbre_gain_tables;
mod touch_layer;
mod unison;

pub use q31_kernel::{SampleInterp, SmpKernel};

/// Maximum simultaneous polyphonic voices per Piano layer (`64` pre-allocated in core; scalable to 120).
pub const MAX_PIANO_VOICES: usize = 64;

/// Number of chromatic resonant sympathetic strings (12 octave-distributed strings across the keyboard).
pub const NUM_SYMPATHETIC_STRINGS: usize = 12;

/// Piano instrument categories on the Nord Stage 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PianoCategory {
    Grand,
    Upright,
    Electric,
    Clav,
    Digital,
    Misc,
}

/// Keyboard velocity curve (`KBD TOUCH`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VelocityTouch {
    Light,
    Medium,
    Heavy,
}

impl VelocityTouch {
    /// Maps incoming MIDI velocity (`1..=127`) to normalized excitation (`0.0..=1.0`).
    pub fn map_velocity(self, velocity: u8) -> f32 {
        let v = f32::from(velocity.clamp(1, 127)) / 127.0;
        match self {
            Self::Light => v.powf(0.65),
            Self::Medium => v,
            Self::Heavy => v.powf(1.55),
        }
    }
}

/// Timbre spectral shaping presets (`PIANO TIMBRE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PianoTimbre {
    Off,
    Soft,
    Mid,
    Bright,
    Dyno1,
    Dyno2,
}

/// Pre-decoded audio stroke waveform ready for lock-free real-time playback.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedPianoStroke {
    pub root_key: u8,
    pub sample_rate: f32,
    pub pcm: Arc<[f32]>,
    pub pcm_right: Option<Arc<[f32]>>,
    /// First looped frame (`F-8 - F-7`): a held note repeats `loop_start..loop_end` (see
    /// `sample_loop`), `None` for strokes that end (key-up strokes, SFZ without loop points).
    pub loop_start: Option<usize>,
    pub loop_end: Option<usize>,
    /// `NpnoStroke::loop_decay`, `0` for non-`.npno` strokes.
    pub loop_decay: i16,
    /// `true` when `pcm` holds the integer samples of a CNSP decode (`y / 8192`), so the hardware
    /// integer MAC applies (`SampleInterp::SmpQ31Hw`); `false` for float WAV / SFZ material.
    pub integer_pcm: bool,
    /// First frame a voice plays (SFZ `offset`): the sample stays shared, the voice starts here.
    /// `0` for every non-SFZ stroke.
    pub start_frame: usize,
    /// Linear gain of the stroke (SFZ `volume`); `1.0` for every non-SFZ stroke.
    pub gain: f32,
    /// History samples `h[-4..-1]` of the `.npno` stroke record, left and right, in `pcm` units
    /// (`stream_edge`); `None` for strokes that have no record (SFZ, WAV, synthetic).
    pub hw_history: Option<[[f32; stream_edge::HISTORY]; 2]>,
}

/// Multi-velocity and key-off release zone descriptor for `.npno` and SFZ/WAV multisample instruments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PianoSampleZone {
    pub key_low: u8,
    pub key_high: u8,
    pub vel_low: u8,
    pub vel_high: u8,
    pub root_key: u8,
    pub tune_cents: i8,
    pub trigger_release: bool,
    pub damper_down: bool,
    pub stroke_idx: usize,
}

/// Pre-decoded playable piano instrument loaded from a `.npno` or open SFZ/WAV multisample bank.
#[derive(Debug, Clone, PartialEq)]
pub struct NpnoSound {
    pub name: String,
    pub key_map: [u8; 128],
    pub tuning_cents: [i8; 128],
    pub stroke_by_key: [Option<usize>; 128],
    pub strokes: Vec<LoadedPianoStroke>,
    /// Optional multi-velocity and `trigger=release` zone list (used by SFZ multisamples).
    pub zones: Vec<PianoSampleZone>,
    /// Hardware level model parsed from the `.npno` header and stroke records (`None` for
    /// synthetic and SFZ sounds); used only when `PianoLayer::firmware_velocity_level` is set.
    pub firmware_level: Option<Arc<npno_level::NpnoLevel>>,
    /// Piano type from the `.npno` CBIN header (`PianoCategory::from_npno_header`); `None` for
    /// synthetic and SFZ sounds.
    pub category: Option<PianoCategory>,
    /// Library size from the header name (`label.rs`); `None` when the name has none.
    pub size: Option<label::PianoSize>,
}

impl NpnoSound {
    /// Voice gain of `note` at `velocity` from the firmware's level law: the ARM writes the
    /// float `level_q23 / 2^23` of the main voice to the SMP voice record (DM `0x9252A`, VERIFIED
    /// by run for two velocities), and the SMP scales the decoded stroke (`y / 8192`) by it.
    /// `None` when the sound has no model or the note is unmapped.
    pub fn firmware_velocity_gain(
        &self,
        note: u8,
        velocity: u8,
        touch: touch_curve::TouchCurve,
    ) -> Option<f32> {
        let model = self.firmware_level.as_ref()?;
        let level = model.main_voice_q23_touch(note, velocity.clamp(1, 127), touch)?;
        Some((level as f32 / 8_388_608.0).min(1.0))
    }

    /// Creates a playable `NpnoSound` from parsed `NpnoInstrument` and raw file bytes.
    pub fn from_npno_bytes(bytes: &[u8]) -> Result<Self, String> {
        let inst = NpnoInstrument::parse(bytes)?;
        let mut strokes = Vec::with_capacity(inst.strokes.len());
        let mut meta = Vec::with_capacity(inst.strokes.len());
        for s in &inst.strokes {
            let (left, right) = crate::cbin::decode_npno_stroke(s, bytes)?;
            let idx = strokes.len();
            strokes.push(LoadedPianoStroke {
                root_key: s.root_key,
                sample_rate: s.sample_rate as f32,
                pcm: left.into(),
                pcm_right: right.map(Into::into),
                loop_start: s.loop_start.map(|x| x as usize),
                loop_end: s.loop_end.map(|x| x as usize),
                loop_decay: s.loop_decay,
                integer_pcm: true,
                start_frame: 0,
                gain: 1.0,
                hw_history: Some(
                    [s.init_left, s.init_right]
                        .map(|h| h.map(|y| f32::from(y) / q31_kernel::Y_PER_UNIT)),
                ),
            });
            meta.push((idx, s.root_key, s.stroke_kind, s.vel_low));
        }

        let mut stroke_by_key = [None; 128];
        let mut zones = Vec::new();
        for note in 0..128u8 {
            let Some(root) = inst.root_key_for_note(note) else {
                continue;
            };
            let tune_cents = inst.cents_detune_for_note(note);
            let mut normal: Vec<(usize, u8)> = meta
                .iter()
                .filter(|(_, rk, kind, _)| *rk == root && *kind == crate::cbin::NPNO_STROKE_NORMAL)
                .map(|&(idx, _, _, vel)| (idx, vel))
                .collect();
            if normal.is_empty() {
                normal = meta
                    .iter()
                    .filter(|(_, rk, kind, _)| {
                        *rk == root && *kind == crate::cbin::NPNO_STROKE_DAMPER
                    })
                    .map(|&(idx, _, _, vel)| (idx, vel))
                    .collect();
            }
            // `.npno` stroke byte `0x0D` (`vel_low`) encodes attenuation/softness (`0` = loudest `fff`, larger = softer `ppp`).
            // Sort descending (softest first -> loudest `0` last) before computing ascending MIDI velocity ranges.
            normal.sort_by_key(|a| std::cmp::Reverse(a.1));

            if let Some(&(mid_idx, _)) = normal.get(normal.len() / 2) {
                stroke_by_key[note as usize] = Some(mid_idx);
            } else if !strokes.is_empty() {
                stroke_by_key[note as usize] = Some(0);
            }

            Self::push_velocity_zones(&mut zones, note, root, tune_cents, false, false, &normal);

            let mut damper: Vec<(usize, u8)> = meta
                .iter()
                .filter(|(_, rk, kind, _)| *rk == root && *kind == crate::cbin::NPNO_STROKE_DAMPER)
                .map(|&(idx, _, _, vel)| (idx, vel))
                .collect();
            damper.sort_by_key(|a| std::cmp::Reverse(a.1));
            Self::push_velocity_zones(&mut zones, note, root, tune_cents, false, true, &damper);

            let mut release: Vec<(usize, u8)> = meta
                .iter()
                .filter(|(_, rk, kind, _)| *rk == root && *kind == crate::cbin::NPNO_STROKE_RELEASE)
                .map(|&(idx, _, _, vel)| (idx, vel))
                .collect();
            release.sort_by_key(|a| std::cmp::Reverse(a.1));
            Self::push_velocity_zones(&mut zones, note, root, tune_cents, true, false, &release);
        }

        let size = label::PianoLabel::parse(&inst.name).size;
        Ok(Self {
            name: inst.name,
            key_map: inst.key_map,
            tuning_cents: inst.tuning_cents,
            stroke_by_key,
            strokes,
            zones,
            firmware_level: npno_level::NpnoLevel::parse(bytes).map(Arc::new),
            category: PianoCategory::from_npno_header(bytes),
            size,
        })
    }

    fn push_velocity_zones(
        zones: &mut Vec<PianoSampleZone>,
        note: u8,
        root_key: u8,
        tune_cents: i8,
        trigger_release: bool,
        damper_down: bool,
        sorted_soft_to_loud: &[(usize, u8)],
    ) {
        let count = sorted_soft_to_loud.len();
        if count == 0 {
            return;
        }
        let max_att = sorted_soft_to_loud
            .iter()
            .map(|&(_, a)| a)
            .max()
            .unwrap_or(0)
            .max(1);
        let center_vel = |att: u8| -> u8 {
            let scaled = (f32::from(max_att.saturating_sub(att)) / f32::from(max_att)) * 127.0;
            scaled.round().clamp(0.0, 127.0) as u8
        };

        let mut prev_high = 0u8;
        for (i, &(stroke_idx, att)) in sorted_soft_to_loud.iter().enumerate() {
            let vel_low = if i == 0 {
                0
            } else {
                prev_high.saturating_add(1).min(127)
            };
            let vel_high = if i + 1 >= count {
                127
            } else {
                let c0 = u16::from(center_vel(att));
                let c1 = u16::from(center_vel(sorted_soft_to_loud[i + 1].1));
                (((c0 + c1) / 2) as u8).max(vel_low).min(126)
            };
            prev_high = vel_high;
            zones.push(PianoSampleZone {
                key_low: note,
                key_high: note,
                vel_low,
                vel_high,
                root_key,
                tune_cents,
                trigger_release,
                damper_down,
                stroke_idx,
            });
        }
    }

    /// Creates a synthetic in-memory sound fixture for fast, deterministic testing.
    pub fn new_synthetic(name: &str, root_key: u8, pcm: &[f32], sample_rate: f32) -> Self {
        let key_map = [root_key; 128];
        let tuning_cents = [0i8; 128];
        let stroke = LoadedPianoStroke {
            root_key,
            sample_rate,
            pcm: pcm.to_vec().into(),
            pcm_right: None,
            loop_start: None,
            loop_end: None,
            loop_decay: 0,
            integer_pcm: false,
            start_frame: 0,
            gain: 1.0,
            hw_history: None,
        };
        let strokes = vec![stroke];
        let stroke_by_key = [Some(0); 128];
        Self {
            name: name.to_string(),
            key_map,
            tuning_cents,
            stroke_by_key,
            strokes,
            zones: Vec::new(),
            firmware_level: None,
            category: None,
            size: None,
        }
    }

    /// Loads an open SFZ instrument from text and a callback that resolves WAV paths into RAM bytes.
    ///
    /// Shared `sample=` paths are decoded once into `Arc<[f32]>` RAM buffers. Supports multi-velocity
    /// (`lovel`/`hivel`), key ranges (`lokey`/`hikey`/`key`/`pitch_keycenter`), fine `tune`,
    /// loops (`loop_mode`, `loop_start`/`loop_end`), and key-off release samples (`trigger=release`).
    pub fn from_sfz_str<F>(name: &str, sfz_text: &str, mut load_sample: F) -> Result<Self, String>
    where
        F: FnMut(&str) -> Result<Vec<u8>, String>,
    {
        let parsed = sfz::parse_sfz_regions(sfz_text);
        if parsed.is_empty() {
            return Err("no SFZ <region> entries found".to_string());
        }

        let mut strokes: Vec<LoadedPianoStroke> = Vec::new();
        let mut zones: Vec<PianoSampleZone> = Vec::new();
        let mut cache: HashMap<SfzStrokeKey, usize> = HashMap::new();
        let mut pcm_cache: HashMap<String, (f32, Arc<[f32]>)> = HashMap::new();
        let mut total_frames = 0usize;
        let mut key_map = [60u8; 128];
        let mut tuning_cents = [0i8; 128];
        let mut stroke_by_key = [None; 128];

        for reg in parsed {
            let Some(sample_rel) = reg.sample.clone() else {
                continue;
            };
            let full_path = if reg.default_path.is_empty() {
                sample_rel.clone()
            } else {
                format!("{}{}", reg.default_path, sample_rel)
            };
            let cache_key: SfzStrokeKey = (
                full_path.clone(),
                reg.root_key,
                reg.loop_mode,
                reg.loop_start,
                reg.loop_end,
                reg.offset,
                (reg.volume_db * 100.0).round() as i32,
            );
            let stroke_idx = if let Some(&idx) = cache.get(&cache_key) {
                idx
            } else {
                // One decode per file: regions that only differ by `offset` / `volume` (Accurate
                // Salamander reuses a file for up to three keys) share the sample buffer.
                let (sample_rate, pcm) = match pcm_cache.get(&full_path) {
                    Some(hit) => hit.clone(),
                    None => {
                        let wav_bytes = load_sample(&full_path)?;
                        let (rate, pcm) = audio_decode::parse_audio_mono(&wav_bytes)?;
                        total_frames = total_frames.saturating_add(pcm.len());
                        if total_frames > audio_decode::MAX_BANK_FRAMES {
                            return Err(format!(
                                "SFZ bank decodes to more than {} frames (memory cap)",
                                audio_decode::MAX_BANK_FRAMES
                            ));
                        }
                        let entry: (f32, Arc<[f32]>) = (rate, pcm.into());
                        pcm_cache.insert(full_path.clone(), entry.clone());
                        entry
                    }
                };
                // SFZ loops only for `loop_mode=loop_continuous|loop_sustain` (`sfz.rs`).
                let points = reg.loop_points(pcm.len());
                let idx = strokes.len();
                strokes.push(LoadedPianoStroke {
                    root_key: reg.root_key,
                    sample_rate,
                    start_frame: reg.offset.min(pcm.len().saturating_sub(1)),
                    gain: reg.gain(),
                    pcm,
                    pcm_right: None,
                    loop_start: points.map(|p| p.0),
                    loop_end: points.map(|p| p.1),
                    loop_decay: 0,
                    integer_pcm: false,
                    hw_history: None,
                });
                cache.insert(cache_key, idx);
                idx
            };

            zones.push(PianoSampleZone {
                key_low: reg.key_low,
                key_high: reg.key_high,
                vel_low: reg.vel_low,
                vel_high: reg.vel_high,
                root_key: reg.root_key,
                tune_cents: reg.tune_cents,
                trigger_release: reg.trigger_release,
                damper_down: false,
                stroke_idx,
            });

            if !reg.trigger_release {
                for note in reg.key_low..=reg.key_high {
                    key_map[note as usize] = reg.root_key;
                    tuning_cents[note as usize] = reg.tune_cents;
                    if stroke_by_key[note as usize].is_none() {
                        stroke_by_key[note as usize] = Some(stroke_idx);
                    }
                }
            }
        }

        if strokes.is_empty() {
            return Err("SFZ regions did not load any audio samples".to_string());
        }

        Ok(Self {
            name: name.to_string(),
            key_map,
            tuning_cents,
            stroke_by_key,
            strokes,
            zones,
            firmware_level: None,
            category: None,
            size: None,
        })
    }

    /// Loads an SFZ file and its referenced WAV or FLAC multisamples from disk into RAM.
    pub fn from_sfz_path(sfz_path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(sfz_path)
            .map_err(|e| format!("failed to read SFZ {}: {e}", sfz_path.display()))?;
        let base_dir = sfz_path.parent().unwrap_or_else(|| Path::new("."));
        let name = sfz_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("SFZ Piano");
        Self::from_sfz_str(name, &text, |rel| {
            let normalized = rel.replace('\\', "/");
            // `join` replaces the base for an absolute path, and a UNC path (`\\host\share`)
            // would make `metadata` contact that host. `..` stays (Salamander needs it).
            if is_absolute_sample_path(&normalized) {
                return Err(format!("sample path {rel:?} must be relative"));
            }
            let full = base_dir.join(normalized);
            // A sample is a regular file of sane size: not a device or FIFO (`/dev/zero` never
            // ends) and not a multi-GiB file that would exhaust memory.
            let meta = std::fs::metadata(&full)
                .map_err(|e| format!("failed to read sample {}: {e}", full.display()))?;
            if !meta.is_file() || meta.len() > MAX_SAMPLE_FILE_BYTES {
                return Err(format!(
                    "sample {} is not a regular file under 1 GiB",
                    full.display()
                ));
            }
            std::fs::read(&full)
                .map_err(|e| format!("failed to read sample {}: {e}", full.display()))
        })
    }

    /// Resolves the best `(stroke_idx, tune_cents)` for `(note, velocity, trigger_release)`.
    #[inline]
    pub fn select_stroke(
        &self,
        note: u8,
        velocity: u8,
        trigger_release: bool,
    ) -> Option<(usize, i8)> {
        self.select_stroke_with_damper(note, velocity, trigger_release, false)
    }

    /// Resolves the best `(stroke_idx, tune_cents)` with optional damper-pedal-down (`kind = 1`) selection.
    #[inline]
    pub fn select_stroke_with_damper(
        &self,
        note: u8,
        velocity: u8,
        trigger_release: bool,
        damper_down: bool,
    ) -> Option<(usize, i8)> {
        let vel = velocity.clamp(1, 127);
        if !trigger_release && damper_down {
            if let Some(zone) = self.zones.iter().find(|z| {
                !z.trigger_release
                    && z.damper_down
                    && note >= z.key_low
                    && note <= z.key_high
                    && vel >= z.vel_low
                    && vel <= z.vel_high
            }) {
                return Some((zone.stroke_idx, zone.tune_cents));
            }
        }
        if let Some(zone) = self.zones.iter().find(|z| {
            z.trigger_release == trigger_release
                && !z.damper_down
                && note >= z.key_low
                && note <= z.key_high
                && vel >= z.vel_low
                && vel <= z.vel_high
        }) {
            return Some((zone.stroke_idx, zone.tune_cents));
        }
        if trigger_release {
            None
        } else {
            let idx = self.stroke_by_key[(note as usize).min(127)]?;
            Some((idx, self.tuning_cents[(note as usize).min(127)]))
        }
    }

    /// Returns true if `note` maps to multiple velocity-switched multisample layers.
    #[inline]
    pub fn has_velocity_layers(&self, note: u8) -> bool {
        self.zones
            .iter()
            .filter(|z| {
                !z.trigger_release && !z.damper_down && note >= z.key_low && note <= z.key_high
            })
            .take(2)
            .count()
            > 1
    }
}

/// Clean-room RIFF/WAVE parser decoding 8/16/24-bit integer PCM or 32-bit IEEE float into mono `f32`.
pub fn parse_wav_mono(bytes: &[u8]) -> Result<(f32, Vec<f32>), String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("invalid RIFF/WAVE header".to_string());
    }
    let mut pos = 12usize;
    let mut format_tag = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(size).min(bytes.len());
        let chunk = &bytes[payload_start..payload_end];

        if id == b"fmt " && chunk.len() >= 16 {
            format_tag = u16::from_le_bytes(chunk[0..2].try_into().unwrap());
            channels = u16::from_le_bytes(chunk[2..4].try_into().unwrap());
            sample_rate = u32::from_le_bytes(chunk[4..8].try_into().unwrap());
            bits_per_sample = u16::from_le_bytes(chunk[14..16].try_into().unwrap());
            // WAVE_FORMAT_EXTENSIBLE (0xFFFE, written by most DAWs for 24-bit files, Accurate
            // Salamander V6.2e WAV among them): the real tag is the first two bytes of the
            // sub-format GUID at offset 24 of the `fmt ` chunk.
            if format_tag == 0xFFFE && chunk.len() >= 26 {
                format_tag = u16::from_le_bytes(chunk[24..26].try_into().unwrap());
            }
        } else if id == b"data" {
            data_slice = Some(chunk);
        }

        let padded = size + (size & 1);
        pos = payload_start.saturating_add(padded);
    }

    let data = data_slice.ok_or_else(|| "WAV missing data chunk".to_string())?;
    if channels == 0 || sample_rate == 0 {
        return Err("WAV missing valid fmt chunk".to_string());
    }
    let ch = channels as usize;
    let bytes_per_sample = (bits_per_sample as usize) / 8;
    if bytes_per_sample == 0 {
        return Err("invalid WAV bit depth".to_string());
    }
    let frame_bytes = ch * bytes_per_sample;
    let frame_count = data.len() / frame_bytes;
    if frame_count > audio_decode::MAX_FILE_FRAMES {
        return Err(format!(
            "WAV longer than {} frames (decoded size cap)",
            audio_decode::MAX_FILE_FRAMES
        ));
    }
    let mut out = Vec::with_capacity(frame_count);

    for frame in 0..frame_count {
        let mut acc = 0.0f32;
        for c in 0..ch {
            let off = frame * frame_bytes + c * bytes_per_sample;
            let sample = match (format_tag, bits_per_sample) {
                (1, 8) => (f32::from(data[off]) - 128.0) / 128.0,
                (1, 16) => {
                    let s = i16::from_le_bytes([data[off], data[off + 1]]);
                    f32::from(s) / 32768.0
                }
                (1, 24) => {
                    let raw = (i32::from(data[off]))
                        | (i32::from(data[off + 1]) << 8)
                        | (i32::from(data[off + 2] as i8) << 16);
                    (raw as f32) / 8_388_608.0
                }
                (3, 32) => {
                    let v = f32::from_le_bytes([
                        data[off],
                        data[off + 1],
                        data[off + 2],
                        data[off + 3],
                    ]);
                    // NaN would survive `clamp`; a non-finite sample is silence.
                    if v.is_finite() {
                        v
                    } else {
                        0.0
                    }
                }
                _ => {
                    return Err(format!(
                        "unsupported WAV format tag {format_tag} / {bits_per_sample}-bit"
                    ));
                }
            };
            acc += sample;
        }
        out.push((acc / ch as f32).clamp(-1.0, 1.0));
    }

    Ok((sample_rate as f32, out))
}

/// True for a rooted path (`/x`, `\\x`, UNC after `\`→`/`), a drive prefix (`C:x`) or an OS prefix.
fn is_absolute_sample_path(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/')
        || (b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic())
        || Path::new(p).has_root()
        || Path::new(p)
            .components()
            .any(|c| matches!(c, std::path::Component::Prefix(_)))
}

#[derive(Debug, Clone, Copy, Default)]
struct PianoVoice {
    active: bool,
    sustained: bool,
    sostenuto_held: bool,
    releasing: bool,
    soft_release: bool,
    is_release_sample: bool,
    note: u8,
    last_velocity: u8,
    freq: f32,
    phase: f32,
    phase_detune: f32,
    amp: f32,
    env: f32,
    gain: f32,
    stroke_idx: Option<usize>,
    sample_pos: f64,
    sample_pos_detune: f64,
    sample_step: f64,
    sample_step_detune: f64,
    /// Extra first voice of a firmware note-on (released with its note, no release sample of its own).
    extra: bool,
    /// Channel gains of a voice started under `firmware_unison`; such a voice has its own
    /// detune and no legacy second read. `None` for every other voice.
    firmware_pan: Option<[f32; 2]>,
    /// Firmware gain slew of the voice (`piano/slew_voice.rs`); inactive unless `firmware_slew`.
    slew: slew_voice::SlewVoice,
    /// Start order of the voice in its layer: the older one is stolen first on a tie.
    serial: u64,
}

/// 2-pole modal harmonic string resonator for Advanced String Resonance.
#[derive(Debug, Clone, Copy, Default)]
struct ModalResonator {
    y1: f32,
    y2: f32,
    cos_w: f32,
    sin_w: f32,
    r: f32,
}

impl ModalResonator {
    fn configure(&mut self, freq_hz: f32, t60_sec: f32, sample_rate: f32) {
        let w = TAU * (freq_hz / sample_rate).clamp(0.001, 0.45);
        self.cos_w = w.cos();
        self.sin_w = w.sin();
        self.r = (-6.907755 / (t60_sec * sample_rate))
            .exp()
            .clamp(0.9, 0.99995);
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = (1.0 - self.r * self.r) * self.sin_w * x + 2.0 * self.r * self.cos_w * self.y1
            - self.r * self.r * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Single Piano Layer (`Piano A` or `Piano B`) with modal sympathetic string resonance and pedal noise.
#[derive(Debug, Clone)]
pub struct PianoLayer {
    pub sample_rate: f32,
    pub category: PianoCategory,
    pub touch: VelocityTouch,
    pub timbre: PianoTimbre,
    pub string_resonance_enabled: bool,
    /// Switch off the features the manual denies to the loaded piano's type and size
    /// (`piano/gating.rs`). Default `false` (D22).
    pub type_gating: bool,
    pub pedal_noise_enabled: bool,
    /// Sound menu "Piano Pedal Noise Level" as a linear gain (`1.0` = 0 dB, the default).
    pub pedal_noise_gain: f32,
    /// Sound menu "Piano String Res Level" as a linear gain (`1.0` = 0 dB, the default).
    pub string_res_gain: f32,
    /// System menu Fine Tune in cents, applied to voices started afterwards (default `0.0`).
    pub master_tune_cents: f32,
    /// Pitch stick bend in cents (manual p.18 PSTICK), applied live to every sounding voice; set
    /// with [`Self::set_bend_cents`]. Default `0.0` leaves the render bit-identical.
    bend_cents: f32,
    /// `2^(bend_cents / 1200)`; exactly `1.0` at the default.
    bend_ratio: f64,
    pub soft_release: bool,
    /// Piano Unison hammer/string detune spread (`0` = Off, `1..=3`).
    pub unison: u8,
    /// Piano Dynamic Range Compressor (`0` = Off, `1..=3`).
    pub dyn_comp: u8,
    /// Keyboard octave transposition (`-2..=+2`).
    pub octave_shift: i8,
    pub damper_pedal_down: bool,
    /// Half-pedal state: dampers half-raised (pedal depth in `0.2..0.5`), so keys released now fall
    /// back on the slower soft-release decay. Set by the engine pedal router.
    /// ASSUMED: slow decay stands in for partial damping, see `docs/specs/midi-and-control.md`.
    pub damper_half: bool,
    pub sostenuto_pedal_down: bool,
    pub soft_pedal_down: bool,
    pub sound: Option<Arc<NpnoSound>>,
    /// Firmware level law (default `true`): `.npno` sounds with a parsed level model start the
    /// voices the firmware starts, each with the gain `level_q23 / 2^23`
    /// (`piano/extra_voice.rs`). SFZ/WAV and synthetic sounds have no model and always use the
    /// legacy touch curve; set `false` to force the legacy path for `.npno` sounds too.
    pub firmware_velocity_level: bool,
    /// Program Touch from the firmware velocity curves ([`touch_curve`], edit `0x159`, curve ids
    /// 10 / 11 / 13, VERIFIED against the ARM): `.npno` sounds with a level model play the
    /// curve of `touch` (stroke layer and level), other sounds scale the Medium response by the
    /// verified level difference of the curve. Default `true` since D165 (the file bits are
    /// VERIFIED by recall of every factory program); `false` (`--legacy-piano-touch`): Medium for
    /// every `.npno` note and the ASSUMED power curves for the others.
    pub firmware_touch: bool,
    /// Voice gain follows the SMP slew of the real firmware (`piano/slew_voice.rs`,
    /// `docs/research/smp-slew.md`): hold gain `0.21875 * level` with the velocity dependent
    /// slow decay and the firmware release, instead of the engine envelope (80 / 180 ms release),
    /// and the first (extra) voice, which the SMP mutes, is not started. Only `.npno` sounds with a
    /// level model; needs `firmware_velocity_level`. Default `false` (D22, OQ20).
    pub firmware_slew: bool,
    /// `DYN COMP` does nothing, as on the LLE: neither the native velocity power law nor the output
    /// compressor runs. EMPIRICAL (oracle, not hardware): LLE lane and host velocity slopes and
    /// levels do not change with the program's Dyn Comp value, while `touch` does
    /// (`docs/research/lle-layer-gain-slopes.md` s5, `tools/lle_layer_intervene.py`, D450).
    /// Default `false`.
    pub firmware_dyn_comp: bool,
    /// Key-up sample (note-off stroke) with the firmware level ratio and decay on the engine
    /// envelope path (`piano/slew_voice.rs::key_up_decay_tau_s`, `docs/research/piano-release-voice.md`):
    /// amplitude `F15` (1.0, 0.922 at velocity 127) in the units of the note amplitude `level`,
    /// instead of `0.30 * level`, and time constant 0.2426 s instead of 1.15 s. No effect with
    /// `firmware_slew` (that path already plays the record). Default `false` (D22).
    pub firmware_key_up: bool,
    /// At the edges of a `.npno` stroke the SMP kernel reads the samples the hardware voice has
    /// there (`stream_edge`): the record's history before the start and the loop start after the
    /// loop end, instead of repeating the edge sample and reading past the loop. No effect with
    /// `SampleInterp::Cubic` or on SFZ / WAV strokes. Default `false` (D22).
    pub firmware_stream_edges: bool,
    /// Unison as the firmware plays it (`piano/unison.rs`), for sounds with a level model. Off:
    /// the ASSUMED 3.5 / 7 / 11.5 cent second read. Default `false` (D22).
    pub firmware_unison: bool,
    /// Notes struck with the damper pedal down take the firmware voice list too (the same
    /// voices and gains as with the pedal up, `piano/pedal_voices.rs`, VERIFIED by the ARM run
    /// `tools/arm_piano_pedal.py`) instead of the legacy damper-stroke path. Default `true`
    /// since D262 (issue #679: the legacy path starts one voice where the firmware starts two,
    /// about 6 dB quieter); the pedal-down key-up record placement stays unmodelled and the
    /// engine's own sustain logic releases the voices.
    pub firmware_pedal_voices: bool,
    /// The soft pedal (CC67) as the firmware plays it (D279, owner-approved flip): a note struck
    /// with the pedal down takes the velocity 15 lower plus a measured level residual
    /// (`soft_pedal`). `false` keeps the flat 0.76 amplitude scale (`--legacy-piano-soft-pedal`).
    pub firmware_soft_pedal: bool,
    /// The velocity the key was struck with while the soft pedal law reshapes the note (set by
    /// `note_on_with_gain`, read by the amplitude scale; 0 outside a note-on).
    soft_struck_velocity: u8,
    /// A note struck again while the damper pedal still holds an earlier instance of it leaves
    /// that instance ringing until the pedal lifts (the firmware writes the hold word to the old
    /// voices, `piano/pedal_restrike.rs`, `docs/research/piano-pedal-keyup.md` s3), and the lift
    /// plays one key-up sample per note. Default `true` (D282, owner-approved flip of D263);
    /// `false` (`--legacy-piano-pedal-restrike`) damps the previous instance with its soft release.
    /// VERIFIED on the ARM run (`tools/arm_piano_keyup.py --scenario d --skip-spin`): the hold word
    /// on the old pair, both pairs released with the 44 ms word at the lift, one key-up start.
    pub firmware_pedal_restrike: bool,
    /// Play the Soft / Mid / Bright timbre as the firmware does: a gain per note from the ROM tables of
    /// `kEq` (`piano/timbre_gain.rs`, VERIFIED by the ARM run, `docs/research/piano-timbre-gain.md`)
    /// instead of the engine's IIR contour. Default `false` (D22): the gain at note start is the whole
    /// model; the firmware's retarget of sounding voices is not played.
    pub firmware_timbre_gain: bool,
    /// Scale the sample path by the SMP bus convention (`downstream::FIRMWARE_SAMPLE_SCALE`,
    /// 0.5) instead of the legacy 0.55. Default `false`: the Q31 receiver convention is ASSUMED.
    pub firmware_bus_scale: bool,
    /// Scale the sample path by the verified FX receiver path `4 G = 0.7464`
    /// (`downstream::receiver_path_sample_scale`, engine unit read as the DAC fraction, ASSUMED)
    /// instead of the legacy 0.55; wins over `firmware_bus_scale`. The scale is per unit of SMP
    /// voice gain, so every voice also takes the hold gain (`piano/smp_unit.rs`). Default
    /// `false` (OQ20, D22).
    pub receiver_chain_scale: bool,
    /// Scale the sample path by the SMP ring float, `2.0` per `y / 8192`
    /// (`downstream::SMP_RING_SAMPLE_SCALE`, VERIFIED derivation), so the native level reads like
    /// the LLE SMP lane before the FX stage; wins over `receiver_chain_scale`. A measurement mode
    /// for OQ20 (`docs/research/piano-slew-ring-gap.md`). Default `false` (D22).
    pub smp_ring_scale: bool,
    /// Layer level fader follows the firmware law `(v / 127)^2` (handler `0xC011A7A4`, run live
    /// in `tools/arm_layer_level.py`) instead of the linear engine fader. Default `true` since
    /// D281: the real sender `0xC023195C` writes `(v / 127)^2` to the FX gain words of the SMP
    /// stream (`tools/arm_piano_layer_chain.py`, 40 of 40 runs, `piano/layer_chain.rs`);
    /// `--legacy-piano-layer-law` restores the linear fader.
    pub firmware_layer_law: bool,
    /// Sample interpolation: hardware-parity SMP kernel (default) or the older cubic.
    pub sample_interp: SampleInterp,
    kernel: &'static SmpKernel,
    voices: [PianoVoice; MAX_PIANO_VOICES],
    voice_serial: u64,
    resonators: [ModalResonator; NUM_SYMPATHETIC_STRINGS],
    undamped_keys: [bool; 128],
    pedal_noise_env: f32,
    pedal_brush_env: f32,
    pedal_cutoff_hz: f32,
    pedal_lp_state: f32,
    rng_state: u32,
    timbre_lp: f32,
    timbre_bp_state: [f32; 2],
    timbre_low_lp: f32,
    dyn_comp_env: f32,
}

impl PianoLayer {
    #[cfg(test)]
    pub(crate) fn voice_excitation_for_test(&self, note: u8) -> Option<(f32, f32, bool)> {
        self.voices
            .iter()
            .find(|v| v.active && !v.is_release_sample && !v.releasing && v.note == note)
            .or_else(|| {
                self.voices
                    .iter()
                    .find(|v| v.active && !v.is_release_sample && v.note == note)
            })
            .map(|v| (v.amp, v.gain, v.releasing))
    }

    pub fn new(sample_rate: f32) -> Self {
        let fs = sample_rate.max(8000.0);
        let mut resonators = [ModalResonator::default(); NUM_SYMPATHETIC_STRINGS];
        // Tune 12 sympathetic resonance modes across the keyboard (C2 up to B7)
        for (i, res) in resonators.iter_mut().enumerate() {
            let midi_note = 24.0 + (i as f32) * 7.0;
            let f = 440.0 * 2.0f32.powf((midi_note - 69.0) / 12.0);
            let t60 = (5.0 - 0.15 * i as f32).clamp(1.5, 5.0);
            res.configure(f, t60, fs);
        }
        let sound = Some(default_grand::shared(fs));

        Self {
            sample_rate: fs,
            category: PianoCategory::Grand,
            touch: VelocityTouch::Medium,
            timbre: PianoTimbre::Off,
            string_resonance_enabled: true,
            type_gating: false,
            pedal_noise_enabled: true,
            pedal_noise_gain: 1.0,
            string_res_gain: 1.0,
            master_tune_cents: 0.0,
            bend_cents: 0.0,
            bend_ratio: 1.0,
            soft_release: false,
            unison: 0,
            dyn_comp: 0,
            octave_shift: 0,
            damper_pedal_down: false,
            damper_half: false,
            sostenuto_pedal_down: false,
            soft_pedal_down: false,
            sound,
            firmware_velocity_level: true,
            firmware_touch: true,
            firmware_slew: false,
            firmware_dyn_comp: false,
            firmware_key_up: false,
            firmware_stream_edges: false,
            firmware_unison: false,
            firmware_pedal_voices: true,
            firmware_soft_pedal: true,
            soft_struck_velocity: 0,
            firmware_pedal_restrike: true,
            firmware_timbre_gain: false,
            firmware_bus_scale: false,
            receiver_chain_scale: false,
            smp_ring_scale: false,
            firmware_layer_law: true,
            sample_interp: SampleInterp::default(),
            kernel: SmpKernel::shared(),
            voices: [PianoVoice::default(); MAX_PIANO_VOICES],
            voice_serial: 0,
            resonators,
            undamped_keys: [false; 128],
            pedal_noise_env: 0.0,
            pedal_brush_env: 0.0,
            pedal_cutoff_hz: 140.0,
            pedal_lp_state: 0.0,
            rng_state: 0xA511_E9B3,
            timbre_lp: 0.0,
            timbre_bp_state: [0.0; 2],
            timbre_low_lp: 0.0,
            dyn_comp_env: 0.0,
        }
    }

    /// Assigns or unloads a pre-decoded `.npno` or SFZ sound library.
    pub fn set_sound(&mut self, sound: Option<Arc<NpnoSound>>) {
        drop(self.replace_sound(sound));
    }

    /// [`Self::set_sound`] that returns the previous sound, so the caller (the audio thread) can
    /// hand it to another thread instead of freeing a large sample bank itself.
    pub fn replace_sound(&mut self, sound: Option<Arc<NpnoSound>>) -> Option<Arc<NpnoSound>> {
        for v in &mut self.voices {
            v.active = false;
        }
        std::mem::replace(&mut self.sound, sound)
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        self.note_on_with_gain(note, velocity, 1.0);
    }

    fn allocate_voice_slot(&self, match_note: Option<u8>) -> usize {
        if let Some(n) = match_note {
            if let Some(pos) = self
                .voices
                .iter()
                .position(|v| v.active && !v.is_release_sample && v.note == n)
            {
                return pos;
            }
        }
        if let Some(pos) = self.voices.iter().position(|v| !v.active) {
            return pos;
        }
        let mut best = 0;
        let mut min_score = f32::MAX;
        let mut best_serial = u64::MAX;
        for (i, v) in self.voices.iter().enumerate() {
            let base = if v.slew.is_active() {
                v.env * v.slew.steal_level()
            } else {
                v.env
            };
            let mut score = if v.releasing { base * 0.1 } else { base };
            if v.is_release_sample {
                score *= 0.05;
            }
            // Held sampled voices all sit at `env = 1.0`: without the age tie-break every new
            // note would take the same slot and cut the one just played (#1217).
            if score < min_score || (score == min_score && v.serial < best_serial) {
                min_score = score;
                best_serial = v.serial;
                best = i;
            }
        }
        best
    }

    fn take_serial(&mut self) -> u64 {
        self.voice_serial += 1;
        self.voice_serial
    }

    pub fn note_on_with_gain(&mut self, note: u8, velocity: u8, gain: f32) {
        // Soft pedal (D279): struck as the velocity 15 lower, with the measured level residual.
        let struck = velocity;
        let velocity = if self.soft_pedal_down && self.firmware_soft_pedal {
            soft_pedal::effective_velocity(velocity)
        } else {
            velocity
        };
        self.soft_struck_velocity = struck;
        let gain = gain * self.firmware_timbre_factor(note, velocity);
        let effective_note =
            (i32::from(note) + i32::from(self.octave_shift.clamp(-2, 2)) * 12).clamp(0, 127) as u8;
        let freq = 440.0 * 2.0f32.powf((f32::from(effective_note) - 69.0) / 12.0);
        let note_idx = (note as usize).min(127);
        self.undamped_keys[note_idx] = true;

        let unison_cents = match self.unison {
            1 => 3.5,
            2 => 7.0,
            3 => 11.5,
            _ => 0.0,
        };
        let detune_ratio = 2.0f64.powf(unison_cents / 1200.0);
        if self.firmware_velocity_level
            && self.start_firmware_voices(note, velocity, effective_note, freq, detune_ratio, gain)
        {
            return;
        }

        let damper_down = self.damper_pedal_down;
        let (stroke_idx, sample_step, has_multi_vel) = if let Some(snd) = &self.sound {
            if let Some((idx, cents)) =
                snd.select_stroke_with_damper(effective_note, velocity, false, damper_down)
            {
                if let Some(st) = snd.strokes.get(idx) {
                    let root = st.root_key;
                    let semitones = (f32::from(effective_note) - f32::from(root))
                        + (f32::from(cents) / 100.0)
                        + self.master_tune_cents / 100.0;
                    let pitch_ratio = 2.0f32.powf(semitones / 12.0);
                    let step = (pitch_ratio as f64)
                        * ((st.sample_rate as f64) / (self.sample_rate as f64));
                    (Some(idx), step, snd.has_velocity_layers(effective_note))
                } else {
                    (None, 0.0, false)
                }
            } else {
                (None, 0.0, false)
            }
        } else {
            (None, 0.0, false)
        };

        // SFZ `offset`: the voice starts at the stroke's first frame (`volume` is applied per
        // sample in `sample_stroke_stereo_at`).
        let start_frame = stroke_idx
            .and_then(|i| self.sound.as_ref()?.strokes.get(i))
            .map_or(0.0, |st| st.start_frame as f64);

        // Smoothly damp any previous sustaining instance of the same note rather than hard-cutting
        // mid-wave; pedal-held instances stay under `firmware_pedal_restrike`.
        self.damp_previous_instances(note);

        let touch = self.touch_curve();
        let firmware_gain = if self.firmware_velocity_level {
            self.sound
                .as_ref()
                .and_then(|snd| snd.firmware_velocity_gain(effective_note, velocity, touch))
        } else {
            None
        };
        let base_amp = firmware_gain.unwrap_or_else(|| self.touch_fallback_amp(velocity));
        let compressed_amp = match self.effective_dyn_comp() {
            1 => base_amp.powf(0.82),
            2 => base_amp.powf(0.68),
            3 => base_amp.powf(0.55),
            _ => base_amp,
        };
        // Multisample .npno strokes already encode ~6 dB of hammer dynamics; add natural acoustic expression on top.
        let shaped_amp = if firmware_gain.is_some() {
            // The firmware level law already includes the hammer dynamics of the strokes.
            compressed_amp
        } else if has_multi_vel {
            0.22 + 0.78 * compressed_amp.powf(0.9)
        } else {
            compressed_amp
        };
        let una_corda_scale = self.una_corda_scale();
        let amp = (shaped_amp * una_corda_scale).clamp(0.0, 1.0);

        let idx = self.allocate_voice_slot(None);
        self.voices[idx] = PianoVoice {
            active: true,
            sustained: false,
            sostenuto_held: false,
            releasing: false,
            soft_release: false,
            is_release_sample: false,
            note,
            last_velocity: velocity,
            freq,
            phase: 0.0,
            phase_detune: 0.0,
            amp,
            env: 1.0,
            gain: gain.clamp(0.0, 1.0),
            stroke_idx,
            serial: self.take_serial(),
            sample_pos: start_frame,
            sample_pos_detune: start_frame,
            sample_step,
            sample_step_detune: sample_step * detune_ratio,
            extra: false,
            firmware_pan: None,
            slew: slew_voice::SlewVoice::default(),
        };
    }

    fn spawn_release_sample(&mut self, note: u8, velocity: u8, amp: f32, gain: f32) {
        let effective_note =
            (i32::from(note) + i32::from(self.octave_shift.clamp(-2, 2)) * 12).clamp(0, 127) as u8;
        // D1107, under the two opt-ins that play the firmware key-up record: its level and stroke.
        let firmware = (self.firmware_key_up || self.firmware_slew)
            .then(|| {
                let snd = self.sound.as_ref()?;
                let model = snd.firmware_level.as_ref()?;
                let (record, q23) = model.key_up(effective_note, velocity, self.touch_curve())?;
                snd.strokes.get(usize::from(record))?;
                Some((usize::from(record), q23 as f32 / extra_voice::Q23_ONE))
            })
            .flatten();
        let Some((rel_idx, cents, st_sr, root, rel_start)) = self.sound.as_ref().and_then(|snd| {
            let (idx, c) = snd.select_stroke(effective_note, velocity, true)?;
            let idx = firmware.map_or(idx, |(record, _)| record);
            let st = snd.strokes.get(idx)?;
            Some((idx, c, st.sample_rate, st.root_key, st.start_frame as f64))
        }) else {
            return;
        };

        let semitones = (f32::from(effective_note) - f32::from(root))
            + (f32::from(cents) / 100.0)
            + self.master_tune_cents / 100.0;
        let pitch_ratio = 2.0f32.powf(semitones / 12.0);
        let step = (pitch_ratio as f64) * ((st_sr as f64) / (self.sample_rate as f64));
        let slot = self.allocate_voice_slot(None);
        let rel_scale = if self.effective_soft_release() {
            0.45
        } else {
            0.30
        };
        // Firmware slew voice released (a pedal-down note plays the legacy voice): the key-up record carries its own gain and decay (`F15`, `F17` of
        // the ARM note-off list, `docs/research/smp-slew.md` s6), not the engine constants.
        let slewed = self.firmware_slew
            && self
                .voices
                .iter()
                .any(|v| v.active && !v.is_release_sample && v.note == note && v.slew.is_active());
        // Firmware key-up ratio on the engine path: the record gain is `F15` where the note's is
        // `level` (both times 0.21875), so the key-up amplitude is `F15` in note-amplitude units.
        let rel_scale = if self.firmware_key_up && !slewed && amp > 1e-6 {
            match firmware {
                // The record level is absolute: not limited by the note's amplitude.
                Some((_, level)) => level / amp,
                None => (slew_voice::release_sample_level(velocity) / amp).min(8.0),
            }
        } else {
            rel_scale
        };
        let (rel_scale, rel_slew) = if slewed {
            (
                1.0,
                slew_voice::SlewVoice::start_release_sample(
                    firmware.map_or_else(
                        || slew_voice::release_sample_level(velocity),
                        |(_, level)| level,
                    ),
                    self.sample_rate,
                ),
            )
        } else {
            (rel_scale, slew_voice::SlewVoice::default())
        };
        self.voices[slot] = PianoVoice {
            active: true,
            sustained: false,
            sostenuto_held: false,
            releasing: true,
            soft_release: self.effective_soft_release(),
            is_release_sample: true,
            note,
            last_velocity: velocity,
            freq: 0.0,
            phase: 0.0,
            phase_detune: 0.0,
            amp: amp * rel_scale,
            env: 1.0,
            gain,
            stroke_idx: Some(rel_idx),
            serial: self.take_serial(),
            sample_pos: rel_start,
            sample_pos_detune: rel_start,
            sample_step: step,
            sample_step_detune: step,
            extra: false,
            firmware_pan: None,
            slew: rel_slew,
        };
    }

    pub fn note_off(&mut self, note: u8) {
        let note_idx = (note as usize).min(127);
        self.undamped_keys[note_idx] = false;
        let mut release_trigger = None;
        let soft_release = self.effective_soft_release();
        for v in &mut self.voices {
            if v.active && !v.is_release_sample && v.note == note {
                if self.damper_pedal_down {
                    v.sustained = true;
                } else if v.sostenuto_held {
                    // Sostenuto holds the note until CC66 lifts.
                } else if !v.releasing {
                    v.releasing = true;
                    v.soft_release = soft_release || self.damper_half;
                    if !v.extra {
                        release_trigger = Some((v.last_velocity, v.amp, v.gain));
                    }
                }
            }
        }
        if let Some((vel, amp, gain)) = release_trigger {
            self.spawn_release_sample(note, vel, amp, gain);
        }
    }

    /// Updates Damper (`CC64`) sustain pedal state and velocity-sensitive pedal noise.
    pub fn set_damper_pedal(&mut self, down: bool, velocity: u8) {
        if down == self.damper_pedal_down {
            return;
        }
        self.damper_pedal_down = down;
        if self.pedal_noise_enabled {
            let v_norm = f32::from(velocity.max(24)) / 127.0;
            if down {
                self.pedal_noise_env = v_norm * 0.14;
                self.pedal_brush_env = v_norm * 0.08;
                self.pedal_cutoff_hz = 140.0;
            } else {
                self.pedal_noise_env = v_norm * 0.16;
                self.pedal_brush_env = 0.0;
                self.pedal_cutoff_hz = 95.0;
            }
        }
        if !down {
            let mut released_notes: [(u8, u8, f32, f32); MAX_PIANO_VOICES] =
                [(0, 0, 0.0, 0.0); MAX_PIANO_VOICES];
            let mut rel_count = 0usize;
            let soft_release = self.effective_soft_release();
            for v in &mut self.voices {
                if v.sustained {
                    v.sustained = false;
                    if !v.sostenuto_held && !v.releasing {
                        v.releasing = true;
                        v.soft_release = soft_release;
                        if !v.extra {
                            pedal_restrike::push_key_up(
                                &mut released_notes,
                                &mut rel_count,
                                (v.note, v.last_velocity, v.amp, v.gain),
                                self.firmware_pedal_restrike,
                            );
                        }
                    }
                }
            }
            for &(note, vel, amp, gain) in &released_notes[..rel_count] {
                self.spawn_release_sample(note, vel, amp, gain);
            }
        }
    }

    /// Updates Sostenuto (`CC66`) pedal state, capturing active notes and triggering pedal noise.
    pub fn set_sostenuto_pedal(&mut self, down: bool, velocity: u8) {
        if down == self.sostenuto_pedal_down {
            return;
        }
        self.sostenuto_pedal_down = down;
        if self.pedal_noise_enabled {
            let v_norm = f32::from(velocity.max(24)) / 127.0;
            self.pedal_noise_env = self.pedal_noise_env.max(v_norm * 0.10);
            self.pedal_cutoff_hz = 120.0;
        }
        if down {
            for v in &mut self.voices {
                if v.active && !v.is_release_sample && !v.releasing {
                    v.sostenuto_held = true;
                }
            }
        } else {
            let mut released_notes: [(u8, u8, f32, f32); MAX_PIANO_VOICES] =
                [(0, 0, 0.0, 0.0); MAX_PIANO_VOICES];
            let mut rel_count = 0usize;
            let soft_release = self.effective_soft_release();
            for v in &mut self.voices {
                if v.sostenuto_held {
                    v.sostenuto_held = false;
                    let key_down = self.undamped_keys[(v.note as usize).min(127)];
                    if !key_down && !self.damper_pedal_down && !v.releasing {
                        v.releasing = true;
                        v.soft_release = soft_release;
                        if rel_count < MAX_PIANO_VOICES {
                            released_notes[rel_count] = (v.note, v.last_velocity, v.amp, v.gain);
                            rel_count += 1;
                        }
                    }
                }
            }
            for &(note, vel, amp, gain) in &released_notes[..rel_count] {
                self.spawn_release_sample(note, vel, amp, gain);
            }
        }
    }

    /// Updates Soft / Una Corda (`CC67`) pedal state and hammer-rail shift pedal noise.
    pub fn set_soft_pedal(&mut self, down: bool, velocity: u8) {
        if down == self.soft_pedal_down {
            return;
        }
        self.soft_pedal_down = down;
        if self.pedal_noise_enabled {
            let v_norm = f32::from(velocity.max(24)) / 127.0;
            self.pedal_noise_env = self.pedal_noise_env.max(v_norm * 0.085);
            self.pedal_cutoff_hz = 160.0;
        }
    }

    #[inline]
    fn sample_pcm_at(pcm: &[f32], pos: f64) -> Option<f32> {
        let len = pcm.len();
        if len == 0 || pos < 0.0 {
            return None;
        }
        let idx1 = pos as usize;
        if idx1 >= len {
            return None;
        }
        if idx1 + 1 >= len {
            return Some(pcm[idx1]);
        }
        let frac = (pos - idx1 as f64) as f32;
        let p0 = pcm[idx1.saturating_sub(1)];
        let p1 = pcm[idx1];
        let p2 = pcm[idx1 + 1];
        let p3 = pcm[(idx1 + 2).min(len - 1)];
        let t2 = frac * frac;
        let t3 = t2 * frac;
        Some(
            0.5 * ((2.0 * p1)
                + (-p0 + p2) * frac
                + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3),
        )
    }

    #[inline]
    fn sample_stroke_stereo_at(
        stroke: &LoadedPianoStroke,
        pos: &mut f64,
        step: f64,
        interp: SampleInterp,
        kernel: &SmpKernel,
        fade_tail: bool,
        edges: bool,
    ) -> Option<(f32, f32)> {
        let p = *pos;
        let history = stroke.hw_history.filter(|_| edges);
        let loop_points = stroke.loop_start.zip(stroke.loop_end);
        let at = |pcm: &[f32], ch: usize| {
            let integer = interp == SampleInterp::SmpQ31Hw && stroke.integer_pcm;
            match history {
                _ if interp == SampleInterp::Cubic => Self::sample_pcm_at(pcm, p),
                Some(h) if !pcm.is_empty() => stream_edge::HwStream {
                    pcm,
                    history: h[ch],
                    loop_points,
                }
                .interpolate(kernel, p, integer),
                _ if integer => kernel.interpolate_hw(pcm, p),
                _ => kernel.interpolate(pcm, p),
            }
        };
        // SFZ `volume` is a property of the stroke played, not of the note's excitation, so a
        // key-up voice gets its own stroke's gain and not the attack's (`1.0` for non-SFZ strokes).
        let sg = stroke.gain;
        let l = at(&stroke.pcm, 0)? * sg;
        let r = stroke
            .pcm_right
            .as_deref()
            .and_then(|pcm| at(pcm, 1))
            .map_or(l, |r| r * sg);
        *pos = p + step;
        if let (Some(ls), Some(le)) = (stroke.loop_start, stroke.loop_end) {
            // Firmware loop (issue #640): wrap by the loop length at the loop end, never end.
            *pos = sample_loop::wrap(*pos, ls, le);
        } else if fade_tail {
            // A stroke without loop ends at its last frame: fade it out instead of cutting it.
            let g = tail_fade::tail_gain(p, stroke.pcm.len(), stroke.sample_rate);
            return Some((l * g, r * g));
        }
        Some((l, r))
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        ((x as i32) as f32) * (1.0 / i32::MAX as f32)
    }

    fn process_timbre(&mut self, sum_l: f32, sum_r: f32, inv_fs: f32) -> [f32; 2] {
        if self.firmware_timbre_mode().is_some() {
            return [sum_l, sum_r];
        }
        let mono = 0.5 * (sum_l + sum_r);
        let lp_hz = match self.timbre {
            PianoTimbre::Soft => 1800.0,
            PianoTimbre::Bright => 2500.0,
            _ => 3800.0,
        };
        let lp_a = (TAU * lp_hz * inv_fs).clamp(0.02, 0.75);
        self.timbre_lp += lp_a * (mono - self.timbre_lp);
        let high = mono - self.timbre_lp;

        // Low-warmth shelf (120 Hz) for Dyno preamps
        let low_a = (TAU * 120.0 * inv_fs).clamp(0.005, 0.25);
        self.timbre_low_lp += low_a * (mono - self.timbre_low_lp);

        // Resonant midrange presence bell (1.2 kHz for Mid, 800 Hz scoop for Dyno2). On the
        // Electric type SOFT/MID/BRIGHT are tailored (manual p.26): the bell sits in the upper
        // mid-range (ASSUMED 2.2 kHz: tine "bell"/presence band; confirm by a sweep of the
        // hardware TIMBRE steps on an EP model).
        let electric = self.category == PianoCategory::Electric;
        let bell_hz = if self.timbre == PianoTimbre::Dyno2 {
            800.0
        } else if electric {
            2200.0
        } else {
            1200.0
        };
        let w = (TAU * bell_hz * inv_fs).clamp(0.01, 0.45);
        self.timbre_bp_state[0] +=
            w * (mono - self.timbre_bp_state[0] - 0.65 * self.timbre_bp_state[1]);
        self.timbre_bp_state[1] += w * self.timbre_bp_state[0];
        let mid_bell = self.timbre_bp_state[0];

        let delta = match self.timbre {
            PianoTimbre::Off => 0.0,
            // Electric SOFT: less treble and bell, ASSUMED gains (manual p.26 wording only).
            PianoTimbre::Soft if electric => -0.55 * high - 0.30 * mid_bell,
            // Electric MID: upper-mid presence boost, ASSUMED gain.
            PianoTimbre::Mid if electric => 0.60 * mid_bell,
            // Electric BRIGHT: presence plus treble, ASSUMED gains.
            PianoTimbre::Bright if electric => 0.50 * mid_bell + 0.65 * high,
            PianoTimbre::Soft => -0.50 * high,
            PianoTimbre::Mid => 0.50 * mid_bell,
            PianoTimbre::Bright => 0.65 * high,
            PianoTimbre::Dyno1 => 0.42 * self.timbre_low_lp + 0.75 * high,
            PianoTimbre::Dyno2 => 0.45 * self.timbre_low_lp - 0.35 * mid_bell + 0.90 * high,
        };
        [sum_l + delta, sum_r + delta]
    }

    /// Sets the pitch stick bend in cents (non-finite counts as 0); voices follow it live.
    pub fn set_bend_cents(&mut self, cents: f32) {
        let cents = if cents.is_finite() { cents } else { 0.0 };
        self.bend_cents = cents;
        self.bend_ratio = if cents == 0.0 {
            1.0
        } else {
            (f64::from(cents) / 1200.0).exp2()
        };
    }

    /// The pitch stick bend in cents.
    pub fn bend_cents(&self) -> f32 {
        self.bend_cents
    }

    pub fn render_frame(&mut self) -> [f32; 2] {
        let inv_fs = 1.0 / self.sample_rate;
        let bend = self.bend_ratio;
        let bend32 = bend as f32;
        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        let unison_on = self.unison > 0;
        let unison_detune_ratio = match self.unison {
            1 => 2.0f32.powf(3.5 / 1200.0),
            2 => 2.0f32.powf(7.0 / 1200.0),
            3 => 2.0f32.powf(11.5 / 1200.0),
            _ => 1.0,
        };

        let smp_gain_unit = self.smp_gain_unit();
        let mut dec_release_sample: Option<f32> = None;
        let key_up_tau = if self.firmware_key_up {
            slew_voice::key_up_decay_tau_s()
        } else {
            1.15
        };
        let mut dec_soft: Option<f32> = None;
        let mut dec_hard: Option<f32> = None;
        let mut dec_sustain: Option<f32> = None;
        let mut dec_loop: Option<(f32, f32)> = None;
        for v in &mut self.voices {
            if !v.active {
                continue;
            }
            let (sig_l, sig_r) = if let (Some(snd), Some(s_idx)) = (&self.sound, v.stroke_idx) {
                if let Some(stroke) = snd.strokes.get(s_idx) {
                    if let Some((ml, mr)) = Self::sample_stroke_stereo_at(
                        stroke,
                        &mut v.sample_pos,
                        v.sample_step * bend,
                        self.sample_interp,
                        self.kernel,
                        !v.is_release_sample,
                        self.firmware_stream_edges,
                    ) {
                        if unison_on && !v.is_release_sample && v.firmware_pan.is_none() {
                            let (dl, dr) = Self::sample_stroke_stereo_at(
                                stroke,
                                &mut v.sample_pos_detune,
                                v.sample_step_detune * bend,
                                self.sample_interp,
                                self.kernel,
                                true,
                                self.firmware_stream_edges,
                            )
                            .unwrap_or((ml, mr));
                            (0.75 * ml + 0.25 * dl, 0.25 * mr + 0.75 * dr)
                        } else {
                            (ml, mr)
                        }
                    } else {
                        v.active = false;
                        (0.0, 0.0)
                    }
                } else {
                    let p = v.phase;
                    v.phase = wrap_pos(p + TAU * v.freq * bend32 * inv_fs, TAU);
                    let m = p.sin()
                        + 0.45 * v.amp * (2.0 * p).sin()
                        + 0.20 * v.amp * v.amp * (3.0 * p).sin();
                    (m, m)
                }
            } else {
                // Harmonic piano wave model (fundamental + 2nd + 3rd partials with velocity brightness)
                let p = v.phase;
                v.phase = wrap_pos(p + TAU * v.freq * bend32 * inv_fs, TAU);
                let m = p.sin()
                    + 0.45 * v.amp * (2.0 * p).sin()
                    + 0.20 * v.amp * v.amp * (3.0 * p).sin();
                if unison_on && !v.is_release_sample {
                    let pd = v.phase_detune;
                    v.phase_detune = wrap_pos(
                        pd + TAU * v.freq * bend32 * unison_detune_ratio * inv_fs,
                        TAU,
                    );
                    let d = pd.sin() + 0.45 * v.amp * (2.0 * pd).sin();
                    (0.75 * m + 0.25 * d, 0.25 * m + 0.75 * d)
                } else {
                    (m, m)
                }
            };

            // In the sustain loop the firmware slew rate is the steeper `F+6` (issue #640).
            let loop_x = match (&self.sound, v.stroke_idx) {
                (Some(snd), Some(i)) if !v.is_release_sample => {
                    sample_loop::voice_rate_x(snd.strokes.get(i), v.sample_pos)
                }
                _ => 0.0,
            };
            if loop_x > 0.0 {
                // The slew path loads the rate word from `F+6` in the loop (replacing `F+7`).
                v.slew.set_rate(1.0 - loop_x);
            }

            let sample_scale = if self.smp_ring_scale && v.stroke_idx.is_some() {
                downstream::SMP_RING_SAMPLE_SCALE
            } else {
                downstream::voice_scale(
                    v.stroke_idx.is_some(),
                    self.firmware_bus_scale,
                    self.receiver_chain_scale,
                )
            };
            // Exactly 1.0 by default; see `piano/smp_unit.rs`.
            let smp_voice = v.stroke_idx.is_some()
                && self
                    .sound
                    .as_ref()
                    .is_some_and(|s| s.firmware_level.is_some());
            let unit = smp_unit::voice_gain_factor(smp_gain_unit, smp_voice, v.slew.is_active());
            let voice_gain = v.amp * v.env * v.gain * sample_scale * unit;
            let (slew_l, slew_r) = if v.slew.is_active() {
                if v.releasing {
                    v.slew.release();
                }
                v.slew.tick()
            } else {
                (1.0, 1.0)
            };
            let [pan_l, pan_r] = v.firmware_pan.unwrap_or([1.0; 2]);
            sum_l += sig_l * voice_gain * slew_l * pan_l;
            sum_r += sig_r * voice_gain * slew_r * pan_r;

            // The decay factors depend on the sample rate only; each is evaluated at most once
            // per frame, on first use (the same `exp` of the same argument, so bit-identical).
            if v.slew.is_active() {
                // The slew is the whole envelope; the voice ends when the release has faded out.
                if v.slew.is_done() {
                    v.active = false;
                    v.releasing = false;
                    v.sostenuto_held = false;
                }
                continue;
            }
            if v.is_release_sample {
                v.env *= *dec_release_sample.get_or_insert_with(|| (-inv_fs / key_up_tau).exp());
            } else if v.releasing {
                if v.soft_release {
                    v.env *= *dec_soft.get_or_insert_with(|| (-inv_fs / 0.180).exp());
                } else {
                    v.env *= *dec_hard.get_or_insert_with(|| (-inv_fs / 0.080).exp());
                }
            } else if v.stroke_idx.is_none() {
                v.env *= *dec_sustain.get_or_insert_with(|| (-inv_fs / 1.8).exp());
            } else if loop_x > 0.0 {
                let (x, f) = *dec_loop.filter(|c| c.0 == loop_x).get_or_insert_with(|| {
                    (loop_x, sample_loop::frame_factor(loop_x, self.sample_rate))
                });
                dec_loop = Some((x, f));
                v.env *= f;
            }
            if v.env < 1e-4 {
                v.active = false;
                v.releasing = false;
                v.sostenuto_held = false;
            }
        }

        // Dynamic pedal thump + felt brush transient (CC64/CC66/CC67) without FM pitch chirp
        let mut brush_excite = 0.0f32;
        if self.pedal_noise_env > 1e-5 || self.pedal_brush_env > 1e-5 {
            let noise = self.next_noise();
            let raw_thump = self.pedal_noise_env * (0.55 + 0.45 * noise) * 0.30
                + noise * self.pedal_brush_env * 0.25;
            let lp_a = (TAU * self.pedal_cutoff_hz * inv_fs).clamp(0.005, 0.35);
            self.pedal_lp_state += lp_a * (raw_thump - self.pedal_lp_state);
            sum_l += self.pedal_lp_state * self.pedal_noise_gain;
            sum_r += self.pedal_lp_state * self.pedal_noise_gain;
            brush_excite = self.pedal_brush_env * 0.18 * noise;
            self.pedal_noise_env *= (-inv_fs / 0.045).exp();
            self.pedal_brush_env *= (-inv_fs / 0.030).exp();
        }

        // Timbre spectral contour (Soft, Mid, Bright, Dyno1, Dyno2)
        let [mut shaped_l, mut shaped_r] = self.process_timbre(sum_l, sum_r, inv_fs);

        // Una Corda subtle hammer warmth when soft_pedal_down is active
        if self.soft_pedal_down {
            shaped_l *= 0.90;
            shaped_r *= 0.90;
        }

        // Dynamic Range Compression (`DYN COMP` 1, 2, 3)
        if self.effective_dyn_comp() > 0 {
            let peak = shaped_l.abs().max(shaped_r.abs());
            let atk_tau = 0.004;
            let rel_tau = 0.090;
            let coeff = if peak > self.dyn_comp_env {
                (inv_fs / atk_tau).min(1.0)
            } else {
                (inv_fs / rel_tau).min(1.0)
            };
            self.dyn_comp_env += coeff * (peak - self.dyn_comp_env);
            let amt = f32::from(self.dyn_comp.min(3)) / 3.0;
            // Make-up gain on both sides of the threshold: a step there switches the level
            // at audio rate and crackles (#1204).
            let over = (self.dyn_comp_env - 0.12).max(0.0);
            let comp_gain = (1.0 + 0.35 * amt) / (1.0 + amt * 2.8 * over);
            shaped_l *= comp_gain;
            shaped_r *= comp_gain;
        }

        // Sympathetic string resonance: fires across all 12 harp strings when damper pedal is down,
        // or across matching undamped pitch classes when keys are silently held.
        let shaped_mono = 0.5 * (shaped_l + shaped_r) + brush_excite;
        let mut res_l = 0.0f32;
        let mut res_r = 0.0f32;
        if self.effective_string_res() {
            if self.damper_pedal_down {
                for (i, r) in self.resonators.iter_mut().enumerate() {
                    let y = r.process(shaped_mono * 0.0045);
                    if i % 2 == 0 {
                        res_l += y * 0.72;
                        res_r += y * 0.28;
                    } else {
                        res_l += y * 0.28;
                        res_r += y * 0.72;
                    }
                }
            } else {
                for (i, r) in self.resonators.iter_mut().enumerate() {
                    let midi_note = 24 + i * 7;
                    let pc = midi_note % 12;
                    let held = (24..108).step_by(12).any(|oct_base| {
                        let k = oct_base + pc;
                        k < 128 && self.undamped_keys[k]
                    });
                    if held {
                        let y = r.process(shaped_mono * 0.009);
                        if i % 2 == 0 {
                            res_l += y * 0.72;
                            res_r += y * 0.28;
                        } else {
                            res_l += y * 0.28;
                            res_r += y * 0.72;
                        }
                    }
                }
            }
        }

        [
            shaped_l + res_l * self.string_res_gain,
            shaped_r + res_r * self.string_res_gain,
        ]
    }
}

#[cfg(test)]
mod dyn_comp_tests {
    use super::*;
    use std::sync::Arc;

    /// Issue #1204: the compressor gain must move smoothly, or a signal around its threshold
    /// is amplitude-switched at audio rate (crackle).
    #[test]
    fn dyn_comp_gain_has_no_steps() {
        let pcm: Vec<f32> = (0..48_000)
            .map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin() * 0.8)
            .collect();
        let sound = Arc::new(NpnoSound::new_synthetic("sine", 57, &pcm, 48_000.0));
        for dyn_comp in 1..=3 {
            let render = |dc: u8| -> Vec<f32> {
                let mut piano = PianoLayer::new(48_000.0);
                piano.set_sound(Some(sound.clone()));
                piano.string_resonance_enabled = false;
                piano.dyn_comp = dc;
                piano.note_on(57, 127);
                (0..24_000).map(|_| piano.render_frame()[0]).collect()
            };
            let ratios: Vec<f32> = render(0)
                .iter()
                .zip(render(dyn_comp))
                .filter(|(dry, _)| dry.abs() > 0.02)
                .map(|(dry, wet)| wet / dry)
                .collect();
            let step = ratios
                .windows(2)
                .map(|w| (w[1] / w[0] - 1.0).abs())
                .fold(0.0, f32::max);
            assert!(step < 0.02, "dyn_comp {dyn_comp}: gain step {step}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn build_test_wav_i16(sample_rate: u32, freq_hz: f32, frames: usize) -> Vec<u8> {
        let data_bytes = (frames * 2) as u32;
        let riff_size = 36 + data_bytes;
        let mut out = Vec::with_capacity(44 + frames * 2);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
        out.extend_from_slice(&2u16.to_le_bytes()); // block align
        out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..frames {
            let s = ((i as f32 / sample_rate as f32) * freq_hz * TAU).sin() * 0.7;
            let q = (s * 32767.0).round() as i16;
            out.extend_from_slice(&q.to_le_bytes());
        }
        out
    }

    /// Firmware level law is the default for `.npno` sounds with a level model; the voice
    /// amplitude is the firmware gain, `false` restores the touch curve, and sounds without a
    /// model (synthetic, SFZ) always use the legacy path.
    #[test]
    fn firmware_velocity_level_is_the_default_for_npno_sounds_only() {
        let image = npno_level::test_image(60, &[(0, 66, 0), (0, 56, 16), (0, 36, 46)], 40);
        let model = Arc::new(npno_level::NpnoLevel::parse(&image).unwrap());
        let mut sound = NpnoSound::new_synthetic("fw", 60, &[0.1; 64], 48_000.0);
        let stroke = sound.strokes[0].clone();
        sound.strokes = vec![stroke; 3];
        sound.firmware_level = Some(model.clone());
        let sound = Arc::new(sound);

        let mut fw = PianoLayer::new(48_000.0);
        fw.set_sound(Some(sound.clone()));
        assert!(fw.firmware_velocity_level, "default is on");
        fw.note_on(60, 40);
        let want = model.main_voice_q23(60, 40).unwrap() as f32 / 8_388_608.0;
        assert!(
            (fw.voices[0].amp - want).abs() < 1e-6,
            "{} vs {want}",
            fw.voices[0].amp
        );
        assert!(fw.voices[0].amp < 1.0);
        fw.note_on(61, 40);
        let fallback = fw
            .voices
            .iter()
            .filter(|v| v.active && v.note == 61)
            .map(|v| v.amp)
            .next()
            .unwrap();
        assert!(
            (fallback - fw.touch.map_velocity(40)).abs() < 0.3,
            "unmapped note falls back"
        );

        let mut legacy = PianoLayer::new(48_000.0);
        legacy.set_sound(Some(sound));
        legacy.firmware_velocity_level = false;
        legacy.note_on(60, 40);
        assert!((legacy.voices[0].amp - legacy.touch.map_velocity(40)).abs() < 1e-6);

        let mut synthetic = PianoLayer::new(48_000.0);
        synthetic.note_on(60, 40);
        assert!((synthetic.voices[0].amp - synthetic.touch.map_velocity(40)).abs() < 1e-6);
    }

    #[test]
    fn test_velocity_touch_ordering() {
        let light = VelocityTouch::Light.map_velocity(64);
        let medium = VelocityTouch::Medium.map_velocity(64);
        let heavy = VelocityTouch::Heavy.map_velocity(64);
        assert!(heavy < medium && medium < light);
    }

    #[test]
    fn test_sfz_wav_multivelocity_and_release_loader() {
        let sfz = r#"
<group> lokey=c4 hikey=b4 pitch_keycenter=60
<region> sample=soft.wav lovel=1 hivel=63
<region> sample=loud.wav lovel=64 hivel=127
<region> sample=rel.wav trigger=release lovel=1 hivel=127
"#;
        let wav_soft = build_test_wav_i16(48_000, 261.63, 4096);
        let wav_loud = build_test_wav_i16(48_000, 523.25, 4096);
        let wav_rel = build_test_wav_i16(48_000, 180.0, 2048);

        let sound = Arc::new(
            NpnoSound::from_sfz_str("Test SFZ Piano", sfz, |name| match name {
                "soft.wav" => Ok(wav_soft.clone()),
                "loud.wav" => Ok(wav_loud.clone()),
                "rel.wav" => Ok(wav_rel.clone()),
                other => Err(format!("missing fixture {other}")),
            })
            .expect("SFZ parses cleanly"),
        );

        assert_eq!(sound.strokes.len(), 3);
        let (soft_idx, _) = sound.select_stroke(60, 40, false).unwrap();
        let (loud_idx, _) = sound.select_stroke(60, 110, false).unwrap();
        let (rel_idx, _) = sound.select_stroke(60, 110, true).unwrap();
        assert_ne!(soft_idx, loud_idx);
        assert_ne!(loud_idx, rel_idx);

        let mut piano = PianoLayer::new(48_000.0);
        piano.set_sound(Some(sound));
        piano.note_on(60, 110);
        assert_eq!(piano.voices[0].stroke_idx, Some(loud_idx));
        piano.note_off(60);
        // Key-off release sample voice is spawned cleanly in pre-allocated voice pool
        assert!(piano
            .voices
            .iter()
            .any(|v| v.active && v.is_release_sample && v.stroke_idx == Some(rel_idx)));
    }

    #[test]
    fn test_firmware_key_up_ratio_and_decay_are_opt_in() {
        let sfz = "<group> lokey=c4 hikey=b4 pitch_keycenter=60
<region> sample=n.wav
<region> sample=r.wav trigger=release
";
        let wav = build_test_wav_i16(48_000, 261.63, 16_384);
        let sound = Arc::new(
            NpnoSound::from_sfz_str("Key Up", sfz, |_| Ok(wav.clone())).expect("SFZ parses"),
        );
        let amp_of = |fw: bool| {
            let mut piano = PianoLayer::new(48_000.0);
            piano.firmware_key_up = fw;
            piano.set_sound(Some(sound.clone()));
            piano.note_on(60, 100);
            let note_amp = piano.voices[0].amp;
            piano.note_off(60);
            let v = piano
                .voices
                .iter()
                .find(|v| v.is_release_sample)
                .expect("key-up voice");
            (note_amp, v.amp)
        };
        let (note, default) = amp_of(false);
        assert!(
            (default - 0.30 * note).abs() < 1e-6,
            "default {default} note {note}"
        );
        let (note, fw) = amp_of(true);
        let want = slew_voice::release_sample_level(100).min(8.0 * note);
        assert!(
            (fw - want).abs() < 1e-5,
            "fw {fw} want {want} (note {note})"
        );
        // Decay constant: 0.2426 s per e-fold at 48 kHz in the opt-in path.
        let mut piano = PianoLayer::new(48_000.0);
        piano.firmware_key_up = true;
        piano.set_sound(Some(sound));
        piano.note_on(60, 100);
        piano.note_off(60);
        for _ in 0..4800 {
            piano.render_frame();
        }
        let env = piano
            .voices
            .iter()
            .find(|v| v.is_release_sample)
            .map_or(0.0, |v| v.env);
        let want_env = (-0.1f32 / slew_voice::key_up_decay_tau_s()).exp();
        assert!((env - want_env).abs() < 0.01, "env {env} want {want_env}");
    }

    #[test]
    fn test_sostenuto_soft_pedal_noise_unison_and_dyn_comp() {
        // 1. Sostenuto holds notes active at pedal-down, not notes pressed afterward
        let mut piano = PianoLayer::new(48_000.0);
        piano.pedal_noise_enabled = true;
        piano.note_on(60, 100);
        piano.set_sostenuto_pedal(true, 110);
        assert!(piano.pedal_noise_env > 0.05);
        piano.note_on(64, 100);
        piano.note_off(60);
        piano.note_off(64);
        assert!(!piano.voice_excitation_for_test(60).unwrap().2); // sustained by CC66
        assert!(piano.voice_excitation_for_test(64).unwrap().2); // releasing normally
        piano.set_sostenuto_pedal(false, 80);
        assert!(piano.voice_excitation_for_test(60).unwrap().2);

        // 2. Soft pedal (CC67) reduces strike amplitude and triggers pedal noise
        let mut soft = PianoLayer::new(48_000.0);
        soft.set_soft_pedal(true, 90);
        assert!(soft.pedal_noise_env > 0.04);
        soft.note_on(60, 100);
        let soft_amp = soft.voice_excitation_for_test(60).unwrap().0;
        let mut normal = PianoLayer::new(48_000.0);
        normal.note_on(60, 100);
        let normal_amp = normal.voice_excitation_for_test(60).unwrap().0;
        assert!(soft_amp < normal_amp);

        // 3. Unison stereo hammer detune creates stereo difference L != R even without string res
        let mut uni = PianoLayer::new(48_000.0);
        uni.string_resonance_enabled = false;
        uni.unison = 3;
        uni.note_on(60, 110);
        let mut lr_diff = 0.0f32;
        for _ in 0..512 {
            let [l, r] = uni.render_frame();
            lr_diff += (l - r).abs();
        }
        assert!(lr_diff > 0.01, "piano unison must create stereo width");

        // 4. DYN COMP raises quiet note strike level relative to uncompressed
        let mut comp = PianoLayer::new(48_000.0);
        comp.dyn_comp = 3;
        comp.note_on(60, 32);
        let comp_amp = comp.voice_excitation_for_test(60).unwrap().0;
        let mut raw = PianoLayer::new(48_000.0);
        raw.note_on(60, 32);
        let raw_amp = raw.voice_excitation_for_test(60).unwrap().0;
        assert!(comp_amp > raw_amp * 1.4);
    }

    #[test]
    fn firmware_dyn_comp_leaves_amplitude_and_output_as_dyn_comp_off() {
        let render = |dyn_comp: u8, firmware: bool| {
            let mut p = PianoLayer::new(48_000.0);
            p.string_resonance_enabled = false;
            p.dyn_comp = dyn_comp;
            p.firmware_dyn_comp = firmware;
            p.note_on(60, 32);
            let amp = p.voice_excitation_for_test(60).unwrap().0;
            let out: Vec<[f32; 2]> = (0..2048).map(|_| p.render_frame()).collect();
            (amp, out)
        };
        assert_ne!(render(3, false), render(0, false));
        assert_eq!(render(3, true), render(0, false));
    }

    #[test]
    fn test_piano_string_resonance_and_sustain_pedal() {
        let mut piano = PianoLayer::new(48_000.0);
        piano.set_damper_pedal(true, 100);
        piano.note_on(60, 110);
        piano.note_off(60);
        // Voice stays sustained while damper pedal is down
        let mut energy = 0.0f32;
        for _ in 0..256 {
            let [l, r] = piano.render_frame();
            assert!(l.is_finite() && r.is_finite());
            energy += l * l + r * r;
        }
        assert!(energy > 0.005);

        piano.set_damper_pedal(false, 64);
        // Releasing pedal triggers smooth felt damper decay; active during decay
        assert!(piano.voices.iter().any(|v| v.active && v.releasing));

        // After decay period (~0.8s = 40,000 samples at 48kHz), all voices have decayed
        for _ in 0..50_000 {
            piano.render_frame();
        }
        assert!(piano.voices.iter().all(|v| !v.active));
    }

    #[test]
    fn note_off_starts_release_instead_of_cutting_voice() {
        let mut piano = PianoLayer::new(48_000.0);
        piano.note_on(60, 100);
        piano.note_off(60);
        assert!(piano.voices.iter().any(|v| v.active && v.releasing));
        for _ in 0..50_000 {
            piano.render_frame();
        }
        assert!(piano.voices.iter().all(|v| !v.active));
    }

    #[test]
    fn test_piano_exponential_damping_and_soft_release() {
        let mut piano_normal = PianoLayer::new(48_000.0);
        piano_normal.soft_release = false;
        piano_normal.note_on(60, 100);
        piano_normal.note_off(60);

        let mut piano_soft = PianoLayer::new(48_000.0);
        piano_soft.soft_release = true;
        piano_soft.note_on(60, 100);
        piano_soft.note_off(60);

        // Render 2000 samples (~42ms)
        for _ in 0..2000 {
            piano_normal.render_frame();
            piano_soft.render_frame();
        }

        let env_normal = piano_normal.voices[0].env;
        let env_soft = piano_soft.voices[0].env;

        // Soft release felt descends gentler, preserving more string energy
        assert!(env_soft > env_normal);
        assert!(env_normal > 0.0);
        assert!(piano_normal.voices[0].releasing);
        assert!(piano_soft.voices[0].releasing);
    }

    #[test]
    fn test_npno_multisample_stroke_playback_and_pitch_transposition() {
        let mut piano = PianoLayer::new(48_000.0);
        // Generate a 1-second 440 Hz test tone at root key 69 (A4)
        let sample_rate = 48_000.0;
        let mut pcm = vec![0.0f32; 48_000];
        for (i, sample) in pcm.iter_mut().enumerate() {
            let t = i as f32 / sample_rate;
            *sample = (t * 440.0 * TAU).sin();
        }

        let sound = Arc::new(NpnoSound::new_synthetic(
            "Test Grand",
            69,
            &pcm,
            sample_rate,
        ));
        piano.set_sound(Some(sound));

        // Note 69 (A4, matching root key) -> pitch_ratio = 1.0
        piano.note_on(69, 100);
        let v0 = piano.voices[0];
        assert_eq!(v0.stroke_idx, Some(0));
        assert!((v0.sample_step - 1.0).abs() < 1e-5);

        // Note 81 (A5, +12 semitones = 1 octave up) -> pitch_ratio = 2.0
        piano.note_on(81, 100);
        let v1 = piano.voices[1];
        assert_eq!(v1.stroke_idx, Some(0));
        assert!((v1.sample_step - 2.0).abs() < 1e-4);

        // Note 57 (A3, -12 semitones = 1 octave down) -> pitch_ratio = 0.5
        piano.note_on(57, 100);
        let v2 = piano.voices[2];
        assert_eq!(v2.stroke_idx, Some(0));
        assert!((v2.sample_step - 0.5).abs() < 1e-4);

        // Render frames and verify linear interpolation and energy
        let mut energy = 0.0f32;
        for _ in 0..512 {
            let [l, r] = piano.render_frame();
            assert!(l.is_finite() && r.is_finite());
            energy += l * l + r * r;
        }
        assert!(energy > 0.01);
    }

    /// Issue #1217: with the pedal down every voice ties, so the oldest note must be the one
    /// given up, not the one just played.
    #[test]
    fn a_full_pool_steals_the_oldest_voice_first() {
        let mut piano = PianoLayer::new(48_000.0);
        piano.set_damper_pedal(true, 100);
        let first = 20u8;
        let cap = MAX_PIANO_VOICES as u8;
        for note in first..first + cap + 3 {
            piano.note_on(note, 100);
            piano.note_off(note);
        }
        let mut held: Vec<u8> = piano
            .voices
            .iter()
            .filter(|v| v.active)
            .map(|v| v.note)
            .collect();
        held.sort_unstable();
        assert_eq!(held, (first + 3..first + cap + 3).collect::<Vec<_>>());
    }

    #[test]
    fn test_piano_voice_stealing_priority() {
        let mut piano = PianoLayer::new(48_000.0);

        // Fill all MAX_PIANO_VOICES polyphonic voices with active notes
        for note in 20..(20 + MAX_PIANO_VOICES as u8) {
            piano.note_on(note, 90);
        }
        assert!(piano.voices.iter().all(|v| v.active));

        // Release note 45 so it enters releasing state
        piano.note_off(45);
        let idx_releasing = piano.voices.iter().position(|v| v.note == 45).unwrap();
        assert!(piano.voices[idx_releasing].releasing);

        // Advance 200 samples so releasing envelope drops
        for _ in 0..200 {
            piano.render_frame();
        }

        // Trigger note 95 (exceeding MAX_PIANO_VOICES)
        piano.note_on(95, 100);

        // The voice allocator must steal the decaying releasing voice (note 45)
        assert_eq!(piano.voices[idx_releasing].note, 95);
        assert!(!piano.voices[idx_releasing].releasing);
    }

    #[test]
    fn test_npno_sound_from_bytes_loads_stereo_velocity_layers_and_renders() {
        let mut raw = vec![0u8; 0x1800];
        raw[0..4].copy_from_slice(b"CBIN");
        raw[4..8].copy_from_slice(&1u32.to_le_bytes());
        raw[8..12].copy_from_slice(b"npno");
        raw[0x2C..0x30].copy_from_slice(b"CNSP");
        raw[0x48..0x55].copy_from_slice(b"White Grand\0\0");
        raw[0x00B8..0x0138].fill(60);
        raw[0x064A..0x064C].copy_from_slice(&2u16.to_be_bytes());
        raw[0x064C..0x064E].copy_from_slice(&2u16.to_be_bytes());
        raw[0x064E + 60 * 2..0x064E + 60 * 2 + 2].copy_from_slice(&2u16.to_be_bytes());

        // Page 0 at 0x0900 (soft layer): order 0, nbits 16 -> [L=+400, R=-400] * nf
        let p0_off = 0x0900usize;
        let p1_off = p0_off + 2044;
        raw.resize(p1_off + 2044, 0);
        raw[p0_off + 1] = 15; // order=0, Wait: b1&0xF=16? Max nbits=14 fits in 0x0F -> use 8!
        raw[p0_off + 1] = 8;
        for w in (0..2042).step_by(2) {
            // Two signed 8-bit residuals packed LSB-first per u16 BE: low=+20 (0x14), high=-20 (0xEC)
            raw[p0_off + 2 + w..p0_off + 4 + w].copy_from_slice(&0xEC14u16.to_be_bytes());
        }
        // Page 1 at p1_off (loud layer): L=+80 (0x50), R=-80 (0xB0)
        raw[p1_off + 1] = 8;
        for w in (0..2042).step_by(2) {
            raw[p1_off + 2 + w..p1_off + 4 + w].copy_from_slice(&0xB050u16.to_be_bytes());
        }

        // Note `.npno` encodes softness attenuation (`0 = fff` loudest, `80 = pp` softest):
        // so p0 (+20 soft) carries att=80 and p1 (+80 loud) carries att=0.
        for (k, (off, att)) in [(p0_off, 80u16), (p1_off, 0u16)].into_iter().enumerate() {
            let rec_off =
                crate::cbin::NPNO_STROKE_TABLE_OFFSET + k * crate::cbin::NPNO_STROKE_RECORD_SIZE;
            raw[rec_off + 8..rec_off + 12].copy_from_slice(
                &((off - crate::cbin::NPNO_CNSP_BASE_OFFSET) as u32).to_be_bytes(),
            );
            raw[rec_off + 12..rec_off + 14].copy_from_slice(&att.to_be_bytes());
            raw[rec_off + 14..rec_off + 18].copy_from_slice(&64u32.to_be_bytes());
            raw[rec_off + 18..rec_off + 20].copy_from_slice(&1u16.to_be_bytes());
            // Record history: left `100, 101, 102, 103`, right the negatives.
            for i in 0..4usize {
                let y = 100 + i as i16;
                raw[rec_off + 0x14 + i * 2..][..2].copy_from_slice(&y.to_be_bytes());
                raw[rec_off + 0x1C + i * 2..][..2].copy_from_slice(&(-y).to_be_bytes());
            }
        }

        let sound = Arc::new(NpnoSound::from_npno_bytes(&raw).expect("parse stereo npno"));
        // What `--piano-stream-edges` reads on a real `.npno`, per channel.
        let history = [100.0, 101.0, 102.0, 103.0].map(|y: f32| y / q31_kernel::Y_PER_UNIT);
        assert_eq!(
            sound.strokes[0].hw_history,
            Some([history, history.map(|y| -y)])
        );
        assert_eq!(sound.name, "White Grand");
        assert_eq!(sound.strokes.len(), 2);
        assert!(sound.strokes[0].pcm_right.is_some());
        assert_eq!(sound.strokes[0].sample_rate, 35_000.0);

        let soft_zone = sound.select_stroke(60, 40, false).expect("soft zone");
        let loud_zone = sound.select_stroke(60, 110, false).expect("loud zone");
        assert_eq!(soft_zone.0, 0);
        assert_eq!(loud_zone.0, 1);

        let mut layer = PianoLayer::new(48_000.0);
        layer.timbre = PianoTimbre::Off;
        layer.set_sound(Some(sound));
        layer.note_on(60, 110);
        let [l, r] = layer.render_frame();
        assert!(l.is_finite() && r.is_finite());
        assert!(
            l > 0.0 && r < 0.0,
            "expected opposite stereo polarity L={l} R={r}"
        );
    }

    #[test]
    fn test_npno_sustains_naturally_and_selects_damper_stroke() {
        let mut raw = vec![0u8; 0x1800];
        raw[0..4].copy_from_slice(b"CBIN");
        raw[4..8].copy_from_slice(&1u32.to_le_bytes());
        raw[8..12].copy_from_slice(b"npno");
        raw[0x2C..0x30].copy_from_slice(b"CNSP");
        raw[0x48..0x55].copy_from_slice(b"Grand Damper\0");
        raw[0x00B8..0x0138].fill(60);
        raw[0x064A..0x064C].copy_from_slice(&1u16.to_be_bytes());
        raw[0x064C..0x064E].copy_from_slice(&2u16.to_be_bytes());
        raw[0x064E + 60 * 2..0x064E + 60 * 2 + 2].copy_from_slice(&2u16.to_be_bytes());

        // Stroke 0: normal (kind=0) with 256 frames (+16); Stroke 1: damper-down (kind=1) with 256 frames (+48)
        let p0_off = 0x0900usize;
        let p1_off = p0_off + 2044;
        raw.resize(p1_off + 2044, 0);
        raw[p0_off + 1] = 8;
        for w in (0..2042).step_by(2) {
            raw[p0_off + 2 + w..p0_off + 4 + w].copy_from_slice(&0x1010u16.to_be_bytes());
        }
        raw[p1_off + 1] = 8;
        for w in (0..2042).step_by(2) {
            raw[p1_off + 2 + w..p1_off + 4 + w].copy_from_slice(&0x3030u16.to_be_bytes());
        }
        for (k, (off, vel_word)) in [(p0_off, 0x0000u16), (p1_off, 0x0100u16)]
            .into_iter()
            .enumerate()
        {
            let rec_off =
                crate::cbin::NPNO_STROKE_TABLE_OFFSET + k * crate::cbin::NPNO_STROKE_RECORD_SIZE;
            raw[rec_off + 8..rec_off + 12].copy_from_slice(
                &((off - crate::cbin::NPNO_CNSP_BASE_OFFSET) as u32).to_be_bytes(),
            );
            raw[rec_off + 12..rec_off + 14].copy_from_slice(&vel_word.to_be_bytes());
            raw[rec_off + 14..rec_off + 18].copy_from_slice(&256u32.to_be_bytes());
            raw[rec_off + 18..rec_off + 20].copy_from_slice(&1u16.to_be_bytes());
        }

        let npno_sound = Arc::new(NpnoSound::from_npno_bytes(&raw).expect("parse damper npno"));
        assert_eq!(
            npno_sound
                .select_stroke_with_damper(60, 90, false, false)
                .unwrap()
                .0,
            0
        );
        assert_eq!(
            npno_sound
                .select_stroke_with_damper(60, 90, false, true)
                .unwrap()
                .0,
            1
        );

        let mut layer = PianoLayer::new(48_000.0);
        layer.set_sound(Some(npno_sound));
        // The legacy damper-stroke path (the default plays the firmware voice list, D262).
        layer.firmware_pedal_voices = false;
        layer.set_damper_pedal(true, 100);
        layer.note_on(60, 90);
        assert_eq!(layer.voices[0].stroke_idx, Some(1));

        // Verify sampled voice stays full-scale (no artificial 1.8s decay) over long holds
        let long_pcm = vec![0.5f32; 48_000 * 3];
        let long_sound = Arc::new(NpnoSound::new_synthetic(
            "Long Grand",
            60,
            &long_pcm,
            48_000.0,
        ));
        let mut hold = PianoLayer::new(48_000.0);
        hold.set_sound(Some(long_sound));
        hold.note_on(60, 100);
        for _ in 0..(48_000 * 2 + 10_000) {
            hold.render_frame();
        }
        assert!(hold.voices[0].active);
        assert!(
            (hold.voices[0].env - 1.0).abs() < 1e-6,
            "held sampled stroke env must remain 1.0, got {}",
            hold.voices[0].env
        );
    }

    /// Mean frequency estimate from rising zero crossings of the left channel.
    fn crossings(piano: &mut PianoLayer, frames: usize) -> usize {
        let mut prev = 0.0f32;
        let mut n = 0;
        for _ in 0..frames {
            let l = piano.render_frame()[0];
            if prev < 0.0 && l >= 0.0 {
                n += 1;
            }
            prev = l;
        }
        n
    }

    #[test]
    fn pitch_stick_bend_defaults_to_a_bit_identical_render() {
        let render = |bend: Option<f32>| {
            let mut p = PianoLayer::new(48_000.0);
            if let Some(c) = bend {
                p.set_bend_cents(c);
            }
            p.note_on(60, 100);
            (0..2048).map(|_| p.render_frame()).collect::<Vec<_>>()
        };
        assert_eq!(render(None), render(Some(0.0)));
        assert_eq!(render(Some(f32::NAN)), render(None), "non-finite is 0");
    }

    #[test]
    fn pitch_stick_bend_shifts_a_sounding_voice_live() {
        let mut flat = PianoLayer::new(48_000.0);
        flat.note_on(60, 100);
        let mut up = PianoLayer::new(48_000.0);
        up.note_on(60, 100);
        up.set_bend_cents(1200.0); // one octave
        let (a, b) = (crossings(&mut flat, 24_000), crossings(&mut up, 24_000));
        assert!(a > 50, "{a}");
        let ratio = b as f32 / a as f32;
        assert!((ratio - 2.0).abs() < 0.1, "octave bend ratio {ratio}");
        assert_eq!(up.bend_cents(), 1200.0);
    }
}
