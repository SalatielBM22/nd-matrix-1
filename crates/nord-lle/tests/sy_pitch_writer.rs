//! Who writes the SY pitch entry `e` (`DM(0x9354A + index)`) and the step word `DM(0x9242D)` in the
//! live `sy-key` run with the `BindAtArm::with_pitch_entry` stand-in OFF (`docs/research/golden-audio.md`
//! s15, OQ22). The writer on the hardware is the voice cores over the SY's serial port 3; `sy-key`
//! loads no voice core, so the engine installs no link here (`docs/research/sy-pitch-sport3.md`) and
//! these tests hold the model without it.
//! The ARM, the SY and the stand-in sample bind are the golden's; only the ASSUMED entry
//! is left out. Needs the local images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

use nord_core::lle_io::LleInput;
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::fw::{dir_from_env, FirmwareWorld};
use nord_lle::golden::run::tap_chips;
use nord_lle::golden::scenario::find;
use nord_lle::golden::world::{Built, World};
use nord_lle::tier_chips::TieredChips;
use nord_lle::tiers::EngineTiers;
use nord_sharc::core::Core;

const TICKS: u64 = 2500;
/// The 160 words the task names: `e` for 160 slots (`0x9354A ..= 0x935E9`).
const WINDOW: (u32, u32) = (0x9354A, 160);
const STEP_WORD: u32 = 0x9242D;
/// `DMAC0` / voice 0 state word (`0x1C0851` = playing).
const DMAC0: u32 = 0x180B;
const VOICE0: u32 = 0x92414;
const PLAYING: u32 = 0x1C0851;

/// Boots the golden `sy-key` without the pitch entry stand-in, lets `setup` arm the SY core, runs
/// `TICKS` ticks and lets `read` look at the core and the SY chip's left output (not the host: with
/// the `FX/` images loaded FX1 sits between the two, `golden-audio.md` s27).
fn run<T>(setup: impl FnOnce(&mut Core), read: impl FnOnce(&mut Core, &[f32]) -> T) -> Option<T> {
    let dir = dir_from_env()?;
    let w = FirmwareWorld::open(&dir).ok()?;
    let sc = find("sy-key").unwrap();
    let Built { arm, chips, routes } = w.build_with(sc, false).expect("build");
    let TieredChips { chips, handles } = chips;
    let (chips, taps) = tap_chips(chips);
    let mut e = LleEngine::new(arm, chips, routes, Precision::Exact).expect("engine");
    e.attach_handles(handles).expect("handles");
    e.set_tiers(EngineTiers::BASELINE).expect("tiers");
    let sy = e
        .node_names()
        .iter()
        .position(|n| n == "sy")
        .expect("sy node");
    setup(e.bus.nodes_mut()[sy].core_mut().expect("sy core"));
    let mut events = w.events(sc, TICKS).into_iter().peekable();
    for t in 0..TICKS {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        e.step().expect("step");
    }
    let left: Vec<f32> = taps[sy].snapshot().frames.iter().map(|f| f[0]).collect();
    Some(read(
        e.bus.nodes_mut()[sy].core_mut().expect("sy core"),
        &left,
    ))
}

fn store_watch(c: &mut Core, base: u32, len: u32) {
    c.watch = base;
    c.watch_len = len;
    c.watch_limit = 100_000;
}

/// `(pc, addr, value)` of every logged store.
fn stores(c: &Core) -> Vec<(u32, u32, u32)> {
    c.watch_hits
        .iter()
        .zip(&c.watch_addrs)
        .map(|(&(_, pc, v), &a)| (pc, a, v))
        .collect()
}

#[test]
fn nothing_writes_a_pitch_entry_in_the_live_run() {
    // VERIFIED (this test, 2,500 ticks; the same four stores and no more at 9,000 ticks by a
    // temporary run): the SY plays voice 0 (`0x1C0851`), yet the only stores into the 160 words are
    // four zeros from `pc 0x1C0C8D`, which are source words of the external-port chain
    // (`dsp-flash-dma-model.md` s1, shape A), not entries: `0x935D4..0x935D7` at one interrupt per
    // pass, `0x935E2..0x935E5` with `--legacy-sy-two-isrs`. Slot 0 (`0x9354A`) is never written.
    let Some((hits, voice)) = run(
        |c| store_watch(c, WINDOW.0, WINDOW.1),
        |c, _| (stores(c), c.dm_read(VOICE0).unwrap()),
    ) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert_eq!(voice, PLAYING, "voice 0 reached the playing state");
    assert!(
        hits.iter()
            .all(|&(pc, a, v)| pc == 0x1C0C8D && (0x935D4..=0x935E5).contains(&a) && v == 0),
        "a store into the pitch window other than the chain source words: {hits:x?}"
    );
}

#[test]
fn the_step_word_is_recomputed_every_pass_and_stays_zero() {
    // VERIFIED (this test): `pc 0x1C06F7` stores `DM(0x9242D)` once per interrupt (`ratio(e) * 0.05 /
    // word`, `sy-pitch-entry-writer.md`); with `e` = 0 it is 0 every time. It is the SY's own code,
    // not an external writer.
    let Some(hits) = run(|c| store_watch(c, STEP_WORD, 1), |c, _| stores(c)) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert!(hits.len() > 2000, "one store per interrupt: {}", hits.len());
    assert!(
        hits.iter().all(|&(pc, _, v)| pc == 0x1C06F7 && v == 0),
        "{hits:x?}"
    );
}

#[test]
fn the_sy_starts_one_external_port_chain_and_no_chain_word_lands_in_a_slot_entry() {
    // VERIFIED (this test, the epchain model switched on for the SY, which the golden does not do):
    // the SY writes `DMAC0` twice (clear, then start `0x125`) with `CPEP0` = `0x1139E5` once in
    // 2,500 ticks: 16 slots x 3 TCBs = 48, 144 words read from unmapped external memory, 16 written
    // out. The destinations are `DM(0x935D3)` (X) and the staging ring `0x93FF7..` (B): no transfer
    // reaches `DM(0x93500..0x935A0)` and `e` stays 0.
    let Some((chains, tcbs, unmapped, window_hits, e, dmac)) = run(
        |c| {
            c.enable_epchain();
            store_watch(c, DMAC0, 1);
        },
        |c, _| {
            let dmac = stores(c);
            let e = c.dm_read(WINDOW.0).unwrap();
            let ep = c.epchain().unwrap();
            (
                ep.chains,
                ep.tcbs,
                ep.unmapped_reads,
                ep.window_hits,
                e,
                dmac,
            )
        },
    ) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert_eq!(
        dmac.iter().map(|d| d.2).collect::<Vec<_>>(),
        [0, 0x125],
        "{dmac:x?}"
    );
    assert_eq!((chains, tcbs, unmapped, window_hits, e), (1, 48, 144, 0, 0));
}

#[test]
fn without_the_entry_the_voice_is_a_dc_level() {
    // EMPIRICAL (this test): with `e` = 0 the step is 0 and the voice holds one ring value, also with
    // the decoded PCM fed (`golden-audio.md` s11, s13): the last 1,000 SY frames span under 1e-4.
    // The level is 4.2e-4 (s27).
    let Some((lo, hi, first)) = run(
        |_| {},
        |_, l| {
            let t = &l[l.len() - 1000..];
            let lo = t.iter().copied().fold(f32::MAX, f32::min);
            let hi = t.iter().copied().fold(f32::MIN, f32::max);
            (lo, hi, l.iter().position(|x| x.abs() > 1e-4))
        },
    ) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or incomplete");
        return;
    };
    assert!(first.is_some(), "the voice sounds a level");
    assert!(hi - lo < 1e-4, "no oscillation: {lo} .. {hi}");
}
