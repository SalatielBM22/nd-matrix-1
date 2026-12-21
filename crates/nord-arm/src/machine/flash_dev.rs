//! The sample flash behind the SY / SMP external bus, seen from the ARM (`docs/research/golden-audio.md`
//! s21; port and extension of `tools/arm_flash_model.py`).
//!
//! The ARM reaches the flash only through the DSP: writes are port messages (bank 2 latch at
//! `0x0800_0000 + a`, bank 1 command or data at `0x0400_0000 + a`), reads are SPI reads of the
//! DSP address space in the bank 1 window (`DspReturn`), and bulk reads can go through the DSP's
//! flash read service (`DM(0xB6000)` address, `DM(0xB6001)` count, data at `DM(0x93FF7..)`, SY
//! listing `0x1C08DB`; emulated by `DspReturn::serve`).
//!
//! | Item | Value | Source | Tag |
//! |---|---|---|---|
//! | bank bases `0x0400_0000`, `0x0800_0000`, `0x0C00_0000`, 24 address bits | SY listing `0x1C08E9`, `0x1C08F1`; ARM bus routines `0xC004AD04`, `0xC004AE74` | boot message log | VERIFIED |
//! | commands `0xF0` reset, `0x90` autoselect, `0x98` CFI query, `0xAA` / `0x55` unlock | boot log of both chips | `flash_dev` tests, `tests/sy_flash_ffs.rs` | VERIFIED |
//! | `0xFF` reset, `0xA0` program | standard AMD / Intel codes, never sent by the boot | none | ASSUMED |
//! | index to address: `a = (i & 15) \| (lane << 4) \| ((i & !15) << shift)`, shift 2 SY, 3 SMP, lanes `1 << shift` | boot reads of index `0x10..0x14` at `0x40..0x44`, `0x1F` at `0x4F`, `0x20..0x2B` at `0x80..0x8B`; lane probes `0x10` apart (SY 4, SMP 8) | `tests/sy_flash_ffs.rs` | VERIFIED (addresses); lanes are chips: ASSUMED |
//! | autoselect words by plain offset `0, 1, 0xE, 0xF` | ARM probe `0xC0023588` (listing `0xC0023814..0xC0023A44`) | listing | VERIFIED (offsets, accepted sets); the chip's own values ASSUMED |
//! | flash word address = `latch << 24 \| (a & 0xFFFFFF)` | SMP page routine (`SmpFlash`) | listing | VERIFIED for the SMP, ASSUMED for the SY |
//! | CFI geometry (size, erase blocks, timings) | JEDEC layout, no data sheet locally | none | ASSUMED |
use super::flash_backing::FlashBacking;
use std::collections::HashMap;
use std::sync::Arc;

pub const BANK1: u32 = 0x0400_0000;
pub const BANK2: u32 = 0x0800_0000;
/// Words of one bank window (24 address bits).
pub const BANK_WORDS: u32 = 0x0100_0000;
/// Autoselect words by plain word offset. The ARM probe (`0xC0023588`) reads offsets 0, 1, `0xE`,
/// `0xF`; it accepts manufacturer `0x89`, `0x01` or `0xC2`, then device byte `0x7E`, `0x4F` or
/// `0xD7`, and for `0x7E` a family byte at `0xE` of `0x12, 0x13, 0x21, 0x22, 0x23, 0x28` or `0x48`
/// (listing). Any other family byte selects an unsupported-device class whose init returns 1
/// ("Sample Flash Error / Init fail", run). VERIFIED: the accepted sets. ASSUMED: the real chip's
/// values; `0x01 / 0x7E / 0x22 / 0x01` is the first accepted combination tried, and the driver
/// then sizes the flash from the CFI table.
pub const AUTOSELECT: [(u32, u32); 4] = [(0, 0x01), (1, 0x7E), (0xE, 0x22), (0xF, 0x01)];
/// First CFI word the ARM reads after `0x98` (EMPIRICAL, boot run).
/// Commands logged per device. ASSUMED report limit.
const LOG_CAP: usize = 8192;
/// Array read log limit (the block header scan alone reads 8192 words). ASSUMED report limit.
const ARRAY_LOG_CAP: usize = 1 << 17;

/// Device mode set by the last command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Array,
    Query,
    Autoselect,
}

/// One flash chip: command state, upper address latch and a sparse word array.
#[derive(Clone, Debug)]
pub struct FlashDevice {
    /// `log2` of the device size in bytes in the CFI table. ASSUMED 26 (64 MiB).
    pub size_log2: u32,
    /// Address shift of the ARM driver's index to address map (SY 2, SMP 3; module table).
    pub shift: u32,
    /// Chips (address lanes of `0x10` words) that answer the CFI query. ASSUMED all `1 << shift`.
    pub lanes: u32,
    pub mode: Mode,
    pub latch: u32,
    /// Flash word address to word. Missing words read as erased ([`ERASED`]).
    pub array: HashMap<u32, u32>,
    /// `(kind, address, value)`: `0` command, `1` latch.
    pub log: Vec<(u8, u32, u32)>,
    /// Reads by mode: array, query, autoselect.
    pub reads: [u64; 3],
    /// Array words the ARM read through the bank 1 window.
    pub array_reads: Vec<u32>,
    /// Reads by the ARM return address of the SPI read routine (who scans the flash).
    pub callers: std::collections::BTreeMap<u32, u64>,
    /// Commands written to bank 1, by value (a program, erase or unknown command shows here).
    pub cmd_hist: std::collections::BTreeMap<u32, u64>,
    /// Highest flash word address an array read reached.
    pub max_read: u32,
    program_next: bool,
    /// Read-only words behind the sparse array (opt-in, `NS4_LLE_FLASH_IMAGE`; `None` keeps the
    /// erased read of a word nobody wrote).
    pub backing: Option<Arc<dyn FlashBacking>>,
}

/// Erased flash word. ASSUMED all ones in 16 bits.
pub const ERASED: u32 = 0xFFFF;

impl FlashDevice {
    /// A device whose index to address map shifts by `shift` ([`FlashDevice::sy`], [`FlashDevice::smp`]).
    pub fn new(shift: u32) -> Self {
        Self {
            size_log2: 26,
            shift,
            lanes: 1 << shift,
            mode: Mode::Array,
            latch: 0,
            array: HashMap::new(),
            log: Vec::new(),
            reads: [0; 3],
            array_reads: Vec::new(),
            callers: std::collections::BTreeMap::new(),
            max_read: 0,
            cmd_hist: std::collections::BTreeMap::new(),
            program_next: false,
            backing: None,
        }
    }

    /// Whether a DSP address is in the bank 1 read window.
    /// The SY flash (shift 2: command word `0x145`, CFI at `0x40`).
    pub fn sy() -> Self {
        Self::new(2)
    }

    /// The SMP flash (shift 3: command word `0x285`, CFI at `0x80`).
    pub fn smp() -> Self {
        Self::new(3)
    }

    pub fn in_window(address: u32) -> bool {
        (BANK1..BANK1 + BANK_WORDS).contains(&address)
    }

    /// One port message to this chip (opcode 0 store, low 28 bits of `word1` = DSP address).
    pub fn message(&mut self, word1: u32, value: u32) {
        let a = word1 & 0x0FFF_FFFF;
        if (BANK2..BANK2 + BANK_WORDS).contains(&a) {
            // bit 15 is a flag (the ARM writes `0x8000 | upper`), bits 6..0 the upper address byte
            self.latch = value & 0x7F;
            self.note(1, a - BANK2, value);
        } else if (BANK1..BANK1 + BANK_WORDS).contains(&a) {
            self.command(a - BANK1, value & 0xFFFF);
        }
    }

    fn note(&mut self, kind: u8, a: u32, v: u32) {
        if self.log.len() < LOG_CAP {
            self.log.push((kind, a, v));
        }
    }

    fn command(&mut self, a: u32, v: u32) {
        self.note(0, a, v);
        *self.cmd_hist.entry(v).or_insert(0) += 1;
        if self.program_next {
            self.array.insert(self.flash_addr(a), v);
            self.program_next = false;
            return;
        }
        match v {
            0xF0 | 0xFF => self.mode = Mode::Array,
            0x98 => self.mode = Mode::Query,
            0x90 => self.mode = Mode::Autoselect,
            0xA0 => self.program_next = true,
            _ => {}
        }
    }

    /// Index of the ARM driver's CFI word at window offset `a`, or `None` when `a` is in no chip
    /// lane. The driver maps index `i` of lane `n` to `a = (i & 15) | (n << 4) | ((i & !15) << shift)`
    /// (`shift` 2 SY, 3 SMP); this is its inverse. VERIFIED (run): the reads `0x40..0x44` (index
    /// `0x10..0x14`), `0x4F` (index `0x1F`), `0x80..0x8B` (index `0x20..0x2B`) and the probe of lane
    /// bases `0x10` apart (SY 4, SMP 8 lanes); that the lanes are chips is ASSUMED.
    pub fn decode(&self, a: u32) -> Option<u32> {
        let lane = (a >> 4) & ((1 << self.shift) - 1);
        if lane >= self.lanes {
            return None;
        }
        Some((a & 15) | ((a >> self.shift) & !15))
    }

    /// Flash word address of window offset `a` under the current latch.
    pub fn flash_addr(&self, a: u32) -> u32 {
        (self.latch << 24) | (a & 0x00FF_FFFF)
    }

    /// The array word at flash word address `fa` (erased when never written).
    pub fn array_word(&self, fa: u32) -> u32 {
        self.array.get(&fa).copied().unwrap_or_else(|| {
            self.backing
                .as_ref()
                .and_then(|b| b.word(fa))
                .unwrap_or(ERASED)
        })
    }

    /// Word read at window offset `a`, by the current mode.
    pub fn read(&mut self, address: u32) -> u32 {
        let a = address & 0x00FF_FFFF;
        match self.mode {
            Mode::Query => {
                self.reads[1] += 1;
                self.note(2, a, 0);
                self.decode(a).map_or(0, |i| cfi_word(i, self.size_log2))
            }
            Mode::Autoselect => {
                self.reads[2] += 1;
                self.note(3, a, 0);
                // plain word offsets 0, 1, 0xE, 0xF (VERIFIED: run, no interleave shift)
                AUTOSELECT
                    .iter()
                    .find(|(k, _)| *k == a & 0xF)
                    .map_or(0, |(_, v)| *v)
            }
            Mode::Array => {
                self.reads[0] += 1;
                let fa = self.flash_addr(a);
                self.max_read = self.max_read.max(fa);
                if self.array_reads.len() < ARRAY_LOG_CAP {
                    self.array_reads.push(fa);
                }
                self.array_word(fa)
            }
        }
    }
}

/// Word `index` of a JEDEC CFI query table (x16, AMD command set). ASSUMED: layout from the
/// JEDEC CFI specification, values typical for a 64 MiB part (port of `arm_flash_model.cfi_word`).
pub fn cfi_word(index: u32, size_log2: u32) -> u32 {
    match index {
        0x10 => 0x51,
        0x11 => 0x52,
        0x12 => 0x59,
        0x13 => 0x02,
        0x15 => 0x40,
        0x1B => 0x27,
        0x1C => 0x36,
        0x1F | 0x20 => 0x07,
        0x21 => 0x0A,
        0x27 => size_log2,
        0x28 => 0x02,
        0x2A => 0x05,
        0x2C => 0x01,
        0x2D => 0xFF,
        0x30 => 0x01,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Window offset of index `i` in lane `n` (the driver's map).
    fn at(f: &FlashDevice, i: u32, n: u32) -> u32 {
        BANK1 + ((i & 15) | (n << 4) | ((i & !15) << f.shift))
    }

    #[test]
    fn a_backing_fills_unwritten_words_and_the_array_wins() {
        let mut f = FlashDevice::sy();
        assert_eq!(f.array_word(1), ERASED);
        f.backing = Some(Arc::new(super::super::flash_backing::SliceBacking::new(
            vec![0, 7, 0, 8],
        )));
        assert_eq!(f.array_word(0), 7);
        assert_eq!(f.array_word(1), 8);
        assert_eq!(f.array_word(2), ERASED, "past the backing: erased");
        f.array.insert(0, 0x55);
        assert_eq!(f.array_word(0), 0x55);
    }

    #[test]
    fn reset_query_and_autoselect_select_what_a_read_returns() {
        let mut f = FlashDevice::sy();
        f.message(BANK1, 0xF0);
        f.message(BANK1 + 0x145, 0x98);
        assert_eq!(f.mode, Mode::Query);
        assert_eq!(f.read(BANK1 + 0x40), 0x51, "Q");
        assert_eq!(f.read(BANK1 + 0x42), 0x59, "Y");
        f.message(BANK1 + 0x1545, 0x90);
        assert_eq!(f.read(BANK1 + 1), 0x7E);
        assert_eq!(f.read(BANK1 + 0xE), 0x22);
        f.message(BANK1, 0xF0);
        assert_eq!(f.read(BANK1 + 5), ERASED, "array mode, nothing programmed");
        assert_eq!(f.reads, [1, 2, 2]);
        assert_eq!(f.cmd_hist[&0xF0], 2);
    }

    #[test]
    fn the_index_map_matches_the_addresses_the_boot_reads() {
        let sy = FlashDevice::sy();
        let smp = FlashDevice::smp();
        // boot reads (tests/sy_flash_ffs.rs): SY index 0x10..0x14 at 0x40..0x44, 0x1F at 0x4F,
        // 0x2A at 0x8A; SMP index 0x10 at 0x80, 0x55 command at 0x285
        assert_eq!(sy.decode(0x40), Some(0x10));
        assert_eq!(sy.decode(0x44), Some(0x14));
        assert_eq!(sy.decode(0x4F), Some(0x1F));
        assert_eq!(sy.decode(0x8A), Some(0x2A));
        assert_eq!(smp.decode(0x80), Some(0x10));
        assert_eq!(smp.decode(0x285 & !0x200), smp.decode(0x85));
        // lane n repeats the table at `0x10 * n`; past the last lane nothing answers
        assert_eq!(sy.decode(0x50), Some(0x10));
        assert_eq!(sy.decode(0x70), Some(0x10));
        let few = FlashDevice {
            lanes: 2,
            ..FlashDevice::sy()
        };
        assert_eq!(few.decode(0x50), Some(0x10));
        assert_eq!(
            few.decode(0x60),
            None,
            "lane 2 holds no chip when only 2 answer"
        );
        for i in [0x10, 0x1F, 0x27, 0x2D] {
            for n in 0..4 {
                assert_eq!(
                    sy.decode(at(&sy, i, n) - BANK1),
                    Some(i),
                    "index {i:#x} lane {n}"
                );
            }
        }
    }

    #[test]
    fn a_query_returns_the_cfi_table_in_every_lane() {
        let mut f = FlashDevice::sy();
        f.message(BANK1 + 0x145, 0x98);
        for n in 0..4 {
            assert_eq!(f.read(at(&f.clone(), 0x10, n)), 0x51);
            assert_eq!(f.read(at(&f.clone(), 0x11, n)), 0x52);
        }
        assert_eq!(f.read(at(&f.clone(), 0x27, 0)), 26, "device size 2^n");
        f.lanes = 2;
        assert_eq!(f.read(BANK1 + 0x60), 0, "no chip in lane 2");
    }

    #[test]
    fn the_latch_selects_the_upper_address_byte_of_an_array_word() {
        let mut f = FlashDevice::sy();
        f.array.insert((2 << 24) | 7, 0xBEEF);
        f.message(BANK2, 0x8002);
        assert_eq!(
            f.latch, 2,
            "the written value is the latch, not the address"
        );
        assert_eq!(f.read(BANK1 + 7), 0xBEEF);
        assert_eq!(f.max_read, (2 << 24) | 7);
        f.message(BANK2, 0x8000);
        assert_eq!(f.read(BANK1 + 7), ERASED);
    }

    #[test]
    fn a_program_command_stores_the_next_word() {
        let mut f = FlashDevice::smp();
        f.message(BANK1 + 0x555, 0xA0);
        f.message(BANK1 + 9, 0x1234);
        assert_eq!(f.read(BANK1 + 9), 0x1234);
        assert!(FlashDevice::in_window(BANK1 + 9) && !FlashDevice::in_window(BANK2));
        assert_eq!(f.cmd_hist[&0xA0], 1);
    }

    #[test]
    fn logs_are_capped() {
        let mut f = FlashDevice::sy();
        for _ in 0..LOG_CAP + 10 {
            f.message(BANK1, 0xF0);
        }
        assert_eq!(f.log.len(), LOG_CAP);
        assert_eq!(f.cmd_hist[&0xF0], (LOG_CAP + 10) as u64);
    }
}
