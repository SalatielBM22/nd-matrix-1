//! Why `sy-key` is silent: a recalled SAMPLE program flags its synth layer, but the layer's sample
//! slot list stays empty, so the synth voice event ends before any SY message
//! (`docs/research/golden-audio.md` s7, `tools/arm_sample_probe.py`).
//!
//! Needs the local images (`NS4_LLE_DIR`, `arm/eeprom-sample.bin`); prints `SKIPPED` without them.
//! The `FX/` images and `boot_log.jsonl` are optional: SY levels are read at the SY chip's output,
//! and the host is checked against what lies between the two (`golden-audio.md` s27).

use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::sample_bind::bind_samples;
use nord_lle::sample_bind_at::BindAtArm;

/// Per-layer synth object table, slot list pointer, status word and SY comm number.
/// EMPIRICAL: `tools/arm_sample_probe.py` (`SYNTH_LAYER_TABLE`, `SLOT_LIST_OFFSET`,
/// `STATUS_OFFSET`, run on the v1.66 images; the Rust boot reads the same words, this test).
const LAYER_TABLE: u32 = 0xC05B_028C;
const SLOT_LIST: u32 = 0x4C0;
const STATUS: u32 = 0x4BC;
const SY_COMM: u8 = 3;

/// Frames by which FX Core 1 delays the SY lane on the way to the host.
/// EMPIRICAL: sample-level fit of the host against the SY output (`golden-audio.md` s27), checked
/// by `sy_key_plays_note_60_once_the_sample_stream_is_fed` with `FX/` loaded.
const FX1_DELAY: usize = 4;

/// Gain from the SY chip output to the host when both FX cores are loaded (`default_routes`):
/// master word `DM(0xB651A)` 0.1866 (VERIFIED, D39), synth layer fader `(v / 127)^2` (VERIFIED,
/// D343) with v = 107 for the layer A of "Acoustic Guitar", and the synth bus words `0.25 x 3.25`
/// (VERIFIED, D475), which only reach FX1 with `boot_log.jsonl` (the DSP image holds 1.0).
/// Measured within 1e-4 relative both ways (`golden-audio.md` s27).
fn fx1_gain(boot_log: bool) -> f64 {
    let bus = if boot_log { 0.25 * 3.25 } else { 1.0 };
    0.1866 * (107.0_f64 / 127.0).powi(2) * bus
}

/// Both FX cores loaded: the host is then FX1's output, not the SY lane.
fn has_fx<S: AsRef<str>>(names: &[S]) -> bool {
    ["fx1", "fx2"]
        .iter()
        .all(|fx| names.iter().any(|n| n.as_ref() == *fx))
}

fn images() -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let dir = std::env::var("NS4_LLE_DIR").ok()?;
    let rd = |f: &str| std::fs::read(format!("{dir}/arm/{f}")).ok();
    Some((
        rd("bank0_CODE.bin")?,
        rd("bank0_SRAM.bin")?,
        rd("eeprom-sample.bin")?,
    ))
}

/// `(flag byte, slot 0)` of synth layer `l`.
fn layer(a: &mut Arm0, l: u32) -> (u32, u32) {
    let obj = a.machine.read32(LAYER_TABLE + 4 * l);
    let list = a.machine.read32(obj + SLOT_LIST);
    let slot0 = if list == 0 { 0 } else { a.machine.read32(list) };
    (a.machine.read32(obj + STATUS) & 0xFF, slot0)
}

#[test]
fn a_sample_program_flags_its_layer_but_no_sample_is_ever_bound_and_the_sy_gets_nothing() {
    let Some((code, sram, eeprom)) = images() else {
        eprintln!(
            "SKIPPED: NS4_LLE_DIR or arm/eeprom-sample.bin missing, sample layer gate not checked"
        );
        return;
    };
    let mut a = Arm0::boot(&code, &sram, Some(&eeprom)).expect("boot");
    assert_eq!(
        layer(&mut a, 0),
        (1, 0),
        "layer 0 flagged SAMPLE, slot 0 empty after the boot"
    );
    let mut sy = 0usize;
    let mut out = Vec::new();
    for t in 0..2500u32 {
        if t == 312 {
            a.midi(&[0x90, 60, 100]);
        }
        if t == 1562 {
            a.midi(&[0x80, 60, 0]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        sy += out.iter().filter(|m| m.comm == SY_COMM).count();
    }
    assert_eq!(
        layer(&mut a, 0),
        (1, 0),
        "a note on and off binds no sample"
    );
    assert_eq!(
        sy, 0,
        "the ARM sends the SY no message after the boot, key or not"
    );
}

/// With one library sample bound to the flagged layer (what `tools/arm_dsp_capture.py`
/// `bind_samples` does in the Python harness) the layer's slot 0 is filled and the ARM starts
/// the SAMPLE voice: the SY gets messages after the note.
#[test]
fn a_bound_sample_fills_the_slot_and_the_note_reaches_the_sy() {
    let Some((code, sram, eeprom)) = images() else {
        eprintln!("SKIPPED: NS4_LLE_DIR or arm/eeprom-sample.bin missing, sample bind not checked");
        return;
    };
    let dir = std::env::var("NS4_LLE_DIR").unwrap();
    let Ok(sample) = std::fs::read(format!("{dir}/arm/sample.nsmp4")) else {
        eprintln!("SKIPPED: arm/sample.nsmp4 missing, sample bind not checked");
        return;
    };
    let mut a = Arm0::boot(&code, &sram, Some(&eeprom)).expect("boot");
    let r = bind_samples(&mut a.machine, &sample).expect("bind");
    assert_eq!(r.layers, vec![0], "only layer 0 is flagged");
    assert_eq!(r.load_status, 0, "the real loader says Sample is ok");
    assert_ne!(layer(&mut a, 0).1, 0, "slot 0 holds the pool object");
    let mut sy = 0usize;
    let mut out = Vec::new();
    for t in 0..2500u32 {
        if t == 312 {
            a.midi(&[0x90, 60, 100]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        sy += out.iter().filter(|m| m.comm == SY_COMM).count();
    }
    assert!(
        sy > 0,
        "a bound sample lets the voice event send the SY messages"
    );
}

/// The SY state message that starts a voice (`DM(0x92414 + 0x38k)` = `0x1C084C`, GO), as the
/// Python harness sends it six messages after PREPARE (`tools/arm_dsp_live.py --poll-advance`).
const GO: u32 = 0x1C_084C;

#[test]
fn the_voice_update_reaches_go_once_time_runs_inside_the_interrupt() {
    let Some((code, sram, eeprom)) = images() else {
        eprintln!("SKIPPED: NS4_LLE_DIR or arm/eeprom-sample.bin missing, GO not checked");
        return;
    };
    let dir = std::env::var("NS4_LLE_DIR").unwrap();
    let Ok(sample) = std::fs::read(format!("{dir}/arm/sample.nsmp4")) else {
        eprintln!("SKIPPED: arm/sample.nsmp4 missing, GO not checked");
        return;
    };
    let arm = Arm0::boot(&code, &sram, Some(&eeprom)).expect("boot");
    let mut a = BindAtArm::new(arm, sample, 200);
    let (mut sy, mut go) = (0usize, 0usize);
    let mut out = Vec::new();
    for t in 0..2500u32 {
        if t == 312 {
            a.midi(&[0x90, 60, 100]);
        }
        a.tick().expect("tick");
        out.clear();
        a.take_messages(&mut out);
        sy += out.iter().filter(|m| m.comm == SY_COMM).count();
        go += out
            .iter()
            .filter(|m| m.comm == SY_COMM && m.word2 == GO)
            .count();
    }
    assert!(
        sy > 0 && go > 0,
        "the ARM sends GO: {go} of {sy} SY messages"
    );
}

#[test]
fn sy_key_is_driven_once_the_sample_is_bound_and_the_stand_ins_run() {
    use nord_lle::golden::fw::{dir_from_env, FirmwareWorld};
    use nord_lle::golden::run::run_engine;
    use nord_lle::golden::scenario::find;
    use nord_lle::tiers::EngineTiers;
    let Some(dir) = dir_from_env() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set, sy-key audio not checked");
        return;
    };
    let Ok(w) = FirmwareWorld::open(&dir) else {
        eprintln!("SKIPPED: firmware world not complete, sy-key audio not checked");
        return;
    };
    let sc = find("sy-key").unwrap();
    let o = run_engine(&w, sc, 2500, EngineTiers::BASELINE).expect("run");
    let sy = &o.pin.streams["sy"];
    assert!(
        sy.peak > 0.0 && sy.first_nonzero.is_some(),
        "sy-key is driven (a DC level, not a tone, golden-audio s11): peak {} first {:?}",
        sy.peak,
        sy.first_nonzero
    );
    assert_eq!(sy.non_finite, 0);
    let host = &o.pin.streams["host"];
    if !has_fx(&o.names) {
        assert_eq!(host.hash, sy.hash, "the host carries the SY");
        return;
    }
    // FX1 is still slewing its gain up at 2,500 ticks (s27): the settled value is checked by the
    // long run below, here the peak must be within 10 % under it.
    let gain = fx1_gain(!w.boot_messages().is_empty());
    let ratio = f64::from(host.peak) / f64::from(sy.peak);
    assert_eq!(host.non_finite, 0);
    assert!(
        (0.9 * gain..=1.001 * gain).contains(&ratio),
        "the host carries the SY through FX1: peak ratio {ratio}, gain {gain}"
    );
}

#[test]
fn sy_key_plays_note_60_once_the_sample_stream_is_fed() {
    use nord_core::lle_io::LleInput;
    use nord_lle::engine::{LleEngine, Precision};
    use nord_lle::golden::fw::{dir_from_env, FirmwareWorld};
    use nord_lle::golden::run::tap_chips;
    use nord_lle::golden::scenario::find;
    use nord_lle::golden::world::{Built, World};
    use nord_lle::tier_chips::TieredChips;
    use nord_lle::tiers::EngineTiers;
    let Some(dir) = dir_from_env() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set, pitch not checked");
        return;
    };
    let Ok(w) = FirmwareWorld::open(&dir) else {
        eprintln!("SKIPPED: firmware world not complete, pitch not checked");
        return;
    };
    let sc = find("sy-key").unwrap();
    let Built { arm, chips, routes } = w.build(sc).expect("build");
    let TieredChips { chips, handles } = chips;
    let (chips, taps) = tap_chips(chips);
    let mut e = LleEngine::new(arm, chips, routes, Precision::Exact).expect("engine");
    e.attach_handles(handles).expect("handles");
    e.set_tiers(EngineTiers::BASELINE).expect("tiers");
    let mut events = w.events(sc, 9000).into_iter().peekable();
    for t in 0..9000u64 {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        e.step().expect("step");
    }
    let names = e.node_names();
    let at = names.iter().position(|n| n == "sy").expect("sy node");
    let sy: Vec<f32> = taps[at].snapshot().frames.iter().map(|f| f[0]).collect();
    let l = &e.host().left;
    let on = l.iter().position(|x| x.abs() > 1e-4).expect("a sound");
    // level: the oracle given the same ARM messages peaks at 0.6239 at the SY output
    // (golden-audio s16)
    let peak = sy.iter().fold(0f32, |m, x| m.max(x.abs()));
    assert!(
        (0.5..0.7).contains(&peak),
        "SY peak {peak} is the SY level of the oracle (0.6239)"
    );
    // the host is the SY lane itself, or FX1's settled gain on it over the last 1,000 frames
    let (gain, delay) = if has_fx(names) {
        (fx1_gain(!w.boot_messages().is_empty()), FX1_DELAY)
    } else {
        (1.0, 0)
    };
    let end = sy.len().min(l.len() - delay);
    let tail = &sy[end - 1000..end];
    assert!(
        tail.iter().any(|x| x.abs() > 0.1),
        "the voice still sounds in the compared window"
    );
    let err = tail
        .iter()
        .zip(&l[end - 1000 + delay..end + delay])
        .fold(0f64, |m, (s, h)| {
            m.max((f64::from(*h) - gain * f64::from(*s)).abs())
        });
    assert!(
        err < 2e-5,
        "host is {gain} x SY delayed {delay}: max error {err}"
    );
    let seg = &l[on + 500..on + 500 + 4096];
    let sr = 43_402.343_75f64;
    // DFT magnitude by Goertzel-free direct sum, 2 Hz steps
    let mag = |f: f64| {
        let (mut re, mut im) = (0f64, 0f64);
        for (k, x) in seg.iter().enumerate() {
            let a = 2.0 * std::f64::consts::PI * f * k as f64 / sr;
            re += f64::from(*x) * a.cos();
            im += f64::from(*x) * a.sin();
        }
        (re * re + im * im).sqrt()
    };
    let best = (40..1500)
        .map(|k| mag(f64::from(k) * 2.0))
        .fold(0f64, f64::max);
    let at_60 = (258..=265).map(|f| mag(f64::from(f))).fold(0f64, f64::max);
    assert!(
        at_60 > 0.5 * best,
        "the fundamental of note 60 (261.6 Hz) is a main component: {at_60} of {best}"
    );
}
