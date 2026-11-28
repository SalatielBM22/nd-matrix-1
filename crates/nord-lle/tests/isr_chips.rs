//! The interrupt-driven job type (SY1SY2, SMP) and the loaded PNO Core2 pass on the real images
//! (bean `ns4-lle4`, `docs/research/sharc-lle-realtime.md`, section "Message scripts for every
//! core").
//!
//! Needs the user's own flat SRAM images, read at run time (D20, D128: nothing is embedded or
//! committed): `NS4_LLE_DIR` with the layout of `nord_lle::load` (`DIR/SY/core1_sram.bin`,
//! `DIR/SMP/core1_sram.bin`, `DIR/PNO/core2_sram.bin`). The ARM message scripts are optional,
//! `DIR/scripts/<stem>.flat.script` from `tools/lle_core_scripts.py`. A test without what it needs
//! prints `skipped` and passes.
//!
//! Every chip is booted twice from the same image, driven through `PassJob::before_pass` and
//! `PassJob::run_pass` (the calls of the scheduler) and the runs are compared: the digest of
//! every tapped sample (SY, SMP) or the full core state (PNO Core2), the steps of every pass.
//!
//! | Chip | Stimulus | Source |
//! |---|---|---|
//! | SY1SY2 | the ARM's "prepare" and "go" messages for voice 0, the pitch entry `DM(0x93580) = 0x0800`, a sine in the ring (stand-in of the external-port refill DMA) | `tools/oracle_scenarios/sy_voice_sine.scn` |
//! | SMP | one voice record on a synthetic 8-bit CNSP page (`nord_core::piano::smp_page`), its bus pointer on the post stage `DM(0x9404E)`, the gate words opened by ARM messages: no `.npno` page is needed | `smp_voice_ref`, `smp_post_stage.scn` |
//! | PNO Core2 | the 912 load messages of the organ program, from a real ARM0 run | `tools/lle_core_scripts.py` |
use nord_core::piano::smp_page::{page_voices, synthetic_page, PlayConfig};
use nord_core::piano::smp_unpack::FIXED_LPC_COEFFS;
use nord_sharc::core::Core;
use nord_sharc::runner::live_presets::{boot_core, preset_named, Preset};
use nord_sharc::runner::live_sy::{REC_BASE, STATE_GO, STATE_PREPARE};
use nord_sharc::runner::msg::{parse_msg_text, Msg};
use nord_sharc::runner::pass_sched::{Engine, IsrStats, PassJob};
use nord_sharc::runner::periph_run::PeriphOpts;
use std::path::PathBuf;

fn dir() -> Option<PathBuf> {
    let d = std::env::var_os("NS4_LLE_DIR").map(PathBuf::from);
    if d.is_none() {
        eprintln!("skipped: NS4_LLE_DIR is not set (local firmware images, never in git)");
    }
    d
}

/// The booted core of `file` below `NS4_LLE_DIR` under `preset`, or `None` (skip).
fn image(file: &str, preset: &Preset) -> Option<Core> {
    let path = dir()?.join(file);
    let Ok(data) = std::fs::read(&path) else {
        eprintln!("skipped: {} is not readable", path.display());
        return None;
    };
    Some(boot_core(&data, preset, &PeriphOpts::default()).expect("the image boots"))
}

/// The messages of `DIR/scripts/<stem>.flat.script`, if the generator ran.
fn script(stem: &str) -> Option<Vec<Msg>> {
    let text = std::fs::read_to_string(dir()?.join(format!("scripts/{stem}.flat.script"))).ok()?;
    Some(parse_msg_text(&text).expect("the script parses"))
}

fn msg(pass: u32, word1: u32, word2: u32) -> Msg {
    Msg { pass, word1, word2 }
}

/// What a run came to.
struct Run {
    stats: IsrStats,
    steps: Vec<u64>,
    queued: usize,
}

/// Runs `passes` passes of an ISR job; `before` is the DMA stand-in, called before every pass.
fn run_isr(
    core: Core,
    preset: &Preset,
    msgs: Vec<Msg>,
    passes: u32,
    before: fn(&mut Core, u32),
) -> Run {
    let mut job = PassJob::from_preset("isr", core, preset, msgs, Engine::Interp);
    let (mut next, mut steps) = (0, Vec::new());
    for p in 0..passes {
        job.before_pass(p, &mut next).expect("messages are queued");
        before(&mut job.core, p);
        let (s, ok) = job.run_pass();
        let isr = job.isr.as_mut().expect("a sample chip is an ISR job");
        assert!(ok, "pass {p} failed: {:?}", isr.take_error());
        steps.push(s);
    }
    let isr = job.isr.as_mut().unwrap();
    assert_eq!(isr.take_error(), None);
    Run {
        stats: isr.stats,
        steps,
        queued: isr.model.queued(),
    }
}

fn nothing(_: &mut Core, _: u32) {}

/// Two runs from the same image and stimulus: equal digests and steps, no non-finite sample,
/// two frames per pass. Returns the first run (`None`: skipped).
fn twice(
    file: &str,
    preset: &str,
    msgs: impl Fn() -> Vec<Msg>,
    passes: u32,
    before: fn(&mut Core, u32),
) -> Option<Run> {
    let p = preset_named(preset).unwrap();
    let go = |core| run_isr(core, &p, msgs(), passes, before);
    let a = go(image(file, &p)?);
    let b = go(image(file, &p)?);
    assert_eq!(a.stats.digest, b.stats.digest, "{preset}: two runs differ");
    assert_eq!(a.steps, b.steps, "{preset}: the step counts differ");
    assert_eq!(a.stats.non_finite, 0, "{preset}: a non-finite sample");
    assert_eq!(a.stats.frames, u64::from(passes) * 2, "two frames per pass");
    eprintln!(
        "{preset}: {passes} passes, steps/pass {}..{}, nonzero frames {}, peak {:.6}, queued {}, digest {:016x}",
        a.steps.iter().min().unwrap(),
        a.steps.iter().max().unwrap(),
        a.stats.nonzero_frames,
        a.stats.peak,
        a.queued,
        a.stats.digest
    );
    Some(a)
}

/// `sy_voice_sine.scn`: voice 0 prepared at pass 0 and started at pass 2 by the ARM's own states.
fn sy_voice_msgs() -> Vec<Msg> {
    let state = REC_BASE + 0x14;
    vec![
        msg(0, state, STATE_PREPARE),
        msg(0, 0x9_3580, 0x0800),
        msg(2, state, STATE_GO),
    ]
}

/// The ring a sine of 0.5 (frequency 0.0625 cycles per frame, left at even words, right at odd,
/// 128 frames) and the refill bookkeeping word `rec+0x10` above its threshold: the stand-ins of
/// the external-port DMA of `sy_voice_sine.scn`.
fn sy_stand_in(core: &mut Core, _: u32) {
    for f in 0..128u32 {
        let s = 0.5 * (std::f32::consts::TAU * 0.0625 * f as f32).sin();
        let _ = core.dm_write(0xC_0000 + 2 * f, s.to_bits());
        let _ = core.dm_write(0xC_0001 + 2 * f, s.to_bits());
    }
    let _ = core.dm_write(REC_BASE + 0x10, 0x200);
}

#[test]
fn sy1sy2_idles_deterministically_and_stays_silent_without_a_voice() {
    let Some(r) = twice("SY/core1_sram.bin", "sy", Vec::new, 40, nothing) else {
        return;
    };
    assert_eq!(r.stats.nonzero_frames, 0, "no voice, no sound");
    assert!(r.steps.iter().all(|&s| s > 1_000), "{:?}", r.steps);
}

#[test]
fn sy1sy2_plays_the_sine_voice_the_arm_would_start() {
    let Some(r) = twice("SY/core1_sram.bin", "sy", sy_voice_msgs, 60, sy_stand_in) else {
        return;
    };
    assert!(r.stats.is_audible(), "{:?}", r.stats);
    assert!(r.stats.peak > 0.05 && r.stats.peak < 2.0, "{:?}", r.stats);
}

#[test]
fn sy1sy2_takes_the_real_boot_messages_of_the_arm() {
    let Some(msgs) = script("sy") else {
        eprintln!("skipped: no scripts/sy.flat.script (tools/lle_core_scripts.py)");
        return;
    };
    let n = msgs.len();
    let Some(r) = twice("SY/core1_sram.bin", "sy", || msgs.clone(), 200, nothing) else {
        return;
    };
    assert!(n >= 200, "the boot sends 290 words to SY, got {n}");
    assert_eq!(r.queued, 0, "the FIFO took every message");
}

// --- SMP -------------------------------------------------------------------------------------

const SMP_RING: u32 = 0x9B200;
const SMP_COEF: u32 = 0x9B320;
/// Post stage voice bus (`smp_post_stage.scn`); the voice loop adds its output here.
const SMP_BUS: u32 = 0x9404E;

fn smp_rec(v: u32) -> u32 {
    0x9B420 + 0x40 * v
}

fn smp_hist(v: u32) -> u32 {
    0x9B300 + 0x10 * v
}

/// The gate words and their smoothed states the ARM writes as 1.0 for the piano ids
/// (`smp_post_stage.scn`).
fn smp_gate_msgs() -> Vec<Msg> {
    let one = 1.0f32.to_bits();
    [0x9403E, 0x9403F, 0x94042, 0x94043, 0x94046, 0x94047]
        .into_iter()
        .chain(0x94040..0x9404A)
        .map(|a| msg(0, a, one))
        .collect()
}

/// One voice record on a synthetic page, set up as `smp_voice_ref` does (record fields
/// `-32..+1`, stream ring, coefficients, history, voice count and list) with the bus pointer
/// on the post stage. Written before pass 0 only.
fn smp_voice_stand_in(core: &mut Core, pass: u32) {
    if pass != 0 {
        return;
    }
    let page = synthetic_page(2, 8, 1);
    let cfg = PlayConfig::default();
    let voices = page_voices(&page, &vec![[0; 4]; page.channels], &cfg);
    let mut set = |a: u32, v: u32| core.dm_write(a, v).expect("a free DM word");
    for (i, w) in page.words.iter().take(256).enumerate() {
        set(SMP_RING + i as u32, *w);
    }
    for (i, k) in FIXED_LPC_COEFFS[usize::from(page.order)].iter().enumerate() {
        set(SMP_COEF + i as u32, *k as u32);
    }
    for (n, v) in voices.iter().enumerate() {
        let n = n as u32;
        let step = (cfg.step * 4_294_967_296.0).round() as u64;
        for (off, val) in [
            (-32i32, (step >> 32) as u32),
            (-31, step as u32),
            (-30, 0),
            (-29, v.phase),
            (-28, v.stride),
            (-27, v.base),
            (-26, SMP_RING),
            (-25, smp_hist(n)),
            (-24, v.hist_off),
            (-19, v.width),
            (-18, SMP_BUS),
            (-17, SMP_COEF),
            (0, v.gain[0] as u32),
            (1, v.gain[1] as u32),
        ] {
            set(smp_rec(n).wrapping_add_signed(off), val);
        }
        for (i, h) in v.hist.iter().enumerate() {
            set(smp_hist(n) + i as u32, *h as u32);
        }
        set(0x92534 + n, smp_rec(n));
    }
    set(0x9268B, voices.len() as u32);
    set(0x9268A, 0);
}

#[test]
fn smp_idles_deterministically_and_stays_silent_without_a_voice() {
    let Some(r) = twice("SMP/core1_sram.bin", "smp", Vec::new, 40, nothing) else {
        return;
    };
    assert_eq!(r.stats.nonzero_frames, 0, "no voice, no sound");
    assert!(r.steps.iter().all(|&s| s > 500), "{:?}", r.steps);
}

#[test]
fn smp_plays_a_synthetic_piano_page_through_the_post_stage() {
    let Some(r) = twice(
        "SMP/core1_sram.bin",
        "smp",
        smp_gate_msgs,
        100,
        smp_voice_stand_in,
    ) else {
        return;
    };
    assert!(r.stats.is_audible(), "{:?}", r.stats);
}

#[test]
fn smp_takes_the_real_boot_and_load_messages_of_the_arm() {
    let Some(msgs) = script("smp") else {
        eprintln!("skipped: no scripts/smp.flat.script (tools/lle_core_scripts.py)");
        return;
    };
    let n = msgs.len();
    let Some(r) = twice("SMP/core1_sram.bin", "smp", || msgs.clone(), 200, nothing) else {
        return;
    };
    assert!(n >= 1_500, "24 boot and 1,516 load words, got {n}");
    assert_eq!(r.queued, 0, "the FIFO took every message in 200 passes");
}

// --- PNO Core2 -------------------------------------------------------------------------------

/// Runs `passes` passes of a poll-loop job; `(steps of each pass, every pass returned to its
/// poll loop, the job)`.
fn run_poll(core: Core, preset: &Preset, msgs: Vec<Msg>, passes: u32) -> (Vec<u64>, bool, PassJob) {
    let mut job = PassJob::from_preset("pno2", core, preset, msgs, Engine::Interp);
    let (mut next, mut steps, mut idle) = (0, Vec::new(), true);
    for p in 0..passes {
        let _ = job.before_pass(p, &mut next);
        let (s, i) = job.run_pass();
        steps.push(s);
        idle &= i;
    }
    (steps, idle, job)
}

#[test]
fn pno_core2_runs_the_loaded_pass_of_a_real_arm_run_deterministically() {
    let Some(msgs) = script("pno2") else {
        eprintln!("skipped: no scripts/pno2.flat.script (tools/lle_core_scripts.py)");
        return;
    };
    let preset = preset_named("org").unwrap();
    let load = |m: Vec<Msg>| {
        let core = image("PNO/core2_sram.bin", &preset)?;
        Some(run_poll(core, &preset, m, 120))
    };
    let (Some((idle_steps, ..)), Some(a), Some(b)) =
        (load(vec![]), load(msgs.clone()), load(msgs.clone()))
    else {
        return;
    };
    let (steps, ok, mut job_a) = a;
    let (steps_b, _, job_b) = b;
    eprintln!(
        "pno2: {} messages, steady steps/pass {} (idle {}), all idle {ok}",
        msgs.len(),
        steps[119],
        idle_steps[119]
    );
    assert!(ok, "every pass returned to the poll loop");
    assert_eq!(steps, steps_b, "two runs: same steps");
    assert_eq!(
        job_a.core.state_mismatch(&job_b.core),
        None,
        "two runs: same state"
    );
    assert!(
        steps[119] > idle_steps[119] + 1_000,
        "the loaded pass ({}) is longer than the idle one ({})",
        steps[119],
        idle_steps[119]
    );
    let finite =
        (0xB_0000..0xB_3000).all(|a| f32::from_bits(job_a.core.dm_read(a).unwrap()).is_finite());
    assert!(finite, "the pass buffers hold no NaN or infinity");
}
