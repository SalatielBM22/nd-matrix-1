//! The SY unpacker decodes the packed stream its own external-port chain delivers to the note
//! (`docs/research/golden-audio.md` s20): the ring `DM(0xC0000 ..)` equals `ring_pcm` frame for
//! frame for the first chunks, when the first block header sits where the SY's read pointer starts
//! (`CHAIN_BLOCK_OFFSET`). Needs the local images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

use nord_core::lle_io::LleInput;
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::fw::{dir_from_env, FirmwareWorld, CHAIN_BLOCK_OFFSET, CHAIN_STREAM_START};
use nord_lle::golden::scenario::find;
use nord_lle::golden::world::World;
use nord_lle::sample_pcm::{ring_pcm, stream_words};
use nord_lle::tier_chips::TieredChips;
use nord_lle::tiers::EngineTiers;

const RING: u32 = 0xC0000;
const RING_FRAMES: usize = 128;
/// Records `rec = 0x92400`: ARM word `rec + 0x13`, read pointer `rec + 0x1C`, buffer `rec + 0x2F`.
const REC: u32 = 0x92400;
/// The unpacker call returns at `pc 0x1C231C` after its `DM(0x92426)` store (one 32 sample chunk;
/// the first block of this stroke has 39 samples, so chunk n ends at frame `32 n + 7`).
const CHUNK_DONE_PC: u32 = 0x1C231C;
const CHUNKS: usize = 24;

/// Max `|ring - decoded|` over the last ring-full of frames after each of the first `chunks`
/// unpack calls, plus the read pointer set at the note start; `aligned` lays the stream at the
/// header position the SY expects, `false` at the bare start word the ARM names.
fn run(chunks: usize, aligned: bool) -> Option<(Vec<f32>, u32, u32)> {
    let dir = dir_from_env()?;
    let w = FirmwareWorld::open(&dir).ok()?;
    let sc = find("sy-key").unwrap();
    let sample = std::fs::read(dir.join("arm/sample.nsmp4")).ok()?;
    let pcm = ring_pcm(
        &sample,
        60,
        100,
        f32::from_bits(0x3f12_8f5c),
        f32::from_bits(0xbeda_e148),
    )
    .expect("pcm");
    let mut built = w.build_chain_stream(sc).expect("build");
    if !aligned {
        let words = stream_words(&sample, 60, 100).expect("stream");
        for c in built.chips.chips.iter_mut().filter(|c| c.name == "sy") {
            c.node.set_chain_stream(CHAIN_STREAM_START, &words);
        }
    }
    let TieredChips { chips, handles } = built.chips;
    let mut e = LleEngine::new(built.arm, chips, built.routes, Precision::Exact).expect("engine");
    e.attach_handles(handles).expect("handles");
    e.set_tiers(EngineTiers::BASELINE).expect("tiers");
    let sy = e.node_names().iter().position(|n| n == "sy").expect("sy");
    {
        let c = e.bus.nodes_mut()[sy].core_mut().unwrap();
        c.watch = REC + 0x26;
        c.watch_len = 1;
        c.watch_limit = 10_000;
    }
    let mut events = w.events(sc, 2500).into_iter().peekable();
    let (mut seen, mut errs) = (0usize, vec![]);
    for t in 0..2500u64 {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        e.step().expect("step");
        let c = e.bus.nodes_mut()[sy].core_mut().unwrap();
        let n = c.watch_hits.iter().filter(|h| h.1 == CHUNK_DONE_PC).count();
        if n == seen {
            continue;
        }
        seen = n;
        let frames = 32 * n + 7;
        let lo = frames.saturating_sub(RING_FRAMES);
        let worst = (lo..frames)
            .map(|f| {
                let r = f32::from_bits(c.dm_read(RING + 2 * (f % RING_FRAMES) as u32).unwrap());
                (r - pcm[2 * f]).abs()
            })
            .fold(0f32, f32::max);
        errs.push(worst);
        if n >= chunks {
            let ptr0 = c.dm_read(REC + 0x13).unwrap();
            let start = c.dm_read(REC + 0x1C).unwrap();
            return Some((errs, ptr0, start));
        }
    }
    panic!("only {seen} unpack calls in 2,500 ticks");
}

#[test]
fn the_unpacker_decodes_the_chain_stream_to_the_note() {
    // VERIFIED (this test, 2,500 tick golden `sy-key`, 24 chunks = 775 frames; a temporary run
    // to 100 chunks = 3,207 frames gave max err 9.3e-10): with the first block header at the
    // read pointer the ring equals `ring_pcm` (the decoded stroke through the tail 1-pole).
    let Some((errs, ..)) = run(CHUNKS, true) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or images incomplete");
        return;
    };
    assert_eq!(errs.len(), CHUNKS);
    for (n, e) in errs.iter().enumerate() {
        assert!(*e < 1e-8, "chunk {}: max error {e:e}", n + 1);
    }
}

#[test]
fn the_read_pointer_starts_seven_words_into_the_first_slot() {
    // VERIFIED: the ARM word `DM(0x92413)` is `CHAIN_BLOCK_OFFSET`, `pc 0x1C07D6` adds it to the
    // buffer base `0x93FF7`, and the pointer is `0x93FFE` when the unpacker first runs.
    let Some((_, off, _)) = run(1, true) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or images incomplete");
        return;
    };
    assert_eq!(off, CHAIN_BLOCK_OFFSET);
}

#[test]
fn the_stream_at_the_bare_start_word_is_not_decoded() {
    // Negative control (the s18 state): the same chain with the stream at the ARM's start word
    // lets the pointer land 7 words inside block 1; the first chunk is garbage 1e-3 high.
    let Some((errs, ..)) = run(1, false) else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set or images incomplete");
        return;
    };
    assert!(errs[0] > 1e-4, "first chunk error {:e}", errs[0]);
}
