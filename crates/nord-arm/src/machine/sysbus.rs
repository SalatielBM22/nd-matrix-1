//! System bus: guest memory plus the device models that watch it (no callbacks, no allocation per
//! access). Ports `tools/arm_boot.py` (`install_tick`, `install_gpio_echo`), `tools/arm_emu.py`
//! (`enable_poll_breaker`, the fake DSP ports) with the same constants.

use super::grouper::{Grouper, Message};
use super::i2c::{I2cBus, I2C_BASE, I2C_END};
use super::panel::{KeyMatrix, CS2_BASE, CS2_END};
use super::poll::{PollBreaker, PollMode};
use super::regtrace::RegTrace;
use super::uart::Uart2;
use crate::cpu::Bus;
use crate::mem::{Mem, HOOK_R, HOOK_W};

/// ASSUMED: address of the 64 bit RTOS tick read by the `ldrd` delay loop at `0xC0080684`
/// (`tools/arm_boot.py` TICK_ADDRESS); confirm by tracing that loop on a boot.
pub const TICK_ADDRESS: u32 = 0x8000_1DC0;
/// VERIFIED: GPIO block base, data sheet table 3-2 (`tools/check_am17x.py`).
pub const GPIO_BASE: u32 = 0x01E2_6000;
/// VERIFIED: stride of one bank-pair register group (`DIR23 - DIR01`, data sheet table 6-8, same
/// check).
const GPIO_BANK_STRIDE: u32 = 0x28;
/// ASSUMED: groups the echo writes (`tools/arm_boot.py`). The part has four (banks 0..7); the
/// fifth write lands outside the listed registers.
const GPIO_BANKS: u32 = 5;
/// Fake DSP port block (harness-only addresses, `tools/arm_emu.py`).
pub const FAKE_BASE: u32 = 0xA000_0000;
pub const PORT2_BASE: u32 = 0xA001_0000;
pub const PORT1_BASE: u32 = 0xA001_1000;
pub const COMM_COUNT: u32 = 5;
const PORT_END: u32 = PORT1_BASE + 0x10 * COMM_COUNT;
/// The DSP ports the firmware's own device objects write (the boot objects of `0xC024C284`, not
/// the harness fake ports): `(address, path, comm)`. VERIFIED: `tools/arm_bulk_tables.REAL_PORTS`
/// (the Python boot capture groups the same stores into the 290 SY / 24 SMP boot messages).
pub const REAL_PORTS: [(u32, u8, u32); 5] = [
    (0x6200_401C, 2, 0),
    (0x6200_4014, 2, 1),
    (0x6200_4018, 2, 2),
    (0x6200_000C, 1, 3),
    (0x6200_0010, 1, 4),
];
/// Pages the real port capture flags (`tools/arm_bulk_tables.REAL_WINDOW`).
pub const REAL_WINDOW: (u32, u32) = (0x6200_0000, 0x6200_4100);
/// ASSUMED: harness choice of the windows the poll breaker watches (`tools/arm_xref.py`). They are
/// supersets of the peripheral, EMIFA and EMIFB control ranges of data sheet table 3-2.
pub const DEVICE_WINDOWS: [(u32, u32); 3] = [
    (0x01C0_0000, 0x01F0_0000),
    (0x6000_0000, 0x6A00_0000),
    (0xB000_0000, 0xB001_0000),
];

/// Most messages the bus keeps between two drains; later ones are counted in
/// [`SysBus::dropped_messages`], not stored (the caller drains every tick).
pub const MESSAGE_CAP: usize = 1 << 18;

/// Memory plus device state.
#[derive(Clone)]
pub struct SysBus {
    pub mem: Mem,
    /// Address of the executing instruction (set by the run loop before each step).
    pub pc: u32,
    /// Increment of the 64 bit tick per read; `0` once the real timer interrupt runs.
    /// ASSUMED (5000): a boot-only stand-in for the timer (`tools/arm_boot.py`).
    pub tick_step: u64,
    pub tick_t: u64,
    /// `tick_t` when the running interrupt began; `None` outside an interrupt that counts ticks.
    pub irq_t0: Option<u64>,
    pub gpio_writes: u64,
    /// Breaker and census of the device-window reads no register model owns.
    pub poll: PollBreaker,
    pub poll_hits: u64,
    /// Grouping state of the port stores (survives drains).
    pub grouper: Grouper,
    /// Completed ARM to DSP messages since the last drain.
    pub messages: Vec<Message>,
    pub dropped_messages: u64,
    /// See [`SysBus::capture_real_ports`].
    pub real_ports: bool,
    /// Reads that reached a device window (profiling).
    pub device_reads: u64,
    /// Optional board models; `None` leaves the page to the poll breaker.
    pub panel: Option<KeyMatrix>,
    pub i2c: Option<I2cBus>,
    pub uart2: Option<Uart2>,
    /// Optional census of stores to chosen register windows (`regtrace.rs`, measurement only).
    pub trace: Option<RegTrace>,
    /// Optional census of loads from chosen windows, keyed `(address, pc, 0)` (`watch_reads`).
    pub read_trace: Option<RegTrace>,
    /// Idle-probe mode: loads and stores report side effects to `impure` (`probe.rs`).
    pub probing: bool,
    pub impure: bool,
}

impl Default for SysBus {
    fn default() -> Self {
        Self::new()
    }
}

impl SysBus {
    pub fn new() -> Self {
        Self {
            mem: Mem::new(),
            pc: 0,
            tick_step: 5000,
            tick_t: 0,
            irq_t0: None,
            gpio_writes: 0,
            poll: PollBreaker::default(),
            poll_hits: 0,
            grouper: Grouper::default(),
            messages: Vec::new(),
            dropped_messages: 0,
            real_ports: false,
            device_reads: 0,
            panel: None,
            i2c: None,
            uart2: None,
            trace: None,
            read_trace: None,
            probing: false,
            impure: false,
        }
    }

    /// Flag the pages of every device model (tick, poll windows, GPIO, DSP ports).
    pub fn install_devices(&mut self) {
        self.mem.add_flag(TICK_ADDRESS, TICK_ADDRESS + 7, HOOK_R);
        for (lo, hi) in DEVICE_WINDOWS {
            self.mem.add_flag(lo, hi - 1, HOOK_R);
        }
        self.mem.add_flag(GPIO_BASE, GPIO_BASE + 0xFF, HOOK_W);
        self.mem.add_flag(PORT2_BASE, PORT_END - 1, HOOK_W);
        self.mem.add_flag(I2C_BASE, I2C_END - 1, HOOK_W);
        self.mem.add_flag(CS2_BASE, CS2_END - 1, HOOK_W);
    }

    #[cold]
    fn on_read(&mut self, addr: u32) {
        if let Some(t) = &mut self.read_trace {
            t.record(addr, self.pc, 0);
        }
        if (TICK_ADDRESS..TICK_ADDRESS + 8).contains(&addr) && self.tick_step != 0 {
            self.tick_t = self.tick_t.wrapping_add(self.tick_step);
            let t = self.tick_t;
            self.mem.write_bytes(TICK_ADDRESS, &t.to_le_bytes());
        }
        let in_window = DEVICE_WINDOWS
            .iter()
            .any(|(lo, hi)| (*lo..*hi).contains(&addr));
        if !in_window {
            self.board_read(addr);
            return;
        }
        self.device_reads += 1;
        let word = addr & !3;
        // legacy order: the breaker first, the models overwrite its value; per-address order:
        // a word a model owns is never a poll
        let legacy = self.poll.mode == PollMode::Legacy;
        let owned_first = if legacy { false } else { self.board_read(addr) };
        let held = if self.mem.is_mapped(addr) {
            self.mem.read32(word)
        } else {
            0
        };
        if let Some(v) = self.poll.read(self.pc, word, held, owned_first) {
            self.poll_hits += 1;
            if self.mem.is_mapped(addr) {
                self.mem.write32(word, v);
            }
        }
        let owned = if legacy {
            self.board_read(addr)
        } else {
            owned_first
        };
        if owned {
            self.poll.mark_owned(word, self.pc);
        }
    }

    /// Starts the store census of `windows` (`[lo, hi)` pairs): the pages get the store hook, the
    /// guest-visible behaviour does not change (`regtrace.rs`).
    pub fn watch_registers(&mut self, windows: &[(u32, u32)]) {
        let t = self.trace.get_or_insert_with(RegTrace::default);
        for (lo, hi) in windows {
            t.windows.push((*lo, *hi));
            self.mem.add_flag(*lo, *hi - 1, HOOK_W);
        }
    }

    /// Starts the load census of `windows` (`[lo, hi)` pairs) in RAM or devices: the pages get the
    /// load hook, the guest-visible behaviour does not change. Read the result in `read_trace`.
    pub fn watch_reads(&mut self, windows: &[(u32, u32)]) {
        let t = self.read_trace.get_or_insert_with(RegTrace::default);
        for (lo, hi) in windows {
            t.windows.push((*lo, *hi));
            self.mem.add_flag(*lo, *hi - 1, HOOK_R);
        }
    }

    /// Ticks since the running interrupt began (see [`Message::age`]).
    pub fn irq_age(&self) -> u32 {
        self.irq_t0.map_or(0, |t0| {
            self.tick_t.saturating_sub(t0).min(u64::from(u32::MAX)) as u32
        })
    }

    #[cold]
    fn on_write(&mut self, addr: u32, value: u32) {
        if let Some(t) = &mut self.trace {
            t.record(addr, self.pc, value);
        }
        let port = if self.real_ports {
            REAL_PORTS
                .iter()
                .find(|(a, ..)| *a == addr)
                .map(|(_, path, comm)| {
                    let base = if *path == 2 { PORT2_BASE } else { PORT1_BASE };
                    base + 0x10 * comm
                })
        } else {
            None
        };
        if port.is_some() || (PORT2_BASE..PORT_END).contains(&addr) {
            if let Some(mut m) = self
                .grouper
                .push(port.unwrap_or(addr & !0xF), value, self.pc)
            {
                m.age = self.irq_age();
                if self.messages.len() < MESSAGE_CAP {
                    self.messages.push(m);
                } else {
                    self.dropped_messages += 1;
                }
            }
        }
        if let Some(bus) = &mut self.i2c {
            if (I2C_BASE..I2C_END).contains(&addr) {
                bus.write((addr - I2C_BASE) & !3, value);
            }
        }
        if let Some(k) = &mut self.panel {
            if (CS2_BASE..CS2_END).contains(&addr) {
                k.write(addr, value);
            }
        }
        let rel = addr.wrapping_sub(GPIO_BASE).wrapping_sub(0x10);
        if (GPIO_BASE + 0x10..GPIO_BASE + 0x100).contains(&addr) {
            let (bank, reg) = (rel / GPIO_BANK_STRIDE, rel % GPIO_BANK_STRIDE);
            if bank < GPIO_BANKS && (reg == 0x8 || reg == 0xC) {
                self.gpio_writes += 1;
                let level = if reg == 0x8 { 0xFFFF_FFFFu32 } else { 0 };
                for b in 0..GPIO_BANKS {
                    self.mem
                        .write32(GPIO_BASE + 0x10 + GPIO_BANK_STRIDE * b + 0x10, level);
                }
            }
        }
    }

    /// Also group the stores to the real DSP port registers ([`REAL_PORTS`]) into messages, as
    /// the fake ports are. Off by default: the engine replays the boot log instead, so turning it
    /// on for a boot adds messages the default boot does not have (opt-in, a flash probe).
    pub fn capture_real_ports(&mut self) {
        self.real_ports = true;
        self.mem.add_flag(REAL_WINDOW.0, REAL_WINDOW.1 - 1, HOOK_W);
    }

    /// True when a read (`write` false) or write of `addr` would run a device model right now.
    /// The tick is only a device while `tick_step` is non-zero.
    pub fn has_side_effect(&self, addr: u32, write: bool) -> bool {
        if write {
            (self.real_ports && REAL_PORTS.iter().any(|(a, ..)| *a == addr))
                || (PORT2_BASE..PORT_END).contains(&addr)
                || (I2C_BASE..I2C_END).contains(&addr)
                || (CS2_BASE..CS2_END).contains(&addr)
                || (GPIO_BASE + 0x10..GPIO_BASE + 0x100).contains(&addr)
        } else {
            ((TICK_ADDRESS..TICK_ADDRESS + 8).contains(&addr) && self.tick_step != 0)
                || DEVICE_WINDOWS
                    .iter()
                    .any(|(lo, hi)| (*lo..*hi).contains(&addr))
        }
    }

    /// Distinct `(pc, word)` poll sites that crossed the poll limit (for tests and reports).
    pub fn poll_sites(&self) -> usize {
        self.poll.sites()
    }
}

macro_rules! rd {
    ($self:ident, $a:ident, $f:ident) => {{
        let e = $self.mem.entry($a);
        if $self.probing {
            $self.probe_read($a);
        }
        if e & HOOK_R != 0 {
            $self.on_read($a);
        }
        $self.mem.$f(e, $a)
    }};
}

macro_rules! wr {
    ($self:ident, $a:ident, $v:ident, $f:ident, $mask:expr, $bytes:expr) => {{
        let e = $self.mem.entry($a);
        if $self.probing {
            $self.probe_write($a, $v as u32 & $mask, $bytes);
        }
        if e & HOOK_W != 0 {
            $self.on_write($a, $v as u32 & $mask);
        }
        $self.mem.$f(e, $a, $v)
    }};
}

impl Bus for SysBus {
    #[inline(always)]
    fn read8(&mut self, a: u32) -> u8 {
        rd!(self, a, read8_e)
    }
    #[inline(always)]
    fn read16(&mut self, a: u32) -> u16 {
        rd!(self, a, read16_e)
    }
    #[inline(always)]
    fn read32(&mut self, a: u32) -> u32 {
        rd!(self, a, read32_e)
    }
    #[inline(always)]
    fn write8(&mut self, a: u32, v: u8) {
        wr!(self, a, v, write8_e, 0xFF, 1)
    }
    #[inline(always)]
    fn write16(&mut self, a: u32, v: u16) {
        wr!(self, a, v, write16_e, 0xFFFF, 2)
    }
    #[inline(always)]
    fn write32(&mut self, a: u32, v: u32) {
        wr!(self, a, v, write32_e, 0xFFFF_FFFF, 4)
    }
    #[inline(always)]
    fn fetch16(&mut self, a: u32) -> u16 {
        self.mem.read16(a)
    }
    #[inline(always)]
    fn fetch32(&mut self, a: u32) -> u32 {
        self.mem.read32(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus() -> SysBus {
        let mut b = SysBus::new();
        b.mem.map(0x8000_0000, 0x10_0000);
        b.install_devices();
        b
    }

    #[test]
    fn watch_reads_records_the_loading_pc_without_changing_the_value() {
        let mut b = bus();
        b.mem.write32(0x8000_0100, 0xDEAD_BEEF);
        b.watch_reads(&[(0x8000_0100, 0x8000_0104)]);
        b.pc = 0xC000_1234;
        assert_eq!(b.read32(0x8000_0100), 0xDEAD_BEEF);
        assert_eq!(b.read32(0x8000_0200), 0);
        let t = b.read_trace.as_ref().unwrap();
        assert_eq!(t.stores.get(&(0x8000_0100, 0xC000_1234, 0)), Some(&1));
        assert_eq!(t.stores.len(), 1, "outside the window nothing is recorded");
    }

    #[test]
    fn side_effect_query_matches_the_models() {
        let mut b = bus();
        assert!(b.has_side_effect(TICK_ADDRESS, false));
        b.tick_step = 0;
        assert!(!b.has_side_effect(TICK_ADDRESS, false));
        assert!(b.has_side_effect(0x6000_0004, false) && b.has_side_effect(PORT2_BASE, true));
        assert!(!b.has_side_effect(0x8000_0000, true) && !b.has_side_effect(0xC000_0000, false));
    }

    #[test]
    fn tick_advances_per_read_until_disabled() {
        let mut b = bus();
        assert_eq!(b.read32(TICK_ADDRESS), 5000);
        assert_eq!(b.read32(TICK_ADDRESS), 10_000);
        b.tick_step = 0;
        assert_eq!(b.read32(TICK_ADDRESS), 10_000);
    }

    #[test]
    fn register_models_answer_before_the_breaker_and_count_as_owned() {
        let mut b = bus();
        b.mem.map(0x01C1_0000, 0x1_0000);
        b.mem.write32(0x01C1_0000 + 0xA34, 3);
        b.pc = 0xC000_0100;
        for _ in 0..100 {
            assert_eq!(b.read32(0x01C1_0000 + 0x834), 3);
        }
        assert_eq!((b.poll_hits, b.poll.unlisted_waits), (0, 0));
    }

    #[test]
    fn legacy_poll_breaker_rotates_values_after_the_limit() {
        let mut b = bus();
        b.poll = PollBreaker::with_mode(PollMode::Legacy);
        b.mem.map(0x6000_0000, 0x1000);
        b.pc = 0xC000_0100;
        let first: Vec<u32> = (0..41).map(|_| b.read32(0x6000_0010)).collect();
        assert!(first[..40].iter().all(|v| *v == 0));
        assert_eq!(first[40], crate::machine::poll::POLL_VALUES[0]);
        assert_eq!(b.poll_sites(), 1);
        // 8 more hits rotate to the next value
        for _ in 0..7 {
            b.read32(0x6000_0010);
        }
        assert_eq!(b.read32(0x6000_0010), crate::machine::poll::POLL_VALUES[1]);
    }

    #[test]
    fn per_address_mode_leaves_a_polled_word_alone_and_counts_the_wait() {
        let mut b = bus();
        b.mem.map(0x6000_0000, 0x1000);
        b.poll.set_allow(Vec::new());
        b.pc = 0xC000_0100;
        for _ in 0..100 {
            assert_eq!(b.read32(0x6000_0010), 0);
        }
        assert_eq!((b.poll_hits, b.poll.unlisted_waits), (0, 60));
    }

    #[test]
    fn dsp_port_stores_group_into_messages_with_pc_and_masked_value() {
        let mut b = bus();
        b.mem.map(PORT2_BASE, 0x2000);
        b.pc = 0xC000_0200;
        // comm 3 (path 1, two words): the low byte store masks to the port address
        b.write32(PORT1_BASE + 0x30, 0x1234_5678);
        b.write8(PORT1_BASE + 0x31, 0xFF);
        assert_eq!(
            b.messages,
            vec![Message {
                path: 1,
                comm: 3,
                word1: 0x1234_5678,
                word2: 0xFF,
                pc: 0xC000_0200,
                age: 0
            }]
        );
    }

    #[test]
    fn real_port_stores_become_messages_only_when_the_capture_is_on() {
        let mut b = bus();
        b.mem.map(PORT2_BASE, 0x2000);
        b.pc = 0xC004_AE28;
        // the boot's device objects write the real SY port (`0x6200_000C`, path 1, comm 3)
        b.write32(0x6200_000C, 0x0400_0145);
        b.write32(0x6200_000C, 0x98);
        assert!(
            b.messages.is_empty(),
            "off by default: the engine replays the boot log"
        );
        assert!(!b.has_side_effect(0x6200_000C, true));
        b.capture_real_ports();
        assert!(b.has_side_effect(0x6200_000C, true) && !b.has_side_effect(0x6200_0014, true));
        b.write32(0x6200_000C, 0x0400_0145);
        b.write32(0x6200_000C, 0x98);
        // the SMP port is comm 4, the PNO path 2 port needs its pad word first
        b.write32(0x6200_0010, 0x0800_0000);
        b.write32(0x6200_0010, 0x8000);
        let got: Vec<(u8, u8, u32, u32, u32)> = b
            .messages
            .iter()
            .map(|m| (m.path, m.comm, m.word1, m.word2, m.pc))
            .collect();
        assert_eq!(
            got,
            vec![
                (1, 3, 0x0400_0145, 0x98, 0xC004_AE28),
                (1, 4, 0x0800_0000, 0x8000, 0xC004_AE28)
            ]
        );
    }

    #[test]
    fn a_message_carries_the_ticks_since_the_interrupt_began() {
        let mut b = bus();
        b.mem.map(PORT2_BASE, 0x2000);
        let send = |b: &mut SysBus| {
            b.write32(PORT1_BASE + 0x30, 1);
            b.write32(PORT1_BASE + 0x30, 2);
        };
        send(&mut b);
        b.irq_t0 = Some(100);
        b.tick_t = 134;
        send(&mut b);
        b.irq_t0 = None;
        send(&mut b);
        let ages: Vec<u32> = b.messages.iter().map(|m| m.age).collect();
        assert_eq!(ages, [0, 34, 0], "outside an interrupt the age is 0");
    }

    #[test]
    fn gpio_set_and_clear_echo_into_every_input_register() {
        let mut b = bus();
        b.mem.map(GPIO_BASE, 0x1000);
        b.write32(GPIO_BASE + 0x10 + 0x8, 1);
        assert_eq!(
            b.mem.read32(GPIO_BASE + 0x10 + GPIO_BANK_STRIDE * 3 + 0x10),
            0xFFFF_FFFF
        );
        b.write32(GPIO_BASE + 0x10 + 0xC, 1);
        assert_eq!(b.mem.read32(GPIO_BASE + 0x10 + 0x10), 0);
        assert_eq!(b.gpio_writes, 2);
    }
}
