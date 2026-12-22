//! The SY (sample) chip of `sharc-live` (D153): the interrupt-driven pass model.
//!
//! The ORG and PNO chips run one pass by a mailbox write (or one Core1 interrupt) and stop in a
//! poll loop. The SY1SY2 image has no poll loop: its work is the audio interrupt (vector 17), which
//! renders two output frames (`docs/research/sy-pitch-sport3.md`), and its command FIFO is re-armed
//! by the FIFO reset interrupt (vector 13) (`docs/research/sy-smp-audio.md` s2, s3). One *pass* of
//! this model is [`SyModel::isrs_per_pass`] interrupts: the SY takes 1 and both frames are tapped
//! (`sy_rate`); the SMP and `--legacy-sy-two-isrs` take 2 and the first frame of each is tapped.
//! Each interrupt is:
//!
//! | Step | What | Source |
//! |---|---|---|
//! | 1 | up to `DM(0x92180)` queued ARM messages go into the FIFO ring behind a vector-13 interrupt | the DMA that fills the ring: ASSUMED one reset per batch (`sy-smp-audio.md` s3) |
//! | 2 | the 128-word staging buffer of every prepared voice is refilled | stand-in for the external-port DMA chain, D111 `refill`, ASSUMED policy |
//! | 3 | vector 17 is raised and run to its `RTI` | VERIFIED: one ISR is two stereo frames (`sharc-ref` `two_frames`) |
//!
//! The frame is read back from the frame buffer word `DM(0x93590)` points at (default `0x932CA`).
use super::live_bus::BusTap;
use super::live_smp;
use super::sy_service_feed::{self, Ring, CHECKSUM_TEST, SERVICE_LOOP_TOP};
use crate::audio_clock::FRAMES_PER_PASS;
use crate::core::Core;
use std::collections::VecDeque;

/// FIFO reset interrupt (IVT word 52): the handler `0x1C03FD` sets `I0 = 0x93046`.
pub const FIFO_RESET_VECTOR: u8 = 13;
/// Audio interrupt (IVT word 68): the SY1SY2 frame ISR `0x1C05B9`.
pub const AUDIO_VECTOR: u8 = 17;
/// First word of the command FIFO ring (VERIFIED, listing `0x1C0638`).
pub const FIFO_BASE: u32 = 0x9_3046;
/// DMA write index of the FIFO (`DM(0x2400)`, read by the ISR at `0x1C0638`).
pub const FIFO_INDEX: u32 = 0x2400;
/// Default ARM pacing: pairs per audio interrupt for the SY and SMP chips (D275).
/// EMPIRICAL: SY census 10 of 10 voice paced against 6 of 10 unpaced, SMP bit exact (D205);
/// `docs/research/sy-fifo-pace-census.md`. The real ARM pair rate on the SY path is ASSUMED 1.
pub const DEFAULT_PACE: usize = 1;
/// FIFO feeds, at one per audio frame, the live (engine) path delivers in bursts before it paces:
/// the boot command groups need one interrupt (D275), the notes after them need pace 1 (D205).
/// EMPIRICAL (D283): SMP note 60 at 260.9 Hz (261.6 Hz target, -4.6 cents) with a switch at feed
/// 200, 271.2 Hz at feed 100 (too early), `golden-audio.md` s24; the boot log ends before feed ~200.
pub const BOOT_LOG_FEEDS: u64 = 200;
/// Environment variable that restores the pre D283 live path (burst delivery for the whole run).
pub const LEGACY_UNPACED_ENV: &str = "NS4_LLE_LEGACY_UNPACED";

static LEGACY_UNPACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `--legacy-unpaced` (also `NS4_LLE_LEGACY_UNPACED=1`): the live path keeps the burst delivery.
pub fn set_legacy_unpaced(on: bool) {
    LEGACY_UNPACED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the live path runs the pre D283 burst delivery (flag or environment variable).
pub fn legacy_unpaced() -> bool {
    LEGACY_UNPACED.load(std::sync::atomic::Ordering::Relaxed)
        || std::env::var(LEGACY_UNPACED_ENV).is_ok_and(|v| !v.is_empty() && v != "0")
}
/// Maximum pairs the ISR takes per interrupt (`DM(0x92180)`, set by the start-up code).
pub const FIFO_CAP: u32 = 0x9_2180;
/// Voice records: word 0 of voice 0 (VERIFIED `sharc-ref` `script.rs`: the state word is `+0x14`), stride.
pub const REC_BASE: u32 = 0x9_2400;
pub const REC_STRIDE: u32 = 0x38;
/// Voice count. VERIFIED: the frame loop's `LCNTR` (`python tools/check_sy_return.py`).
pub const VOICES: u32 = 56;
/// ARM message address of the Stage A state of voice `k`: `REC_BASE + 0x14 + 0x38 k` (`0x92414`).
/// VERIFIED: `python tools/check_sy_return.py`.
pub const STATE_WORD: u32 = REC_BASE + 0x14;
/// Stage A states the ARM sends (VERIFIED `sy-smp-audio.md` s3).
pub const STATE_IDLE: u32 = 0x1C_07B0;
pub const STATE_RESET: u32 = 0x1C_0794;
pub const STATE_PREPARE: u32 = 0x1C_07CD;
pub const STATE_GO: u32 = 0x1C_084C;
/// Staging buffer base field of a voice record and its length (VERIFIED, `refill.rs`).
pub(crate) const STAGING_FIELD: u32 = 0x2F;
const STAGING_WORDS: u32 = 0x80;
/// ASSUMED (D111): a header word the unpacker accepts, so the ring is fed with control flow only.
pub const STAGING_FILL: u32 = (14 << 19) | 0x40;
/// Frame buffer pointer of the SY image and its first-half address (VERIFIED `sy-smp-audio.md` s4).
pub const FRAME_POINTER: u32 = 0x9_3590;
pub const FRAME_DEFAULT: u32 = 0x9_32CA;
/// Instruction limit of one interrupt (a 56 voice frame is well below).
pub const ISR_MAX_STEPS: u64 = 2_000_000;

/// Counters the `P` reply reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyStats {
    pub isrs: u64,
    pub resets: u64,
    pub pairs: u64,
    pub refills: u64,
}

/// State of the SY chip model beside the core.
#[derive(Debug)]
pub struct SyModel {
    pub isrs_per_pass: u32,
    /// Probe pcs counted inside the audio interrupt and their hit totals (`--probe`).
    pub probes: Vec<u32>,
    pub probe_hits: Vec<u64>,
    /// Register snapshots (`r0..7`, `i0..7`, `l0..1`) taken whenever the first probe pc is reached.
    pub snaps: Vec<String>,
    /// Command FIFO base: `FIFO_BASE` (SY1SY2) or `live_smp::FIFO_BASE` (SMP, no state words,
    /// no staging refill, output read from the post stage ring).
    fifo_base: u32,
    /// Offset the ISR adds to `DM(0x2400)` (`R3`): the index word holds `write address - bias`.
    index_bias: u32,
    /// Word holding the pairs-per-interrupt cap the ISR applies (`FIFO_CAP` for SY1SY2, `live_smp::FIFO_CAP` for SMP).
    cap_addr: u32,
    smp: bool,
    /// ARM pacing: at most this many queued pairs enter the FIFO per audio interrupt (`--fifo-pace`,
    /// D200; default [`DEFAULT_PACE`] (D275); 0 = the whole queue up to the ISR cap, the opt-out).
    pub pace: usize,
    /// `(calls, pace)`: while `pace` is 0 (burst), from the `calls`-th FIFO feed on at most `pace`
    /// pairs enter per interrupt. The boot log groups need the burst, a key's pairs need the pace.
    pace_after: Option<(u64, usize)>,
    /// FIFO feeds so far (one per audio interrupt that ran the feed), for `pace_after`.
    pub(crate) feeds: u64,
    /// SMP ring tap: read the half the pointer does NOT hold on entry (`H 1`, OQ41 ring half test).
    pub other_half: bool,
    /// Bus tap (`B ADDR`, D235): when set, the tapped frame is this DM bus pair instead of the
    /// ring (SMP) or frame buffer (SY). `None` = off, the default.
    pub bus_tap: Option<BusTap>,
    /// Side file of the bus tap (`B ADDR MODE PATH`): the bus frames (f32 little endian L R) go
    /// there and the ring tap goes on, so both are read in the same run.
    pub bus_file: Option<std::fs::File>,
    /// Stereo pairs the SY frame tap sums (`--sy-slots N`, bean `ns4-ciwx`, `sy_slots.rs`): 1 =
    /// the default tap of words 0 and 1 (synth layer A), 3 adds layers B and C.
    pub sy_slots: u32,
    /// Opt-in per-layer tap (bean `ns4-n14d`): when true, each interrupt also records words 2..3
    /// (layer B) and words 4..5 (layer C) into `layer_frames`. Default `false`.
    pub tap_layers: bool,
    /// Opt-in (SMP only, the LLE firmware routing): each interrupt also records the whole ring half
    /// it wrote, as 10 word pairs in `unit_pairs`. Default `false`.
    pub tap_units: bool,
    unit_pairs: Vec<[u32; 2]>,
    /// Opt-in (`--sy-service-feed`): while the audio interrupt waits in the flash service loop,
    /// keep delivering queued pairs (`sy_service_feed.rs`). Default `false`.
    pub service_feed: bool,
    /// Checksum jobs the service feed dropped (`sy_service_feed::skip_checksum`).
    pub checksum_skipped: u64,
    queue: VecDeque<(u32, u32)>,
    staged: [bool; VOICES as usize],
    /// Decoded PCM feeds of the source rings (the unpacker bypassed, `pcm_feed.rs`).
    pub pcm_feeds: Vec<super::pcm_feed::PcmFeed>,
    /// The synthetic header fill of the staging buffers (D111 `refill`). Off when an external-port
    /// chain with a loaded image delivers them (`SyNode::bind_chain_stream`).
    pub staging_refill: bool,
    pub stats: SyStats,
    frames: Vec<[u32; 2]>,
    layer_frames: [Vec<[u32; 2]>; 2],
    error: Option<String>,
}

/// Runs `vector` to its `RTI`; the FIFO reset vector is unmasked for the call (as `sharc-ref irq`).
pub fn run_irq(core: &mut Core, vector: u8, max_steps: u64) -> Result<u64, String> {
    run_irq_probed(core, vector, max_steps, &[], &mut [], &mut Vec::new())
}

/// [`run_irq`] that also counts, per probe pc, how often an instruction at that pc is executed.
pub fn run_irq_probed(
    core: &mut Core,
    vector: u8,
    max_steps: u64,
    probes: &[u32],
    hits: &mut [u64],
    snaps: &mut Vec<String>,
) -> Result<u64, String> {
    run_irq_hooked(core, vector, max_steps, probes, hits, snaps, |_| Ok(()))
}

/// [`run_irq_probed`] with a hook called before every instruction.
fn run_irq_hooked(
    core: &mut Core,
    vector: u8,
    max_steps: u64,
    probes: &[u32],
    hits: &mut [u64],
    snaps: &mut Vec<String>,
    mut hook: impl FnMut(&mut Core) -> Result<(), String>,
) -> Result<u64, String> {
    let saved = core.imask;
    if vector <= 16 {
        core.imask |= 1 << vector;
    }
    if !core.raise_interrupt(vector) {
        core.imask = saved;
        return Err(format!("interrupt {vector} is invalid or in service"));
    }
    let start = core.steps;
    let mut taken = core.servicing().is_some();
    loop {
        if core.steps - start >= max_steps {
            let pc = core.pc;
            return Err(format!(
                "interrupt {vector} not finished in {max_steps} steps (pc {pc:#x})"
            ));
        }
        if let Some(i) = probes.iter().position(|&p| p == core.pc) {
            if let Some(h) = hits.get_mut(i) {
                *h += 1;
            }
            if i == 0 && snaps.len() < 256 {
                let f = |a: &[u32]| {
                    a.iter()
                        .map(|v| format!("{v:x}"))
                        .collect::<Vec<_>>()
                        .join(",")
                };
                snaps.push(format!(
                    "r={};i={};l={}",
                    f(&core.r[..8]),
                    f(&core.i[..8]),
                    f(&core.l[..2])
                ));
            }
        }
        hook(core)?;
        core.step()
            .map_err(|f| format!("fault in interrupt {vector}: {f:?}"))?;
        taken |= core.servicing().is_some();
        if taken && core.servicing().is_none() {
            core.imask = saved;
            return Ok(core.steps - start);
        }
    }
}

impl SyModel {
    pub fn new(isrs_per_pass: u32) -> Self {
        Self {
            isrs_per_pass: isrs_per_pass.max(1),
            probes: Vec::new(),
            probe_hits: Vec::new(),
            snaps: Vec::new(),
            fifo_base: FIFO_BASE,
            index_bias: live_smp::INDEX_BIAS,
            cap_addr: FIFO_CAP,
            smp: false,
            pace: DEFAULT_PACE,
            pace_after: None,
            feeds: 0,
            other_half: false,
            bus_tap: None,
            bus_file: None,
            sy_slots: 1,
            tap_layers: false,
            tap_units: false,
            unit_pairs: Vec::new(),
            service_feed: false,
            checksum_skipped: 0,
            queue: VecDeque::new(),
            staged: [false; VOICES as usize],
            pcm_feeds: Vec::new(),
            staging_refill: true,
            stats: SyStats::default(),
            frames: Vec::new(),
            layer_frames: [Vec::new(), Vec::new()],
            error: None,
        }
    }

    /// The SMP (piano) chip: same interrupt-driven pass, its own FIFO and the ring tap (OQ41).
    pub fn smp(isrs_per_pass: u32) -> Self {
        Self {
            fifo_base: live_smp::FIFO_BASE,
            index_bias: live_smp::INDEX_BIAS,
            cap_addr: live_smp::FIFO_CAP,
            smp: true,
            other_half: false,
            ..Self::new(isrs_per_pass)
        }
    }

    /// Sets the pairs per audio interrupt (`--fifo-pace`; `0` = the whole queue up to the ISR cap).
    pub fn with_pace(mut self, pace: usize) -> Self {
        self.pace = pace;
        self
    }

    /// Delivers every queued pair up to the ISR cap per interrupt (pace 0, the D275 opt-out). The
    /// engine and golden node builders use it for the recorded boot log: its command groups (for
    /// example `DM(0x92518) = 1`, command pairs `0x08000000..`, `DM(0x92518) = 0`, SMP) must arrive in
    /// one interrupt, and delivered one pair at a time the audio ISR does not finish
    /// (`interrupt 17 not finished in 2000000 steps`, pc `0x1c086d` SY, `0x1c0f7f` SMP; EMPIRICAL,
    /// `lle_golden` idle at tick 0, 2026-12-01).
    pub fn unpaced(self) -> Self {
        self.with_pace(0)
    }

    /// The model of a live (engine) SY or SMP node, D283: burst delivery while the boot commands
    /// arrive, then [`DEFAULT_PACE`] pairs per audio frame. Both are counted in passes: the burst
    /// lasts [`BOOT_LOG_FEEDS`] / [`FRAMES_PER_PASS`] passes and a pass takes the same number of
    /// pairs whether the chip serves it in one interrupt (SY, D1149) or two. [`legacy_unpaced`]
    /// keeps the burst for the whole run. Recorded replay nodes use [`Self::unpaced`] directly.
    pub fn live(self) -> Self {
        self.live_with(legacy_unpaced())
    }

    /// [`Self::live`] with the legacy choice given (the testable form).
    pub fn live_with(self, legacy: bool) -> Self {
        if legacy {
            self.unpaced()
        } else {
            let isrs = self.isrs_per_pass.clamp(1, FRAMES_PER_PASS);
            self.unpaced().with_pace_after(
                BOOT_LOG_FEEDS * u64::from(isrs) / u64::from(FRAMES_PER_PASS),
                DEFAULT_PACE * (FRAMES_PER_PASS / isrs) as usize,
            )
        }
    }

    /// Burst delivery until the `calls`-th FIFO feed, then at most `pace` pairs per interrupt
    /// (only with [`Self::unpaced`] or pace 0; a model with its own pace keeps it).
    pub fn with_pace_after(mut self, calls: u64, pace: usize) -> Self {
        self.pace_after = Some((calls, pace));
        self
    }

    /// The pairs-per-interrupt limit of the feed now (0 = burst), see [`Self::with_pace_after`].
    pub fn effective_pace(&self) -> usize {
        match self.pace_after {
            Some((at, p)) if self.pace == 0 && self.feeds >= at => p,
            _ => self.pace,
        }
    }

    /// Sets the offset the ISR adds to `DM(0x2400)` (`--index-bias`; `0` restores the plain address
    /// the SY model stored until the SRU decode, `sharc-sru-model.md` s5).
    /// VERIFIED: the SY1SY2 start-up sets `R3 = 0x80000` (2 of 2 snapshots of `sharc-live --sy --probe 0x1c062c`,
    /// 256 of 256 in `smp-interrupt-rate.md` s4) and `IDP_DMA_I0` is based on the `0x80000`
    /// internal-memory offset (ADSP-214xx HRM section 3, Table 3-2 note; `sharc-sru-model.md` s5).
    pub fn with_index_bias(mut self, bias: u32) -> Self {
        self.index_bias = bias;
        self
    }

    /// Queues one ARM message (an opcode 0 pair: store `value` at DM `addr`). A Stage A state
    /// message also switches the ring refill of its voice (prepare and go on, idle and reset off).
    pub fn send(&mut self, addr: u32, value: u32) {
        if let Some(k) = addr
            .checked_sub(STATE_WORD)
            .filter(|_| !self.smp)
            .filter(|o| o % REC_STRIDE == 0 && o / REC_STRIDE < VOICES)
            .map(|o| o / REC_STRIDE)
        {
            match value {
                STATE_PREPARE | STATE_GO => self.staged[k as usize] = true,
                STATE_IDLE | STATE_RESET => self.staged[k as usize] = false,
                _ => {}
            }
        }
        self.queue.push_back((addr & 0x0FFF_FFFF, value));
    }

    /// Messages not yet in the FIFO.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Voices whose staging buffer is refilled.
    pub fn staged_voices(&self) -> usize {
        self.staged.iter().filter(|s| **s).count()
    }

    /// The first error of the last pass (taken).
    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    /// Frame words `[left, right]` the last pass produced, flattened (two words per frame).
    pub fn level_words(&self) -> Vec<u32> {
        self.frames.iter().flatten().copied().collect()
    }

    /// FIFO reset plus up to `DM(0x92180)` queued pairs written behind it (step 1).
    pub(crate) fn feed_fifo(&mut self, core: &mut Core) -> Result<u64, String> {
        let cap = core.dm_read(self.cap_addr).unwrap_or(0) as usize;
        let mut n = self.queue.len().min(cap);
        let pace = self.effective_pace();
        self.feeds += 1;
        if pace > 0 {
            n = n.min(pace);
        }
        if n == 0 {
            return Ok(0);
        }
        let steps = run_irq(core, FIFO_RESET_VECTOR, ISR_MAX_STEPS)?;
        let mut at = self.fifo_base;
        for (addr, value) in self.queue.drain(..n) {
            let w = core
                .dm_write(at, addr)
                .and_then(|()| core.dm_write(at + 1, value));
            w.map_err(|a| format!("bad FIFO address {a:#x}"))?;
            at += 2;
        }
        core.dm_write(FIFO_INDEX, at.wrapping_sub(self.index_bias))
            .map_err(|a| format!("bad FIFO index address {a:#x}"))?;
        self.stats.resets += 1;
        self.stats.pairs += n as u64;
        Ok(steps)
    }

    /// Refills the staging buffers of the prepared voices (step 2).
    pub(crate) fn refill(&mut self, core: &mut Core) -> Result<(), String> {
        for k in (0..VOICES).filter(|k| self.staging_refill && self.staged[*k as usize]) {
            let base = core
                .dm_read(REC_BASE + REC_STRIDE * k + STAGING_FIELD)
                .unwrap_or(0);
            if base == 0 {
                continue; // before the prepare state ran: no buffer yet
            }
            for w in 0..STAGING_WORDS {
                core.dm_write(base + w, STAGING_FILL)
                    .map_err(|a| format!("refill: bad address {a:#x}"))?;
            }
            self.stats.refills += 1;
        }
        for f in &mut self.pcm_feeds {
            f.apply(core)?;
        }
        Ok(())
    }

    /// One audio frame: FIFO batch, refill, the audio interrupt, the frame read back.
    fn frame(&mut self, core: &mut Core) -> Result<u64, String> {
        let mut steps = self.feed_fifo(core)?;
        self.refill(core)?;
        let mut half = live_smp::ring_half(core);
        if self.smp && self.other_half {
            half = live_smp::other_half(half);
        }
        let feed = self.service_feed && !self.smp;
        let ring = Ring {
            base: self.fifo_base,
            index_word: FIFO_INDEX,
            index_bias: self.index_bias,
        };
        let (queue, fed) = (&mut self.queue, &mut self.stats.pairs);
        let skipped = &mut self.checksum_skipped;
        steps += run_irq_hooked(
            core,
            AUDIO_VECTOR,
            ISR_MAX_STEPS,
            &self.probes,
            &mut self.probe_hits,
            &mut self.snaps,
            |core| {
                if feed && core.pc == SERVICE_LOOP_TOP {
                    *fed += sy_service_feed::append(core, ring, queue)?;
                }
                if feed && core.pc == CHECKSUM_TEST {
                    *skipped += u64::from(sy_service_feed::skip_checksum(core)?);
                }
                Ok(())
            },
        )?;
        self.stats.isrs += 1;
        if let Some(tap) = self.bus_tap {
            let bus = tap.frame(core);
            match &mut self.bus_file {
                Some(f) => {
                    let bytes: Vec<u8> = bus.iter().flat_map(|w| w.to_le_bytes()).collect();
                    if let Err(e) = std::io::Write::write_all(f, &bytes) {
                        self.error.get_or_insert(format!("bus file: {e}"));
                    }
                }
                None => {
                    self.frames.push(bus);
                    return Ok(steps);
                }
            }
        }
        if self.smp {
            if self.tap_units {
                self.unit_pairs.extend(live_smp::ring_unit(core, half));
            }
            self.frames.extend(live_smp::ring_frames(core, half));
            return Ok(steps);
        }
        let p = core.dm_read(FRAME_POINTER).unwrap_or(0);
        let at = if (0x9_0000..0x10_0000).contains(&p) {
            p
        } else {
            FRAME_DEFAULT
        };
        self.tap(core, at, super::sy_slots::tap_pairs);
        // at one interrupt per pass the interrupt's second frame is part of the pass too
        if self.isrs_per_pass == 1 {
            self.tap(core, at, super::sy_slots::tap_packed_pairs);
        }
        Ok(steps)
    }

    /// One output frame at `at`, read by `pairs` (plain or packed slice); layers B and C are the
    /// pairs 2 and 4 words on.
    fn tap(&mut self, core: &mut Core, at: u32, pairs: fn(&mut Core, u32, u32) -> [u32; 2]) {
        self.frames.push(pairs(core, at, self.sy_slots));
        if self.tap_layers {
            self.layer_frames[0].push(pairs(core, at + 2, 1));
            self.layer_frames[1].push(pairs(core, at + 4, 1));
        }
    }

    /// The frames (float bits `[L, R]`) the last pass tapped: one per audio interrupt, two when the
    /// pass is a single interrupt (the second from the packed slice). The bus tap stays at one.
    pub fn frames(&self) -> &[[u32; 2]] {
        &self.frames
    }

    /// Layer B (`layer = 0`, words 2..3) or layer C (`layer = 1`, words 4..5) frames tapped during
    /// the last pass when `tap_layers` is true; empty otherwise.
    pub fn layer_frames(&self, layer: usize) -> &[[u32; 2]] {
        self.layer_frames.get(layer).map_or(&[], Vec::as_slice)
    }

    /// The ring halves the last pass recorded when `tap_units` is true, 10 word pairs each.
    pub fn unit_pairs(&self) -> &[[u32; 2]] {
        &self.unit_pairs
    }

    /// One pass (`isrs_per_pass` frames): `(steps, ok)`; an error is kept for the `P` reply.
    pub fn pass(&mut self, core: &mut Core) -> (u64, bool) {
        self.frames.clear();
        self.layer_frames[0].clear();
        self.layer_frames[1].clear();
        self.unit_pairs.clear();
        let mut steps = 0;
        for _ in 0..self.isrs_per_pass {
            match self.frame(core) {
                Ok(s) => steps += s,
                Err(e) => {
                    self.error.get_or_insert(e);
                    return (steps, false);
                }
            }
        }
        (steps, true)
    }

    /// The `sy=` token of the `P` reply (no spaces).
    pub fn report(&self) -> String {
        let s = self.stats;
        let mut out = format!(
            "sy=isrs:{},resets:{},pairs:{},queued:{},refills:{},staged:{}",
            s.isrs,
            s.resets,
            s.pairs,
            self.queue.len(),
            s.refills,
            self.staged_voices()
        );
        if self.service_feed {
            out.push_str(&format!(",cks_skipped:{}", self.checksum_skipped));
        }
        if !self.probes.is_empty() {
            let list: Vec<String> = self
                .probes
                .iter()
                .zip(&self.probe_hits)
                .map(|(p, h)| format!("{p:x}:{h}"))
                .collect();
            out.push_str(&format!(" ihits={}", list.join(",")));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smp_model_has_its_own_fifo_bias_and_cap_word_the_sy_model_none() {
        let sy = SyModel::new(2);
        assert_eq!(
            (sy.index_bias, sy.cap_addr),
            (live_smp::INDEX_BIAS, FIFO_CAP)
        );
        let smp = SyModel::smp(2);
        assert_eq!(smp.index_bias, live_smp::INDEX_BIAS);
        assert_eq!(smp.cap_addr, live_smp::FIFO_CAP);
        assert_eq!(smp.fifo_base, live_smp::FIFO_BASE);
    }

    #[test]
    fn the_live_model_bursts_the_boot_then_paces_and_the_legacy_choice_never_paces() {
        for smp in [false, true] {
            let mk = || {
                if smp {
                    SyModel::smp(2)
                } else {
                    SyModel::new(2)
                }
            };
            let mut m = mk().live_with(false);
            assert_eq!(m.effective_pace(), 0, "boot commands arrive in bursts");
            m.feeds = BOOT_LOG_FEEDS;
            assert_eq!(
                m.effective_pace(),
                DEFAULT_PACE,
                "paced after the boot log (D283)"
            );
            let mut old = mk().live_with(true);
            old.feeds = 10 * BOOT_LOG_FEEDS;
            assert_eq!(
                old.effective_pace(),
                0,
                "--legacy-unpaced keeps the runaway burst"
            );
        }
    }

    #[test]
    fn a_pace_after_switches_a_burst_model_to_paced_delivery_at_the_given_feed() {
        let mut m = SyModel::smp(2).unpaced().with_pace_after(3, 1);
        assert_eq!(m.effective_pace(), 0, "burst before the switch");
        m.feeds = 2;
        assert_eq!(m.effective_pace(), 0);
        m.feeds = 3;
        assert_eq!(m.effective_pace(), 1, "paced from the switch on");
        let own = SyModel::smp(2).with_pace_after(0, 4);
        assert_eq!(
            own.effective_pace(),
            DEFAULT_PACE,
            "a paced model keeps its pace"
        );
        assert_eq!(SyModel::smp(2).unpaced().effective_pace(), 0);
    }

    #[test]
    fn the_index_bias_is_one_verified_offset_on_both_chips_and_zero_restores_the_plain_index() {
        assert_eq!(SyModel::new(2).index_bias, live_smp::INDEX_BIAS);
        assert_eq!(SyModel::new(2).with_index_bias(0).index_bias, 0);
        let smp = SyModel::smp(2).with_index_bias(0);
        assert_eq!((smp.index_bias, smp.cap_addr), (0, live_smp::FIFO_CAP));
    }

    #[test]
    fn the_service_feed_is_off_by_default_and_the_report_counts_it_only_when_on() {
        let mut m = SyModel::new(1);
        assert!(!m.service_feed);
        assert!(!m.report().contains("cks_skipped"));
        m.service_feed = true;
        m.checksum_skipped = 2;
        assert!(m.report().contains(",cks_skipped:2"), "{}", m.report());
    }

    #[test]
    fn the_report_lists_probe_hits_only_when_probes_are_set() {
        let mut m = SyModel::new(1);
        assert!(!m.report().contains("ihits="));
        m.probes = vec![0x1C_05D7, 0x1C_0B08];
        m.probe_hits = vec![3, 0];
        assert!(
            m.report().ends_with(" ihits=1c05d7:3,1c0b08:0"),
            "{}",
            m.report()
        );
    }
}
