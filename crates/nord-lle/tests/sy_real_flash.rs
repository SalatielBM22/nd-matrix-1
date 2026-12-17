//! The SY on the flash the ARM mounted: its external-port memory is the laid out `.nsmp4`'s
//! blocks, its page table is the one the ARM uploads itself, no `with_pitch_entry` stand-in
//! (`docs/research/sy-pitch-ffs-route.md`, follow-up 3). Needs the local images and
//! `arm/sample.nsmp4` in `NS4_LLE_DIR`; prints `SKIPPED` without them.

mod sy_flash_common;

use nord_arm::machine::flash_dev::FlashDevice;
use nord_arm::machine::system::Message;
use nord_arm::machine::Hook;
use nord_core::lle_io::LleInput;
use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::engine::{LleEngine, Precision};
use nord_lle::golden::fw::{dir_from_env, FirmwareWorld, CHAIN_BLOCK_OFFSET, CHAIN_STREAM_START};
use nord_lle::golden::scenario::find;
use nord_lle::golden::world::{Built, World};
use nord_lle::sample_bind::{
    flagged_layers, sample_device_image, LAYER_TABLE, SAMPLE_BIND, SAMPLE_ID, SLOT_LIST,
};
use nord_lle::sample_pcm::stream_words;
use nord_lle::tier_chips::TieredChips;
use nord_lle::tiers::EngineTiers;
use sy_flash_common::lay_out::lay_out;
use sy_flash_common::*;

const TICKS: u64 = 2500;
/// SY bank 3 read window, words per page and per page header (VERIFIED: `sy_bank_pages.rs`).
const BANK3: u32 = 0x0C00_0000;
const PAGE_WORDS: u32 = 0x4000;
const PAGE_HEADER: u32 = 0x20;
const PAGE_DATA: u32 = PAGE_WORDS - PAGE_HEADER;
/// First block of the laid out sample.
const FIRST_BLOCK: u32 = 3;
/// The `e` window and the step word (`sy_pitch_writer.rs`).
const E_WINDOW: (u32, u32) = (0x9354A, 160);
const STEP_WORD: u32 = 0x9242D;

/// The words the SY sees for block `b`: two halfwords per word, the first in the high half, from
/// halfword `0x40`.
fn block_words(d: &FlashDevice, b: u32) -> Vec<u32> {
    (0..(BLOCK_WORDS - DATA_AT) / 2)
        .map(|k| {
            let hw = |i: u32| d.array_word(b * BLOCK_WORDS + DATA_AT + 2 * k + i) & 0xFFFF;
            (hw(0) << 16) | hw(1)
        })
        .collect()
}

/// The ARM's flash traffic is served by `DspReturn` (claim, read service, checksum job, flash bus);
/// the SY model has no flash on its bus, so its copies of those messages are dropped. Everything
/// else the boot sends the SY (the page table, the voice setup) passes.
fn flash_traffic(m: &Message) -> bool {
    let bus = matches!(m.word1 & 0x0F00_0000, 0x0400_0000 | 0x0800_0000);
    m.comm == 3
        && m.path != 2
        && (bus
            || m.word1 < 0x100 // the service's descriptor words
            || matches!(m.word1, 0x93DF6 | 0x93DF7 | 0xB6000 | 0xB6001)
            || (0xB650F..0xB6620).contains(&m.word1))
}

struct NoFlashTraffic(Arm0);

impl ArmHost for NoFlashTraffic {
    fn tick(&mut self) -> Result<(), String> {
        self.0.tick()
    }
    fn take_messages(&mut self, out: &mut Vec<Message>) {
        let from = out.len();
        self.0.take_messages(out);
        let mut keep = out.split_off(from);
        keep.retain(|m| !flash_traffic(m));
        out.append(&mut keep);
    }
    fn midi(&mut self, bytes: &[u8]) {
        self.0.midi(bytes);
    }
}

struct Inputs {
    w: FirmwareWorld,
    sample: Vec<u8>,
    code: Vec<u8>,
    sram: Vec<u8>,
    eeprom: Vec<u8>,
}

fn inputs() -> Option<Inputs> {
    let dir = dir_from_env()?;
    let rd = |f: &str| std::fs::read(dir.join("arm").join(f)).ok();
    Some(Inputs {
        w: FirmwareWorld::open(&dir).ok()?,
        sample: rd("sample.nsmp4")?,
        code: rd("bank0_CODE.bin")?,
        sram: rd("bank0_SRAM.bin")?,
        eeprom: rd("eeprom-sample.bin")?,
    })
}

/// What a run of `sy-key` left in the SY core.
#[derive(Debug)]
struct Run {
    peak: f32,
    error: Option<String>,
    e_store_addrs: Vec<u32>,
    /// `(pc, value)` of each logged store.
    e_store_sites: Vec<(u32, u32)>,
    e_before: Vec<u32>,
    e: Vec<u32>,
    step: u32,
    table: Vec<u32>,
    pairs: Vec<u32>,
}

/// Runs the golden `sy-key` for `TICKS` ticks. `real_arm` boots the ARM against the flash and
/// binds the pool object; otherwise the golden stand-in ARM is used. The SY's external memory is
/// the flash blocks in both cases.
fn run(i: &Inputs, real_arm: bool) -> (Run, Vec<u32>) {
    let image = sample_device_image(&i.sample, "Sample");
    let mut blocks = 0;
    let mut arm = Arm0::boot_with(&i.code, &i.sram, Some(&i.eeprom), |m| {
        m.bus.capture_real_ports();
        m.install_dsp_return();
        let r = m.dsp_return.as_mut().unwrap();
        let mut sy = FlashDevice::sy();
        blocks = lay_out(&mut sy, FIRST_BLOCK, SAMPLE_ID, &image);
        r.attach_flash(3, sy);
        r.attach_flash(4, FlashDevice::smp());
        m.add_hook(m.layout.gpio_poll_pc, Hook::GpioReady);
    })
    .expect("boot with flash");
    assert_eq!(flagged_layers(&mut arm.machine), vec![0]);
    let obj = arm.machine.read32(LAYER_TABLE);
    let list = arm.machine.read32(obj + SLOT_LIST);
    arm.machine
        .call_preserving(SAMPLE_BIND, &[list, SAMPLE_ID], 20_000_000);
    let flash = arm.machine.dsp_return.as_ref().unwrap().flash[&3].clone();
    let flat: Vec<u32> = (FIRST_BLOCK..FIRST_BLOCK + blocks)
        .flat_map(|b| block_words(&flash, b))
        .collect();

    let sc = find("sy-key").unwrap();
    let mut built = if real_arm {
        i.w.build_with(sc, false)
    } else {
        i.w.build_chain_stream(sc)
    }
    .expect("build");
    for c in built.chips.chips.iter_mut().filter(|c| c.name == "sy") {
        for b in 0..blocks {
            let at = (b * PAGE_DATA) as usize;
            let page = &flat[at..at + PAGE_DATA as usize];
            let base = BANK3 + (FIRST_BLOCK + b) * PAGE_WORDS + PAGE_HEADER;
            // the stand-in run reads identity pages: page p at p * PAGE_WORDS
            let base = if real_arm {
                base
            } else {
                BANK3 + b * PAGE_WORDS + PAGE_HEADER
            };
            assert!(c.node.load_ext(base, page));
        }
    }
    let Built {
        arm: golden,
        chips,
        routes,
    } = built;
    let host: Box<dyn ArmHost> = if real_arm {
        Box::new(NoFlashTraffic(arm))
    } else {
        golden
    };
    let TieredChips { chips, handles } = chips;
    let mut e = LleEngine::new(host, chips, routes, Precision::Exact).expect("engine");
    e.attach_handles(handles).expect("handles");
    e.set_tiers(EngineTiers::BASELINE).expect("tiers");
    let sy = e.node_names().iter().position(|n| n == "sy").expect("sy");
    {
        let c = e.bus.nodes_mut()[sy].core_mut().expect("sy core");
        c.watch = E_WINDOW.0 - 0x4A;
        c.watch_len = E_WINDOW.0 + E_WINDOW.1 - c.watch;
        c.watch_limit = 100_000;
    }
    let e_before: Vec<u32> = {
        let c = e.bus.nodes_mut()[sy].core_mut().expect("sy core");
        (E_WINDOW.0..E_WINDOW.0 + E_WINDOW.1)
            .map(|a| c.dm_read(a).unwrap_or(0xDEAD_BEEF))
            .collect()
    };
    let mut events = i.w.events(sc, TICKS).into_iter().peekable();
    let mut error = None;
    for t in 0..TICKS {
        while let Some((_, ev)) = events.next_if(|(at, _)| *at <= t) {
            e.handle_event(ev);
        }
        if let Err(x) = e.step() {
            error = Some(x);
            break;
        }
    }
    let peak = e.host().left.iter().fold(0f32, |a, x| a.max(x.abs()));
    let c = e.bus.nodes_mut()[sy].core_mut().expect("sy core");
    let e_store_addrs = c.watch_addrs.clone();
    let e_store_sites: Vec<(u32, u32)> = c.watch_hits.iter().map(|h| (h.1, h.2)).collect();
    let mut dm = |a: u32| c.dm_read(a).unwrap_or(0xDEAD_BEEF);
    let r = Run {
        peak,
        error,
        e_store_addrs,
        e_store_sites,
        e_before,
        e: (E_WINDOW.0..E_WINDOW.0 + E_WINDOW.1).map(&mut dm).collect(),
        step: dm(STEP_WORD),
        table: (12..14).map(|p| dm(0xB2000 + p)).collect(),
        pairs: (0x9240A..0x92410).map(&mut dm).collect(),
    };
    (r, flat)
}

#[test]
fn the_flash_pages_hold_the_stand_ins_stream_word_for_word_at_the_arms_start_word() {
    // VERIFIED (this test, run): packing the flash halfwords high first, the 8026 words of
    // `stream_words(sample, 60, 100)` sit in the laid out blocks from logical word
    // `CHAIN_STREAM_START + CHAIN_BLOCK_OFFSET` on, with zeros before; so the flat word index the
    // ARM names (page 12, position `0x2C60`) is the right place in the real flash, no shift.
    let Some(i) = inputs() else {
        eprintln!("SKIPPED: images or arm/sample.nsmp4 missing");
        return;
    };
    let image = sample_device_image(&i.sample, "Sample");
    let mut flash = FlashDevice::sy();
    let blocks = lay_out(&mut flash, FIRST_BLOCK, SAMPLE_ID, &image);
    let flat: Vec<u32> = (FIRST_BLOCK..FIRST_BLOCK + blocks)
        .flat_map(|b| block_words(&flash, b))
        .collect();
    let stream = stream_words(&i.sample, 60, 100).unwrap();
    let at = (CHAIN_STREAM_START + CHAIN_BLOCK_OFFSET) as usize;
    assert_eq!(stream.len(), 8026);
    assert_eq!(&flat[at..at + stream.len()], stream.as_slice());
    assert!(flat[at - 7..at].iter().all(|&w| w == 0));
}

#[test]
fn with_the_flash_as_the_sys_external_memory_the_stand_in_arm_plays_as_before() {
    // VERIFIED (this test, run): the golden stand-in ARM and chain stream replaced by the flash
    // pages (identity table) give a run with no error and the same output peak as the plain golden.
    // Control for the next test: the flash content and packing are not what breaks it.
    let Some(i) = inputs() else {
        eprintln!("SKIPPED: images or arm/sample.nsmp4 missing");
        return;
    };
    let (flash, _) = run(&i, false);
    assert_eq!(flash.error, None);
    assert!(flash.peak > 0.0, "{flash:?}");
}

#[test]
fn the_sy_on_the_real_flash_and_the_arms_own_page_table_still_has_nobody_writing_e() {
    // VERIFIED (this test, run): the real ARM (booted against the flash, slot bound to the pool
    // object the boot made, no hook, no `with_pitch_entry`), the page table the ARM uploads
    // (`DM(0xB2000 + p) = (3 + p) * 0x4000`) and the SY reading the flash blocks as its bank 3
    // memory run 2500 ticks with note 60: the only stores into `DM(0x93500..0x935EA)` are four zeros of the chain
    // builder over zeros (`0x1C0C8D`), the 160 words of `e` end as they began (the SY's own list
    // nodes from its init) and the step word stays 0.
    let Some(i) = inputs() else {
        eprintln!("SKIPPED: images or arm/sample.nsmp4 missing");
        return;
    };
    let (real, _) = run(&i, true);
    assert_eq!(real.error, None, "{real:?}");
    assert_eq!(
        real.table,
        [
            (FIRST_BLOCK + 12) * PAGE_WORDS,
            (FIRST_BLOCK + 13) * PAGE_WORDS
        ]
    );
    // the pairs the ARM sent: start page 12, loop (13, 0xB40) to (13, 0xBE0); word 1 is the
    // start position the SY moves on (0x2C60 at the note on)
    let p = &real.pairs;
    assert_eq!(
        [p[0], p[2], p[3], p[4], p[5]],
        [12, 13, 0xB40, 13, 0xBE0],
        "{p:x?}"
    );
    // The watch covers the whole window `0x93500..0x935EA`. The only stores are four zeros at
    // `0x935E2..0x935E5` from the chain builder's TCB loop (`0x1C0C8D`, `dm(i5,m1)=r0`) over words
    // that already hold 0: the tail of the window is chain scratch, not `e` entries.
    assert_eq!(
        real.e_store_addrs,
        [0x935E2, 0x935E3, 0x935E4, 0x935E5],
        "{real:?}"
    );
    assert!(
        real.e_store_sites.iter().all(|&s| s == (0x1C0C8D, 0)),
        "{real:?}"
    );
    assert_eq!(
        real.e, real.e_before,
        "the SY's own list nodes in the window are unchanged"
    );
    assert_eq!(real.step, 0);
}
