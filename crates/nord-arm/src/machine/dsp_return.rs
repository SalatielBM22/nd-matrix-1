//! DSP to ARM return channel: the three SPI read routines answered natively
//! (`tools/arm_dsp_return.py`).
//!
//! Layers, first hit wins: SY idle voice mask, the DM shadow of every word the ARM itself sent,
//! then 0. The live-chip and initial-image layers of the Python module are NOT ported: `nord-lle`
//! (`ns4-lle5`) installs this source as is, and a live read needs a synchronous call into a DSP
//! node that its tick order (ARM first, DSP after) cannot give (`docs/specs/lle-engine.md`).

use super::flash_dev::{FlashDevice, BANK1, BANK2, BANK_WORDS};
use super::flash_service;
use super::grouper::Message;
use super::Machine;
use std::collections::HashMap;

// Entry points of the three SPI read routines are in `layout.rs` (`spi_read4/2`, `spi_transfer`).
/// ASSUMED: comm index of the SY chip (`PAD`/`COMM_TABLE` order of `tools/arm_emu.py`).
/// Kept consistent with `nord_lle::engine::SY_COMM` by `assumption_cross_checks.rs`; the cited
/// round-30 evidence only verifies comms 0..=2 (`lle-fx-stage-install.md`), not comm 3.
pub const SY_CHIP: u32 = 3;
/// ASSUMED: the decoded `SPI_READN` sites read 1 to 4 words; a larger count falls back.
const READN_MAX: u32 = 4;
/// ASSUMED: SY idle voice mask DM words (`tools/arm_dsp_return.py`, from the oracle run); confirm
/// by reading DM `0x92196` from a SY oracle run with all voices idle.
const IDLE_MASK: u32 = 0x92196;
/// ASSUMED: SY release mask DM words (same source and check as `IDLE_MASK`); the release state
/// `0x1C083C` sets bit `k` (`docs/research/sy-live-chip.md` s2, `dsp-to-arm-return.md`).
const RELEASE_MASK: u32 = 0x9219A;
/// Voice state word the ARM sends to prepare a voice. EMPIRICAL: with a bound sample the live SY
/// moves a voice from this state to `0x1C083C` in the same pass (`golden-audio.md` s8, voice 0
/// `0x1C07B0` to `0x1C083C`), and the ARM then polls the release bit.
const PREPARE_STATE: u32 = 0x1C07CD;
/// Voice state words that leave the release state (go, reset, idle).
const LEAVE_RELEASE_STATES: [u32; 3] = [0x1C084C, 0x1C0794, 0x1C07B0];
/// ASSUMED: SY voice count (`tools/arm_dsp_return.py`). Consistency tested against
/// `nord_sharc::runner::live_sy::VOICES` (also untagged/no standalone firmware check) by
/// `nord-lle/tests/assumption_cross_checks.rs`.
pub const VOICES: u32 = 56;
/// ASSUMED: DM address of the SY voice-state word of voice 0 (`tools/arm_dsp_return.py`).
/// Consistency tested against `nord_sharc::runner::live_sy::STATE_WORD` by
/// `nord-lle/tests/assumption_cross_checks.rs`.
pub const STATE_BASE: u32 = 0x92414;
/// ASSUMED: DM stride between voice-state words, `0x38` (`tools/arm_dsp_return.py`). Consistency
/// tested against `nord_sharc::runner::live_sy::REC_STRIDE` by
/// `nord-lle/tests/assumption_cross_checks.rs`.
pub const STATE_STRIDE: u32 = 0x38;
/// ASSUMED: cites `sy-smp-audio.md` s3 and `live_sy::{STATE_IDLE, STATE_RESET}` (consistency
/// tested by `nord-lle/tests/assumption_cross_checks.rs`), no image-backed check; confirm with a
/// recorded ARM image scan.
pub const IDLE_STATES: [u32; 2] = [0x1C07B0, 0x1C0794];
/// ASSUMED: cites `sy-smp-audio.md` s3 and `live_sy::{STATE_PREPARE, STATE_GO}` (consistency
/// tested by `nord-lle/tests/assumption_cross_checks.rs`), no image-backed check; confirm with a
/// recorded ARM image scan.
pub const BUSY_STATES: [u32; 2] = [0x1C07CD, 0x1C084C];

/// One read the ARM made (kept only while [`DspReturn::log_cap`] is non-zero).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadRec {
    /// Comm index, `u32::MAX` when the transfer routine's object matched no chip.
    pub chip: u32,
    pub address: u32,
    pub count: u32,
    /// True when every word came from a message the ARM sent (or the SY masks); false = answered 0.
    pub known: bool,
    /// Caller of the read routine (`lr`).
    pub lr: u32,
}

/// Return source state.
#[derive(Clone, Debug)]
pub struct DspReturn {
    pub shadow: HashMap<(u32, u32, u32), u32>,
    pub sy_idle: u64,
    /// Voices the model holds in the release state: set by a PREPARE message, cleared by go,
    /// reset or idle. ASSUMED stand-in for the live chip layer of `arm_dsp_return.py` (the ARM
    /// polls the bit inside the tick that sends PREPARE, before the DSP runs, so a live read
    /// cannot see it, `sy-live-chip.md` s1); the real SY needs about one pass for it.
    pub sy_release: u64,
    pub reads: u64,
    /// Most reads to record in [`DspReturn::log`] (0 = off, the default; measurement only).
    pub log_cap: usize,
    pub log: Vec<ReadRec>,
    /// Sample flash per chip (comm index), opt-in ([`DspReturn::attach_flash`]).
    pub flash: HashMap<u32, FlashDevice>,
    /// Words the emulated flash read service staged, per chip (see [`DspReturn::serve`]).
    pub served: u64,
    /// Checksum jobs the ARM started ([`CKS_GO`]) behind an attached flash.
    pub cks_jobs: u64,
    seen: usize,
}

/// DM words of the DSP flash read service (SY listing `0x1C08DB`): claim, address, count, staging.
/// VERIFIED (listing, `docs/research/sy-flash-bus-hunt.md` s1).
pub const SVC_CLAIM: u32 = 0x93DF6;
pub const SVC_ADDR: u32 = 0xB6000;
pub const SVC_COUNT: u32 = 0xB6001;
pub const SVC_STAGING: u32 = 0x93FF7;
/// DM word of the DSP checksum job (`0x1C08C8`: a non-zero word calls `0x1C09A9`, which writes 0 back
/// at `0x1C09BF` before it reads the list at `DM(0xB6511)`). VERIFIED: SY listing `sy2.lst`.
pub const CKS_GO: u32 = 0xB6510;
/// Largest count one service request stages. ASSUMED limit (the staging ring is 128 words).
pub const SVC_MAX: u32 = 128;
/// Words one flash window read may ask for. ASSUMED limit.
const FLASH_READ_MAX: u32 = 64;

impl Default for DspReturn {
    fn default() -> Self {
        Self {
            shadow: HashMap::new(),
            sy_idle: (1u64 << VOICES) - 1,
            sy_release: 0,
            reads: 0,
            log_cap: 0,
            log: Vec::new(),
            flash: HashMap::new(),
            served: 0,
            cks_jobs: 0,
            seen: 0,
        }
    }
}

/// `(core, DM word)` of a DSP address as the ARM sends it (PNO/ORG alias, bit 23 = core 2).
pub fn resolve(chip: u32, address: u32) -> (u32, u32) {
    if (0x2800_0000..0x2C00_0000).contains(&address) && (chip == 1 || chip == 2) {
        return (
            if address & 0x80_0000 != 0 { 2 } else { 1 },
            (address & 0x7F_FFFF) >> 2,
        );
    }
    (0, address)
}

impl DspReturn {
    /// Puts a flash device behind chip `chip` (3 = SY, 4 = SMP): its bank 1 window reads and the
    /// read service answer from it.
    pub fn attach_flash(&mut self, chip: u32, dev: FlashDevice) {
        self.flash.insert(chip, dev);
    }

    /// The DSP read service (`0x1C08DB`) as the ARM sees it: a count written to
    /// [`SVC_COUNT`] while the bus is claimed stages that many flash words from the address in
    /// [`SVC_ADDR`] at [`SVC_STAGING`] and clears the count. ASSUMED: it completes at once (the
    /// DSP needs its next audio pass, `docs/research/golden-audio.md` s20).
    fn serve(&mut self, chip: u32) {
        let Some(svc) = flash_service::of_chip(chip) else {
            return;
        };
        let at = |s: &Self, dm: u32| s.shadow.get(&(chip, 0, dm)).copied().unwrap_or(0);
        let (addr, n) = (at(self, svc.addr), at(self, svc.count));
        let claimed = svc.claim.is_none_or(|c| at(self, c) != 0);
        if !claimed || n == 0 || n > SVC_MAX {
            return;
        }
        let Some(dev) = self.flash.get(&chip) else {
            return;
        };
        // EMPIRICAL: two flash halfwords per staged word, first in the high half (the DSP
        // advances the flash address by 2 per word, `0x1C093B..0x1C093E`, and the ARM unpack loop
        // `0xC004B1A0` stores each word as 4 bytes, most significant first); the order is checked
        // by the sample loader test, not by a recording.
        let words: Vec<u32> = (0..n)
            .map(|k| {
                let a = addr.wrapping_add(2 * k);
                (dev.array_word(a) << 16) | (dev.array_word(a.wrapping_add(1)) & 0xFFFF)
            })
            .collect();
        for (k, w) in words.into_iter().enumerate() {
            self.shadow.insert((chip, 0, svc.staging + k as u32), w);
        }
        self.shadow.insert((chip, 0, svc.count), 0);
        self.served += u64::from(n);
    }

    pub fn observe(&mut self, m: &Message) {
        let chip = m.comm as u32;
        if let Some(dev) = self.flash.get_mut(&chip) {
            dev.message(m.word1, m.word2);
        }
        if m.path == 2 {
            let (core, dm) = resolve(chip, m.word1);
            self.shadow.insert((chip, core, dm), m.word2);
        } else {
            self.shadow.insert((chip, 0, m.word1), m.word2);
            if flash_service::of_chip(chip).is_some_and(|v| v.count == m.word1) {
                self.serve(chip);
            }
            let go = flash_service::of_chip(chip).map(|v| v.cks_go);
            if go == Some(m.word1) && m.word2 != 0 && self.flash.contains_key(&chip) {
                // the DSP clears the go word at once (SY `0x1C09BF`, SMP `0x9D9C`); the job
                // itself is not modelled
                self.shadow.insert((chip, 0, m.word1), 0);
                self.cks_jobs += 1;
            }
            let off = m.word1.wrapping_sub(STATE_BASE);
            if chip == SY_CHIP && off.is_multiple_of(STATE_STRIDE) && off / STATE_STRIDE < VOICES {
                let bit = 1u64 << (off / STATE_STRIDE);
                if IDLE_STATES.contains(&m.word2) {
                    self.sy_idle |= bit;
                } else if BUSY_STATES.contains(&m.word2) {
                    self.sy_idle &= !bit;
                }
                if m.word2 == PREPARE_STATE {
                    self.sy_release |= bit;
                } else if LEAVE_RELEASE_STATES.contains(&m.word2) {
                    self.sy_release &= !bit;
                }
            }
        }
    }

    /// Observe the messages logged since the last call (`log` is the bus message log).
    pub fn sync(&mut self, log: &[Message]) {
        for m in &log[self.seen.min(log.len())..] {
            self.observe(m);
        }
        self.seen = log.len();
    }

    /// Drops the flash bus traffic (bank 1 / bank 2 stores) of chips with a flash from `log`
    /// once it holds more than `keep` messages, after the device has seen it. A boot that scans
    /// the flash sends one latch and one command per block, which would fill the bus message cap
    /// and hide later commands from the device. Returns the messages dropped. ASSUMED harmless
    /// for a boot-only probe: the flash is modelled here, so the DSP need not replay them.
    pub fn compact(&mut self, log: &mut Vec<Message>, keep: usize) -> usize {
        self.sync(log);
        if log.len() <= keep || self.flash.is_empty() {
            return 0;
        }
        let before = log.len();
        log.retain(|m| {
            let a = m.word1 & 0x0FFF_FFFF;
            let bus = (BANK1..BANK1 + BANK_WORDS).contains(&a)
                || (BANK2..BANK2 + BANK_WORDS).contains(&a);
            !(bus && m.path != 2 && self.flash.contains_key(&(m.comm as u32)))
        });
        self.seen = log.len();
        before - log.len()
    }

    /// Called when the machine drains its port log.
    pub fn reset_seen(&mut self) {
        self.seen = 0;
    }

    fn mask_word(&self, dm: u32) -> Option<u32> {
        if (IDLE_MASK..IDLE_MASK + 2).contains(&dm) {
            Some((self.sy_idle >> (32 * (dm - IDLE_MASK))) as u32)
        } else if (RELEASE_MASK..RELEASE_MASK + 2).contains(&dm) {
            Some((self.sy_release >> (32 * (dm - RELEASE_MASK))) as u32)
        } else {
            None
        }
    }

    fn word(&self, chip: u32, core: u32, dm: u32) -> u32 {
        if chip == SY_CHIP {
            if let Some(w) = self.mask_word(dm) {
                return w;
            }
        }
        self.shadow.get(&(chip, core, dm)).copied().unwrap_or(0)
    }

    pub fn knows(&self, chip: u32, address: u32) -> bool {
        let (core, dm) = resolve(chip, address);
        (chip == SY_CHIP && self.mask_word(dm).is_some())
            || self.shadow.contains_key(&(chip, core, dm))
    }

    /// Fill `out` with the words at `address` (no allocation).
    pub fn read(&mut self, chip: u32, address: u32, out: &mut [u32]) {
        self.reads += 1;
        let (core, dm) = resolve(chip, address);
        for (k, w) in out.iter_mut().enumerate() {
            *w = self.word(chip, core, dm.wrapping_add(k as u32));
        }
    }
}

impl Machine {
    /// Replace the three SPI read routines by answers from [`DspReturn`].
    pub fn install_dsp_return(&mut self) {
        self.dsp_return = Some(DspReturn::default());
        let l = self.layout;
        for pc in [l.spi_read4, l.spi_read2, l.spi_transfer] {
            self.add_hook(pc, super::Hook::DspRead);
        }
    }

    /// Opt-in: also answer the one-word SPI read at `pc` (`0xC0011B60` in OS v1.66) from
    /// [`DspReturn`]. Without it that routine reads the raw SPI model, which holds no DSP state:
    /// the Master Clock position the arpeggiator reads (`pump-clock-writer.md`) never moves.
    /// VERIFIED (run): `lle_engine_run --arm-count 0xC0011B60` counts 1,000 calls in 4,000 ticks
    /// with `DspReturn::reads` 0. Needs `install_dsp_return` first (returns `false` otherwise).
    pub fn install_dsp_word_read(&mut self, pc: u32) -> bool {
        if self.dsp_return.is_none() {
            return false;
        }
        self.add_hook(pc, super::Hook::DspReadWord);
        true
    }

    /// `r1` = comm, `r2` = the ARM's DSP address, `r3` = where the one word goes; returns 0.
    pub(crate) fn dsp_read_word(&mut self, pc: u32) {
        let mut src = self.dsp_return.take().expect("installed");
        // as `dsp_read`: a message posted earlier in this tick must be visible to the read
        src.compact(&mut self.bus.messages, super::sysbus::MESSAGE_CAP / 2);
        let (chip, address, dst) = (self.cpu.r[1], self.cpu.r[2], self.cpu.r[3]);
        let mut w = [0u32; 1];
        src.read(chip, address, &mut w);
        if src.log.len() < src.log_cap {
            src.log.push(ReadRec {
                chip,
                address,
                count: 1,
                known: src.knows(chip, address),
                lr: self.cpu.r[14],
            });
        }
        self.dsp_return = Some(src);
        let args = [self.cpu.r[0], chip, address, dst];
        let e = self.hit_counts.entry(pc).or_insert((0, args));
        *e = (e.0 + 1, args);
        self.bus.mem.write32(dst, w[0]);
        self.cpu.r[0] = 0;
        self.return_to_lr();
    }

    /// Run the read routine at `pc` in place of the firmware code.
    pub(crate) fn dsp_read(&mut self, pc: u32) {
        let args = [self.cpu.r[0], self.cpu.r[1], self.cpu.r[2], self.cpu.r[3]];
        let e = self.hit_counts.entry(pc).or_insert((0, args));
        *e = (e.0 + 1, args);
        let mut src = self.dsp_return.take().expect("installed");
        src.compact(&mut self.bus.messages, super::sysbus::MESSAGE_CAP / 2);
        let r = self.cpu.r;
        let (read4, readn) = (self.layout.spi_read4, self.layout.spi_transfer);
        let (chip, address, count, dst) = if pc == readn {
            let chip = (0..5u32)
                .find(|c| self.bus.mem.read32(self.layout.comm_table + 4 + 4 * c) == r[0])
                .unwrap_or(u32::MAX);
            let dst = self.bus.mem.read32(r[13]);
            (chip, r[2], r[3], dst)
        } else {
            (r[1], r[2], if pc == read4 { 4 } else { 2 }, r[3])
        };
        let window = pc == readn
            && count > 0
            && count <= FLASH_READ_MAX
            && FlashDevice::in_window(address)
            && src.flash.contains_key(&chip);
        let max = if src.flash.contains_key(&chip) {
            FLASH_READ_MAX
        } else {
            READN_MAX
        };
        let ok = pc != readn
            || window
            || (chip < 5 && count > 0 && count <= max && src.knows(chip, address));
        if src.log.len() < src.log_cap {
            let known = (0..count.min(4)).all(|k| src.knows(chip, address.wrapping_add(4 * k)));
            src.log.push(ReadRec {
                chip,
                address,
                count,
                known,
                lr: r[14],
            });
        }
        if ok {
            let mut words = [0u32; FLASH_READ_MAX as usize];
            let words = &mut words[..count.min(FLASH_READ_MAX) as usize];
            if window {
                let dev = src.flash.get_mut(&chip).expect("checked");
                *dev.callers.entry(r[14]).or_insert(0) += 1;
                for (k, w) in words.iter_mut().enumerate() {
                    *w = dev.read(address.wrapping_add(k as u32));
                }
            } else {
                src.read(chip, address, words);
            }
            for (k, w) in words.iter().enumerate() {
                self.bus.mem.write32(dst.wrapping_add(4 * k as u32), *w);
            }
        } else if pc == readn && dst != 0 {
            self.bus.mem.write32(dst, 0);
        }
        self.dsp_return = Some(src);
        self.cpu.r[0] = 0;
        self.return_to_lr();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_read_hook_answers_from_the_shadow_and_returns_to_the_caller() {
        let mut m = Machine::new();
        assert!(
            !m.install_dsp_word_read(0xC000_0000),
            "no return source yet"
        );
        m.install_dsp_return();
        assert!(m.install_dsp_word_read(0xC000_0000));
        m.bus.mem.map(0x9000_0000, 0x1000);
        m.write32(0x9000_0100, 0xFFFF);
        if let Some(r) = m.dsp_return.as_mut() {
            r.log_cap = 4;
            r.shadow.insert((1, 1, 0xB_0164), 0x0123_4500);
        }
        // the ARM's view of PNO core 1 DM(0xB0164) is byte address 0x282C0590
        m.cpu.r[..4].copy_from_slice(&[0x55, 1, 0x282C_0590, 0x9000_0100]);
        m.cpu.r[14] = 0xC000_1235;
        m.cpu.r[15] = 0xC000_0000;
        assert!(m.run_hook(0xC000_0000));
        assert_eq!(m.read32(0x9000_0100), 0x0123_4500);
        assert_eq!(
            (m.cpu.r[0], m.cpu.r[15], m.cpu.thumb),
            (0, 0xC000_1234, true)
        );
        let r = m.dsp_return.as_ref().unwrap();
        assert_eq!((r.reads, r.log.len(), r.log[0].known), (1, 1, true));
        assert_eq!(
            m.hit_counts[&0xC000_0000].0, 1,
            "the hook counts its entries"
        );
    }

    #[test]
    fn the_word_read_hook_sees_a_message_posted_in_the_same_tick() {
        let mut m = Machine::new();
        m.install_dsp_return();
        assert!(m.install_dsp_word_read(0xC000_0000));
        m.bus.mem.map(0x9000_0000, 0x1000);
        // posted by the ARM, not yet observed by the return source
        m.bus.messages.push(msg(2, 1, 0x282C_0590, 0x0555_0000));
        m.cpu.r[..4].copy_from_slice(&[0, 1, 0x282C_0590, 0x9000_0100]);
        m.cpu.r[14] = 0xC000_1235;
        assert!(m.run_hook(0xC000_0000));
        assert_eq!(m.read32(0x9000_0100), 0x0555_0000);
    }

    #[test]
    fn the_spi_read_hook_counts_its_entries() {
        let mut m = Machine::new();
        m.install_dsp_return();
        m.bus.mem.map(0x9000_0000, 0x1000);
        let pc = m.layout.spi_read4;
        m.add_hook(pc, crate::machine::Hook::DspRead);
        m.cpu.r[..4].copy_from_slice(&[0, 1, 0x282C_0590, 0x9000_0100]);
        m.cpu.r[14] = 0xC000_1235;
        assert!(m.run_hook(pc));
        assert_eq!(m.hit_counts[&pc].0, 1);
    }

    #[test]
    fn resolve_maps_the_alias_to_core_and_word() {
        assert_eq!(resolve(1, 0x2800_0010), (1, 4));
        assert_eq!(resolve(2, 0x2880_0010), (2, 4));
        assert_eq!(resolve(3, 0x92196), (0, 0x92196));
    }

    fn msg(path: u8, comm: u8, word1: u32, word2: u32) -> Message {
        Message {
            path,
            comm,
            word1,
            word2,
            pc: 0,
            age: 0,
        }
    }

    #[test]
    fn the_checksum_go_word_is_cleared_at_once_behind_a_flash_only() {
        let mut r = DspReturn::default();
        let go = msg(1, 3, CKS_GO, 1);
        r.observe(&go);
        assert_eq!(
            r.shadow[&(3, 0, CKS_GO)],
            1,
            "no flash: the word stays as sent"
        );
        assert_eq!(r.cks_jobs, 0);
        r.attach_flash(3, FlashDevice::sy());
        r.observe(&go);
        assert_eq!(r.shadow[&(3, 0, CKS_GO)], 0, "the DSP writes 0 at 0x1C09BF");
        assert_eq!(r.cks_jobs, 1);
        r.observe(&msg(1, 3, CKS_GO, 0));
        assert_eq!(r.cks_jobs, 1, "a zero word starts no job");
    }

    #[test]
    fn shadow_and_sy_mask_follow_the_arm_messages() {
        let mut r = DspReturn::default();
        // PNO (comm 1) path 2 write, then a SY (comm 3) path 1 state message of voice 1
        let log = [
            msg(2, 1, 0x2800_0010, 0xAA55),
            msg(1, 3, STATE_BASE + STATE_STRIDE, 0x1C07CD),
        ];
        r.sync(&log);
        let mut w = [0u32; 1];
        r.read(1, 0x2800_0010, &mut w);
        assert_eq!(w, [0xAA55]);
        assert!(r.knows(1, 0x2800_0010) && !r.knows(1, 0x2800_0014));
        let mut mask = [0u32; 2];
        r.read(SY_CHIP, IDLE_MASK, &mut mask);
        assert_eq!(mask, [0xFFFF_FFFD, 0x00FF_FFFF]);
        r.sync(&log); // same log again: nothing is observed twice
        assert_eq!(r.shadow.len(), 2);
    }

    #[test]
    fn a_prepared_voice_raises_its_release_bit_until_go_reset_or_idle() {
        let mut r = DspReturn::default();
        let state = |k: u32, w: u32| msg(1, 3, STATE_BASE + STATE_STRIDE * k, w);
        let mut mask = [0u32; 2];
        r.read(SY_CHIP, RELEASE_MASK, &mut mask);
        assert_eq!(mask, [0, 0], "nothing prepared: no voice in release");
        r.observe(&state(0, 0x1C07CD));
        r.observe(&state(33, 0x1C07CD));
        r.read(SY_CHIP, RELEASE_MASK, &mut mask);
        assert_eq!(
            mask,
            [1, 1 << 1],
            "voices 0 and 33 (word 1 bit 1) reached release"
        );
        r.observe(&state(0, 0x1C084C));
        r.read(SY_CHIP, RELEASE_MASK, &mut mask);
        assert_eq!(mask, [0, 1 << 1], "go leaves the release state");
        r.observe(&state(33, 0x1C0794));
        r.read(SY_CHIP, RELEASE_MASK, &mut mask);
        assert_eq!(mask, [0, 0], "reset clears");
    }

    #[test]
    fn the_read_log_is_off_by_default_and_records_unknown_reads_when_on() {
        let mut m = Machine::new();
        m.install_dsp_return();
        let run = |m: &mut Machine| {
            m.cpu.r = [0; 16];
            m.cpu.r[1] = 1;
            m.cpu.r[2] = 0x2800_0040;
            m.cpu.r[3] = 0x2000;
            m.cpu.r[14] = 0xC000_0100;
            m.cpu.r[15] = Machine::new().layout.spi_read4;
            m.run(1, 0xC000_0100, None);
        };
        run(&mut m);
        assert!(m.dsp_return.as_ref().unwrap().log.is_empty());
        m.dsp_return.as_mut().unwrap().log_cap = 8;
        run(&mut m);
        let log = &m.dsp_return.as_ref().unwrap().log;
        assert_eq!(log.len(), 1);
        assert_eq!(
            (
                log[0].chip,
                log[0].address,
                log[0].count,
                log[0].known,
                log[0].lr
            ),
            (1, 0x2800_0040, 4, false, 0xC000_0100)
        );
    }

    #[test]
    fn flash_commands_reach_the_device_and_the_read_service_stages_its_words() {
        let mut r = DspReturn::default();
        r.attach_flash(SY_CHIP, FlashDevice::sy());
        r.flash
            .get_mut(&SY_CHIP)
            .unwrap()
            .array
            .insert((3 << 24) | 5, 0xAB);
        r.flash
            .get_mut(&SY_CHIP)
            .unwrap()
            .array
            .insert((3 << 24) | 6, 0xCD);
        // a count without the bus claim stages nothing
        r.observe(&msg(1, 3, SVC_ADDR, (3 << 24) | 5));
        r.observe(&msg(1, 3, SVC_COUNT, 2));
        assert_eq!(r.served, 0);
        r.observe(&msg(1, 3, SVC_CLAIM, 1));
        r.observe(&msg(1, 3, SVC_COUNT, 2));
        let mut w = [0u32; 3];
        r.read(SY_CHIP, SVC_STAGING, &mut w);
        // two halfwords per word, the first in the high half; the second word starts 2 later
        assert_eq!((w, r.served), ([0x00AB_00CD, 0xFFFF_FFFF, 0], 2));
        let mut c = [9u32; 1];
        r.read(SY_CHIP, SVC_COUNT, &mut c);
        assert_eq!(
            c,
            [0],
            "the DSP clears the count when it has served the request"
        );
        // bank 2 / bank 1 stores reach the device of the chip they are addressed to only
        r.observe(&msg(1, 3, 0x0800_0000, 0x8001));
        r.observe(&msg(1, 4, 0x0800_0000, 0x8002));
        assert_eq!(r.flash[&SY_CHIP].latch, 1);
    }

    #[test]
    fn the_smp_read_service_needs_no_claim_and_stages_at_0x96000() {
        let mut r = DspReturn::default();
        r.attach_flash(4, FlashDevice::smp());
        let dev = r.flash.get_mut(&4).unwrap();
        dev.array.insert(0x7E, 0x1234);
        dev.array.insert(0x7F, 0x5678);
        r.observe(&msg(1, 4, flash_service::SMP.addr, 0x7E));
        r.observe(&msg(1, 4, flash_service::SMP.count, 1));
        let mut w = [0u32; 1];
        r.read(4, flash_service::SMP.staging, &mut w);
        assert_eq!((w, r.served), ([0x1234_5678], 1));
    }

    #[test]
    fn compact_drops_only_flash_bus_stores_of_chips_with_a_device() {
        let mut r = DspReturn::default();
        r.attach_flash(SY_CHIP, FlashDevice::sy());
        let mut log = vec![
            msg(1, 3, 0x0400_0000, 0xF0),
            msg(1, 3, 0x0800_0010, 0x8000),
            msg(1, 3, 0x9_3DF6, 1),
            msg(1, 4, 0x0400_0000, 0xF0),
        ];
        assert_eq!(
            r.compact(&mut log, 10),
            0,
            "below the keep size nothing goes"
        );
        assert_eq!(r.compact(&mut log, 1), 2);
        assert_eq!(log.len(), 2);
        assert_eq!(r.flash[&SY_CHIP].log.len(), 2, "the device saw them first");
        assert_eq!(r.compact(&mut log, 1), 0, "and nothing is observed twice");
    }

    #[test]
    fn a_window_read_is_answered_by_the_device_and_counted_by_caller() {
        let mut m = Machine::new();
        m.install_dsp_return();
        let mut dev = FlashDevice::sy();
        dev.array.insert(3, 0x77);
        m.dsp_return.as_mut().unwrap().attach_flash(3, dev);
        m.bus.mem.map(0x9000_0000, 0x1000);
        m.bus.mem.map(0xC000_0000, 0x1000);
        m.cpu.r = [0; 16];
        m.cpu.r[0] = 0x9000_0100;
        m.bus
            .mem
            .write32(m.layout.comm_table + 4 + 4 * 3, 0x9000_0100);
        m.cpu.r[2] = 0x0400_0000 + 2;
        m.cpu.r[3] = 3;
        m.cpu.r[13] = 0x9000_0800;
        m.bus.mem.write32(0x9000_0800, 0x9000_0900);
        m.cpu.r[14] = 0xC000_0100;
        m.cpu.r[15] = m.layout.spi_transfer;
        m.run(1, 0xC000_0100, None);
        let got: Vec<u32> = (0..3)
            .map(|k| m.bus.mem.read32(0x9000_0900 + 4 * k))
            .collect();
        assert_eq!(got, [0xFFFF, 0x77, 0xFFFF], "erased, programmed, erased");
        assert_eq!(
            m.dsp_return.as_ref().unwrap().flash[&3].callers[&0xC000_0100],
            1
        );
    }

    #[test]
    fn read4_stub_returns_to_the_caller_and_counts() {
        let mut m = Machine::new();
        m.install_dsp_return();
        m.cpu.r = [0; 16];
        m.cpu.r[1] = 1;
        m.cpu.r[2] = 0x2800_0000;
        m.cpu.r[3] = 0x2000;
        m.cpu.r[14] = 0xC000_0100;
        m.cpu.r[15] = Machine::new().layout.spi_read4;
        m.run(1, 0xC000_0100, None);
        assert_eq!(m.cpu.r[15], 0xC000_0100);
        assert_eq!(m.bus.mem.read32(0x200C), 0);
        assert_eq!(m.dsp_return.as_ref().unwrap().reads, 1);
    }
}
