//! Where the SY's bank 3 reads come from: the ARM sends (page, position) pairs, the chain builder
//! at `0x1C0C2D..0x1C0C70` turns them into `off = DM(0xB2000 + page) + position + 0x20`, pages are
//! `0x3FE0` data words long (`docs/research/golden-audio.md` s19). Needs the local images
//! (`NS4_LLE_DIR`); prints `SKIPPED` without them.

use nord_core::cbin::sample::parse_nsmp_chunks;
use nord_core::lle_io::LleInput;
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::fw::{dir_from_env, FirmwareWorld, CHAIN_STREAM_START};
use nord_lle::golden::scenario::find;
use nord_lle::golden::world::World;
use nord_lle::sample_pcm::stream_words;
use nord_lle::tier_chips::TieredChips;
use nord_lle::tiers::EngineTiers;

const TICKS: u64 = 9000;
/// Data words per page and the page header the ISR skips (`r1 == 0x3FE0` test at `0x1C0C54`, the
/// `+ 0x20` at `0x1C0C4E`): VERIFIED by the listing and by the jump below.
const PAGE_DATA: u32 = 0x3FE0;
const PAGE_HEADER: u32 = 0x20;
const TABLE: u32 = 0xB2000;
/// Words from one physical page base to the next in the stand-in's identity table.
const PAGE_STRIDE: u32 = 0x4000;

#[test]
fn the_chain_follows_the_arm_page_and_position_words_through_the_page_table() {
    let Some(dir) = dir_from_env() else {
        eprintln!("SKIPPED: NS4_LLE_DIR not set");
        return;
    };
    let Ok(w) = FirmwareWorld::open(&dir) else {
        eprintln!("SKIPPED: firmware world not complete");
        return;
    };
    let Ok(sample) = std::fs::read(dir.join("arm/sample.nsmp4")) else {
        eprintln!("SKIPPED: no sample.nsmp4");
        return;
    };
    let sc = find("sy-key").unwrap();
    let mut built = w.build_chain_stream(sc).expect("build");
    // The stream at the bare start word (the pre-s20 layout): the unpacker then desyncs and eats
    // words fast, so the chain reaches page 13 and its loop within these 9,000 ticks. With the
    // aligned image (`chain_image`, which decodes the note) the walk is about 8 times slower.
    let words = stream_words(&sample, 60, 100).expect("stream");
    for c in built.chips.chips.iter_mut().filter(|c| c.name == "sy") {
        c.node.set_chain_stream(CHAIN_STREAM_START, &words);
    }
    let TieredChips { chips, handles } = built.chips;
    let mut e = LleEngine::new(built.arm, chips, built.routes, Precision::Exact).expect("engine");
    e.attach_handles(handles).expect("handles");
    e.set_tiers(EngineTiers::BASELINE).expect("tiers");
    e.record_messages();
    let sy = e
        .node_names()
        .iter()
        .position(|n| n == "sy")
        .expect("sy node");
    {
        let c = e.bus.nodes_mut()[sy].core_mut().expect("sy core");
        c.watch = TABLE;
        c.watch_len = 0x4000;
        c.rwatch = TABLE;
        c.rwatch_len = 0x4000;
        c.rwatch_on = true;
        c.watch_limit = 1_000_000;
    }
    let mut events = w.events(sc, TICKS).into_iter().peekable();
    for t in 0..TICKS {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        e.step().expect("step");
    }

    // 1. the ARM words 0x9240A..0x9240F are (page, position) pairs: start, loop start, loop end
    let word = |a: u32| {
        e.msg_log
            .as_ref()
            .unwrap()
            .iter()
            .rev()
            .find(|m| m.word == a)
            .map(|m| m.value)
    };
    let pairs = [0x9240A, 0x9240B, 0x9240C, 0x9240D, 0x9240E, 0x9240F].map(|a| word(a).unwrap());
    assert_eq!(pairs, [12, 0x2C60, 13, 0xB40, 13, 0xBE0]);

    // 2. the table is read at index = page of the pair; in the run nothing stores into it (the
    //    identity table of the stand-in was written when the node was built)
    let c = e.bus.nodes_mut()[sy].core_mut().expect("sy core");
    let pages: std::collections::BTreeSet<u32> = c
        .rwatch_hits
        .iter()
        .filter(|h| h.0 == 0x1C0C49)
        .map(|h| h.1)
        .collect();
    assert_eq!(
        pages,
        [TABLE + 12, TABLE + 13].into(),
        "pages 12 and 13 only"
    );
    assert!(
        c.watch_hits.is_empty(),
        "no store into the table: {:x?}",
        c.watch_hits
    );
    assert_eq!(c.dm_read(TABLE + 12).unwrap(), 12 * PAGE_STRIDE);

    // 3. the B reads: start at table[12] + 0x2C60 + 0x20, in order up to the end of page 12 (0x3FE0
    //    words in), then page 13 from its position 0 (`table[13] + 0x20`), then the loop
    //    (13, 0xB40) to (13, 0xBE0) is read again and again; every stream word is mapped
    let base = |p: u32| 0x0C00_0000 + p * PAGE_STRIDE + PAGE_HEADER;
    let ep = c.epchain().expect("chain model");
    // X reads find nothing; the loop end (13, 0xBE0) lies 6 words past the last stream word
    // (13, 0xBDA), so each pass of the loop reads 6 unmapped words
    let past_end = ep.unmapped_reads - ep.tcbs / 3;
    assert!(
        past_end > 0 && past_end % 6 == 0,
        "unmapped stream words: {past_end}"
    );
    let b: Vec<u32> = ep
        .log
        .iter()
        .filter(|t| t.count == 8 && t.to_dm)
        .map(|t| t.ext)
        .collect();
    assert_eq!(b[0], base(12) + 0x2C60);
    assert_eq!(CHAIN_STREAM_START, 12 * PAGE_DATA + 0x2C60);
    let to_page_end = ((PAGE_DATA - 0x2C60) / 8) as usize; // 624 transfers
    assert!(b[..to_page_end].windows(2).all(|p| p[1] == p[0] + 8));
    assert_eq!(b[to_page_end - 1], base(12) + PAGE_DATA - 8);
    assert_eq!(
        b[to_page_end],
        base(13),
        "page 13 starts at table[13] + 0x20"
    );
    let (lo, hi) = (base(13) + 0xB40, base(13) + 0xBE0);
    let tail = &b[b.len() - 60..];
    assert!(
        tail.iter().all(|x| (lo..hi).contains(x)),
        "parked in the loop {lo:#x}..{hi:#x}"
    );
    assert!(
        tail.windows(2).any(|p| p[1] < p[0]),
        "and wraps from its end back to its start"
    );

    // 4. the start pair is where the stroke's packed stream sits in the file image, counted in
    //    words with 0x3FE0 per page: within 16 words after its first block (EMPIRICAL)
    let chunks = parse_nsmp_chunks(&sample).expect("chunks");
    let head: Vec<u32> = stream_words(&sample, 60, 100).expect("stream")[..8].to_vec();
    let word_at = chunks
        .iter()
        .filter(|c| &c.tag == b"\0stk")
        .find_map(|c| {
            let off = c.payload.as_ptr() as usize - sample.as_ptr() as usize;
            let words: Vec<u32> = c
                .payload
                .as_chunks::<4>()
                .0
                .iter()
                .map(|w| u32::from_be_bytes(*w))
                .collect();
            words
                .windows(8)
                .position(|x| x == head)
                .map(|i| (off / 4 + i) as u32)
        })
        .expect("the first eight stream words in a stk chunk");
    let start = 12 * PAGE_DATA + 0x2C60;
    assert!(
        (word_at..word_at + 16).contains(&start),
        "start word {start} against the stream's first file word {word_at}"
    );
}
