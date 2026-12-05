//! The SY's external-port DMA chain delivers the packed stream of the played note to the staging
//! buffer, with the synthetic staging fill and the PCM feed off (`docs/research/golden-audio.md`
//! s18). Needs the local images (`NS4_LLE_DIR`); prints `SKIPPED` without them.

use nord_core::lle_io::LleInput;
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::fw::{chain_image, dir_from_env, FirmwareWorld};
use nord_lle::golden::scenario::find;
use nord_lle::golden::world::World;
use nord_lle::sample_pcm::stream_words;
use nord_lle::tier_chips::TieredChips;
use nord_lle::tiers::EngineTiers;

const TICKS: u64 = 2500;
const STAGING: u32 = 0x93FF7;
const PLAYING: u32 = 0x1C0851;
/// Bank 3 read window, page 12 base (identity table `12 * 0x4000`), header, position `0x2C60`.
const FIRST_READ: u32 = 0x0C00_0000 + 12 * 0x4000 + 0x20 + 0x2C60;

#[test]
fn the_chain_reads_the_stream_in_order_and_fills_the_staging_buffer() {
    let Some(dir) = dir_from_env() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    };
    let Ok(w) = FirmwareWorld::open(&dir) else {
        eprintln!("SKIPPED: firmware world not complete");
        return;
    };
    let sc = find("sy-key").unwrap();
    let Ok(sample) = std::fs::read(dir.join("arm/sample.nsmp4")) else {
        eprintln!("SKIPPED: no sample.nsmp4");
        return;
    };
    let words = chain_image(&stream_words(&sample, 60, 100).expect("stream"));
    let built = w.build_chain_stream(sc).expect("build");
    let TieredChips { chips, handles } = built.chips;
    let mut e = LleEngine::new(built.arm, chips, built.routes, Precision::Exact).expect("engine");
    e.attach_handles(handles).expect("handles");
    e.set_tiers(EngineTiers::BASELINE).expect("tiers");
    let sy = e
        .node_names()
        .iter()
        .position(|n| n == "sy")
        .expect("sy node");
    let mut events = w.events(sc, TICKS).into_iter().peekable();
    let mut staged = Vec::new();
    for t in 0..TICKS {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        e.step().expect("step");
        if t == 330 {
            let c = e.bus.nodes_mut()[sy].core_mut().unwrap();
            staged = (0..128).map(|k| c.dm_read(STAGING + k).unwrap()).collect();
        }
    }
    let c = e.bus.nodes_mut()[sy].core_mut().unwrap();
    assert_eq!(c.dm_read(0x92414).unwrap(), PLAYING);
    let ep = c.epchain().expect("chain model");
    // B transfers: 8 words from the stream, 8 further each, 16 slots per chain
    let b: Vec<_> = ep.log.iter().filter(|t| t.count == 8 && t.to_dm).collect();
    assert!(b.len() > 100, "the unpacker keeps asking: {}", b.len());
    for (n, t) in b.iter().enumerate() {
        assert_eq!(
            t.ext,
            FIRST_READ + 8 * n as u32,
            "transfer {n} reads on in order"
        );
        assert_eq!(
            t.int,
            STAGING + 8 * (n as u32 % 16),
            "slot {n} of its chain"
        );
    }
    // only the one word X read per slot finds no device: every stream word is mapped
    assert_eq!(ep.unmapped_reads, ep.tcbs / 3, "X reads only");
    // at tick 330 every 8 word slot of the buffer holds an aligned 8 word run of the image (the
    // slots are refilled one by one, so they come from different chains), none a synthetic fill
    for (k, slot) in staged.chunks(8).enumerate() {
        let hit = words.as_chunks::<8>().0.iter().position(|c| c[..] == *slot);
        assert!(hit.is_some(), "slot {k} {slot:x?} is not a stream run");
    }
    assert_eq!(
        staged[..8],
        words[..8],
        "slot 0 still holds the image start: the unpacker has consumed 3 chunks by tick 330"
    );
}
