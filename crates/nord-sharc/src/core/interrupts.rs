//! Interrupt controller of [`Core`]: the IRPTL/LIRPTL latches, IMASK/IMASKP masking, priority
//! arbitration, nesting, vector-table dispatch, `RTI` and `IDLE`.
//!
//! Model (SHARC Processor Programming Reference rev 2.4, chapter 4 "Interrupt Processing" and
//! appendix B): an interrupt is raised into a latch bit; it is taken at an instruction boundary
//! when it is unmasked, `MODE1.IRPTEN` is set, no delayed branch is in flight and, while another
//! interrupt is being serviced, `MODE1.NESTM` is set and it has a higher priority (lower vector
//! number). Taking it pushes the return address, clears the latch, pushes the status stack for
//! `IRQ2-0` and the timer, marks the interrupt as in service and jumps to
//! `ivt_base + 12 * vector` (four 48-bit ISA words per vector). The vector slot is executed in
//! ISA parcel order (least significant parcel first) through the fetch window below.
//!
//! Entry timing (VERIFIED on the simulator, `docs/research/sharc-irq-entry.md`): a software write of
//! `IRPTL`/`LIRPTL` lets two more instructions complete and then costs 4 idle cycles; a timer
//! expiry lets one instruction complete and costs 5; the `RTI` that ends the vector costs 3 more
//! cycles (4 after a status-stack interrupt). Other sources (peripherals, stack and circular
//! buffer events) keep the software figures, ASSUMED.
//!
//! Not modelled: the one-instruction delay of a higher-priority interrupt that arrives right
//! after a lower one (PRM 4-43), the other pipeline stalls that postpone interrupts (PRM 4-39),
//! the `IDLE` wake-up (the simulator takes 6 or 7 cycles from the expiry, depending on state not
//! identified) and the `JUMP (CI)` self-nesting form.
/// Interrupts of the ADSP-214xx table that push the status stack: `TMZHI`, `IRQ2I`, `IRQ1I`, `IRQ0I`,
/// `TMZLI` (PRM 4-14). VERIFIED: these are exactly the `INT_IRQ` entries of ADI's vector table (the
/// others execute `PUSH STS` in the vector), `tools/check_cces_vectors.py`.
pub(super) const PUSHES_STATUS: [u8; 5] = [4, 8, 9, 10, 32];

use super::vectors::{Event, Slot, VectorMap, VECTOR_COUNT};
use super::Core;

/// MODE1 bit 11: nesting of interrupts enabled.
pub(super) const NESTM: u32 = 1 << 11;
/// MODE1 bit 12: global interrupt enable.
pub(super) const IRPTEN: u32 = 1 << 12;
/// Short words between two vectors: four 48-bit instructions of three parcels each.
/// VERIFIED: the images hold the reset jump of vector 1 in its second word, `0x120000 + 12 + 3`
/// (`docs/research/dsp-image-hunt.md` 5.20), and `tools`' scan of the six images shows 32 vectors
/// of 12 parcels each up to `0x12017F`.
pub(super) const VECTOR_PARCELS: u32 = 12;
/// Short-word address of the internal vector table. VERIFIED: in all six firmware images the
/// reset vector (vector 1) at `0x12000C` jumps to the section entry value.
pub const IVT_BASE: u32 = 0x12_0000;
/// Cycles without an instruction between the last instruction that ran before an interrupt that
/// software latched (a write of `IRPTL`/`LIRPTL`) and the first instruction of its vector.
/// VERIFIED on the CCES 2.12.1 ADSP-21489 simulator (`irq_entry_measured.rs`, probe
/// `gen_irq_entry_probe.py`): `TCOUNT` read just before a `BIT SET IRPTL` and in the first vector
/// instruction is 8 cycles apart whatever instructions follow the write, with two of them executed
/// before the vector, so 8 - 1 (the write) - 2 - 1 = 4 idle cycles; the PRM 4-30 figure of "four
/// instruction cycles" agrees.
const ENTRY_STALL: u64 = 4;
/// Instructions that still complete after a software write of `IRPTL`/`LIRPTL` latched a new
/// interrupt (the probe's R5 counter reads `min(K, 2)` in the vector). VERIFIED, same probe.
const SOFT_RUN_ON: u64 = 2;
/// [`ENTRY_STALL`] of an interrupt latched by the core timer. VERIFIED, same probe: after `TCOUNT`
/// reads 0 at cycle E one more instruction (cycle E) completes and the vector starts at E + 6.
const TIMER_ENTRY_STALL: u64 = 5;
/// Instructions that still complete after the timer expiry latches `TMZHI`/`TMZLI`. VERIFIED.
const TIMER_RUN_ON: u64 = 1;
/// Cycles an `RTI` costs besides its own: the instruction after the vector's `RTI` runs 3 cycles
/// late. VERIFIED, same probe (`TCOUNT` read after the return, 3 cycles more than the model's old
/// zero-penalty return, in all 16 cases).
const RETURN_STALL: u64 = 3;
/// One more cycle when the return restores the status stack (`TMZHI`, `IRQ2-0`, `TMZLI`).
/// VERIFIED, same probe: after the `TMZHI` vector the next instruction runs 4 cycles late, after
/// the `SFT0I` vector 3. Only `TMZHI` was measured; the other four are assumed to behave alike.
const STATUS_POP_STALL: u64 = 1;

/// An interrupt whose service routine is running.
#[derive(Clone, Copy, Debug)]
pub(super) struct Serviced {
    pub(super) vector: u8,
    pub(super) status_pushed: bool,
}

/// State of the interrupt controller.
pub(super) struct IrqState {
    pub irptl: u32,
    /// LIRPTL latch bits 0-9 and mask bits 10-19 (the mask pointers 20-29 are derived).
    pub lirptl: u32,
    pub(super) serviced: Vec<Serviced>,
    pub idle: bool,
    pub ivt_base: u32,
    /// Short-word window `[window_lo, window_lo + window_len)` fetched in ISA parcel order.
    pub(super) window_lo: u32,
    pub window_len: u32,
    /// External interrupts scheduled as `(cycle, vector)`, ascending.
    pub(super) scheduled: Vec<(u64, u8)>,
    /// Cycles spent without executing an instruction (entry latency, idle fast-forward).
    pub stall: u64,
    /// Instruction count at which `step` must look at the controller again (0 = at the next
    /// step): the next event cycle minus the stall cycles, so the hot path compares one counter.
    pub due: u64,
    pub(super) wake_at: u64,
    pub taken: u64,
    /// Step count before which a latched interrupt is not taken yet (the run-on instructions).
    pub(super) hold_until: u64,
    /// Idle cycles of the next entry (set by the source of the latest latch).
    pub(super) entry_stall: u64,
}

impl IrqState {
    pub fn new() -> Self {
        IrqState {
            irptl: 0,
            lirptl: 0,
            serviced: Vec::with_capacity(VECTOR_COUNT),
            idle: false,
            ivt_base: IVT_BASE,
            window_lo: 0,
            window_len: 0,
            scheduled: Vec::new(),
            stall: 0,
            due: 0,
            wake_at: u64::MAX,
            hold_until: 0,
            entry_stall: ENTRY_STALL,
            taken: 0,
        }
    }
}

impl Core {
    /// Makes the controller look at its inputs at the next instruction boundary.
    #[inline]
    pub(super) fn poke_irq(&mut self) {
        self.irq.due = 0;
    }

    /// Vector numbering of this core: the 2157x table on a SHARC+ core, else the 214xx table.
    #[inline]
    pub fn vector_map(&self) -> VectorMap {
        if self.sharc_plus {
            VectorMap::Sharc215
        } else {
            VectorMap::Sharc214
        }
    }

    /// Raises the interrupt `e` means on this core (`SOVFI`, `CB7I`, timer, arithmetic).
    pub(super) fn raise_event(&mut self, e: Event) -> bool {
        self.raise_interrupt(self.vector_map().event(e))
    }

    fn latched(&self, v: u8) -> bool {
        match self.vector_map().slot(v) {
            Slot::Irptl(b) => self.irq.irptl >> b & 1 == 1,
            Slot::Lirptl(j) => self.irq.lirptl >> j & 1 == 1,
        }
    }

    /// Whether a float or fixed-point exception interrupt (`FIXI`/`FLTOI`/`FLTUI`/`FLTII`,
    /// vectors 33-36) is enabled, so that a compute operation could make the core take it.
    pub(super) fn arith_irq_enabled(&self) -> bool {
        let m = self.vector_map();
        self.mode1 & IRPTEN != 0
            && [Event::Fixi, Event::Fltoi, Event::Fltui, Event::Fltii]
                .iter()
                .any(|&e| self.unmasked(m.event(e)))
    }

    fn unmasked(&self, v: u8) -> bool {
        match self.vector_map().slot(v) {
            Slot::Irptl(b) => v <= 1 || self.imask >> b & 1 == 1,
            Slot::Lirptl(j) => self.irq.lirptl >> (10 + j) & 1 == 1,
        }
    }

    fn set_latch(&mut self, v: u8, on: bool) {
        let (reg, bit) = match self.vector_map().slot(v) {
            Slot::Irptl(b) => (&mut self.irq.irptl, b),
            Slot::Lirptl(j) => (&mut self.irq.lirptl, j),
        };
        *reg = *reg & !(1 << bit) | u32::from(on) << bit;
    }

    /// Raises interrupt `vector` (0..[`VECTOR_COUNT`]) into its latch. Returns false when the
    /// vector is invalid or is in service (the sequencer clears the latch of the running ISR
    /// every cycle, PRM 4-35).
    pub fn raise_interrupt(&mut self, vector: u8) -> bool {
        if vector as usize >= self.vector_map().count()
            || self.irq.serviced.iter().any(|s| s.vector == vector)
        {
            return false;
        }
        self.set_latch(vector, true);
        self.poke_irq();
        true
    }

    /// Schedules interrupt `vector` to be raised when the core clock reaches `cycle`.
    pub fn schedule_interrupt(&mut self, cycle: u64, vector: u8) {
        let at = self.irq.scheduled.partition_point(|s| s.0 <= cycle);
        self.irq.scheduled.insert(at, (cycle, vector));
        self.poke_irq();
    }

    /// Vector of the interrupt in service with the highest priority, if any.
    pub fn servicing(&self) -> Option<u8> {
        self.irq.serviced.iter().map(|s| s.vector).min()
    }

    /// Whether the core sleeps in `IDLE`.
    pub fn is_idle(&self) -> bool {
        self.irq.idle
    }

    /// Whether something can still end an `IDLE`: a scheduled interrupt, a running timer or a
    /// latched interrupt that is not blocked.
    pub fn can_wake(&self) -> bool {
        self.irq.wake_at != u64::MAX
            || !self.irq.scheduled.is_empty()
            || self.pending_vector().is_some()
    }

    /// Number of interrupts dispatched so far.
    pub fn interrupts_taken(&self) -> u64 {
        self.irq.taken
    }

    /// Moves the interrupt vector table (SYSCTL.IIVT places it in internal RAM at [`IVT_BASE`]).
    pub fn set_ivt_base(&mut self, short_word: u32) {
        self.irq.ivt_base = short_word;
    }

    /// Highest-priority interrupt that may be taken now, by the masking and nesting rules.
    pub(super) fn pending_vector(&self) -> Option<u8> {
        let enabled = self.mode1 & IRPTEN != 0;
        let active = self.servicing();
        (0..self.vector_map().count() as u8).find(|&v| {
            if !self.latched(v) {
                return false;
            }
            if v <= 1 {
                return true; // EMUI and RSTI cannot be masked
            }
            enabled && self.unmasked(v) && active.is_none_or(|a| self.mode1 & NESTM != 0 && v < a)
        })
    }

    /// Takes interrupt `v`: pushes the return address, latches the in-service state and jumps to
    /// its vector.
    fn take_interrupt(&mut self, v: u8) {
        self.set_latch(v, false);
        self.push_return(self.pc);
        let status_pushed = self.vector_map().pushes_status(v);
        if status_pushed {
            self.push_status();
        }
        self.irq.serviced.push(Serviced {
            vector: v,
            status_pushed,
        });
        let vector_pc = if self.isa_mode() {
            // ISA mode: four 48-bit words per vector from the table at the start of block 0
            super::isa::ISA_BASE + 4 * v as u32
        } else {
            let pc = self.irq.ivt_base + VECTOR_PARCELS * v as u32;
            self.irq.window_lo = pc;
            self.irq.window_len = VECTOR_PARCELS;
            pc
        };
        self.pc = vector_pc;
        self.irq.stall += self.irq.entry_stall + u64::from(self.irq.idle);
        self.irq.entry_stall = ENTRY_STALL;
        self.irq.idle = false;
        self.irq.taken += 1;
    }

    /// `RTI` bookkeeping, after the return address was popped: ends the service of the innermost
    /// interrupt and restores the status stack if it was pushed on entry.
    pub(super) fn return_from_interrupt(&mut self) {
        if let Some(s) = self.irq.serviced.pop() {
            self.irq.stall += RETURN_STALL;
            if s.status_pushed {
                self.pop_status();
                self.irq.stall += STATUS_POP_STALL;
            }
            self.poke_irq();
        }
    }

    /// `IDLE`: the core sleeps until an interrupt is taken.
    pub(super) fn enter_idle(&mut self) {
        if self.periph.is_some() {
            self.periph_boot_wait(); // a sleeping core lets the host DMA finish
        }
        self.irq.idle = true;
        self.poke_irq();
    }

    /// The parcels of an instruction fetched in the vector window, in VISA (most significant
    /// first) order, or `None` outside it.
    #[inline]
    pub(super) fn isa_window_parcels(&self, pc: u32) -> Option<[u16; 3]> {
        if self.irq.window_len == 0 || pc.wrapping_sub(self.irq.window_lo) >= self.irq.window_len {
            return None;
        }
        Some([self.parcel(pc + 2), self.parcel(pc + 1), self.parcel(pc)])
    }

    /// Closes the vector window once the pc has left it.
    #[inline]
    pub(super) fn close_window_if_left(&mut self) {
        if self.pc.wrapping_sub(self.irq.window_lo) >= self.irq.window_len {
            self.irq.window_len = 0;
        }
    }

    /// Value of IMASKP: the in-service interrupts in IRPTL bit positions.
    pub(super) fn imaskp_value(&self) -> u32 {
        let m = self.vector_map();
        self.irq
            .serviced
            .iter()
            .fold(0, |acc, s| match m.slot(s.vector) {
                Slot::Irptl(b) => acc | 1 << b,
                Slot::Lirptl(_) => acc,
            })
    }

    /// Value of LIRPTL: latch and mask bits plus the in-service mask pointers (bits 20-29).
    pub(super) fn lirptl_value(&self) -> u32 {
        let m = self.vector_map();
        self.irq
            .serviced
            .iter()
            .fold(self.irq.lirptl & 0xF_FFFF, |acc, s| {
                match m.slot(s.vector) {
                    Slot::Lirptl(j) => acc | 1 << (20 + j),
                    Slot::Irptl(_) => acc,
                }
            })
    }

    /// Software write of IRPTL: EMUI/RSTI are read-only and the latch of an interrupt in service
    /// stays clear.
    pub(super) fn write_irptl(&mut self, v: u32) {
        let held = self.imaskp_value();
        let old = self.irq.irptl;
        self.irq.irptl = v & !0b11 & !held;
        self.run_on_after_write(self.irq.irptl & !old);
        self.poke_irq();
    }

    /// A write that latches a new interrupt lets [`SOFT_RUN_ON`] more instructions complete
    /// before the interrupt is taken (the write itself is the instruction being executed).
    fn run_on_after_write(&mut self, newly_latched: u32) {
        if newly_latched != 0 {
            self.irq.hold_until = self.steps + 1 + SOFT_RUN_ON;
            self.irq.entry_stall = ENTRY_STALL;
        }
    }

    /// The core timer latches `vector` at an instruction boundary: [`TIMER_RUN_ON`] more
    /// instructions complete and the entry takes [`TIMER_ENTRY_STALL`] idle cycles.
    pub(super) fn raise_from_timer(&mut self, vector: u8) {
        if self.raise_interrupt(vector) {
            self.irq.hold_until = self.steps + TIMER_RUN_ON;
            self.irq.entry_stall = TIMER_ENTRY_STALL;
        }
    }

    /// Software write of LIRPTL (latch and mask bits only).
    pub(super) fn write_lirptl(&mut self, v: u32) {
        let held = self.lirptl_value() >> 20 & 0x3FF;
        let old = self.irq.lirptl;
        self.irq.lirptl = v & 0xF_FFFF & !held;
        self.run_on_after_write(self.irq.lirptl & !old & 0x3FF);
        self.poke_irq();
    }

    /// Looks at the controller at an instruction boundary: timer expiry, scheduled interrupts and
    /// dispatch. Returns true when the step is consumed by `IDLE` (no instruction to execute).
    pub(super) fn sequencer_event(&mut self) -> bool {
        let now = self.cycles();
        self.timer_sync(now);
        while let Some(&(at, v)) = self.irq.scheduled.first() {
            if at > now {
                break;
            }
            self.irq.scheduled.remove(0);
            self.raise_interrupt(v);
        }
        let mut retry = false;
        let mut holding = false;
        if let Some(v) = self.pending_vector() {
            if self.steps < self.irq.hold_until && !self.irq.idle {
                holding = true; // the run-on instructions of a freshly latched interrupt
            } else if self.pending.is_none() {
                self.take_interrupt(v);
                retry = true;
            } else {
                retry = true; // inside the delay slots of a branch: try again next step
                              // an IDLE in a delay slot ends as soon as an interrupt is pending (the boot
                              // kernel's `JUMP (DB)` + `IDLE`); the interrupt is taken after the branch
                self.irq.idle = false;
            }
        }
        let wake = self
            .timer_next_event()
            .min(self.irq.scheduled.first().map_or(u64::MAX, |s| s.0));
        self.irq.wake_at = wake;
        let at_cycle = if retry || self.irq.idle { 0 } else { wake };
        self.irq.due = at_cycle.saturating_sub(self.irq.stall);
        if holding {
            self.irq.due = self.irq.due.min(self.irq.hold_until);
        }
        if !self.irq.idle {
            return false;
        }
        let here = self.cycles();
        if wake != u64::MAX && wake > here + 1 {
            self.irq.stall += wake - here - 1;
        }
        self.steps += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raise_latches_and_scheduling_orders_events() {
        let mut c = Core::new(&[]);
        assert!(c.raise_interrupt(11));
        assert!(!c.raise_interrupt(42), "no such vector");
        assert_eq!(c.irq.irptl, 1 << 11);
        c.schedule_interrupt(50, 3);
        c.schedule_interrupt(20, 4);
        assert_eq!(c.irq.scheduled, vec![(20, 4), (50, 3)]);
        assert!(c.can_wake());
    }

    /// Latches `e` on a core of the given kind, unmasks it and lets the controller take it.
    fn dispatch(plus: bool, e: Event) -> (Core, u8) {
        let mut c = Core::new(&[]);
        c.sharc_plus = plus;
        let v = c.vector_map().event(e);
        c.mode1 |= IRPTEN;
        let Slot::Irptl(bit) = c.vector_map().slot(v) else {
            panic!("{e:?} is an IRPTL vector")
        };
        c.imask |= 1 << bit;
        assert!(c.raise_event(e));
        c.sequencer_event();
        (c, v)
    }

    #[test]
    fn a_sharc_plus_core_vectors_events_by_the_2157x_numbers() {
        for (e, v) in [
            (Event::Sovfi, 7),
            (Event::Cb7i, 5),
            (Event::Cb15i, 21),
            (Event::Tmzhi, 11),
            (Event::Tmzli, 22),
            (Event::Fixi, 23),
            (Event::Fltii, 26),
        ] {
            let (c, got) = dispatch(true, e);
            assert_eq!(got, v);
            assert_eq!(c.servicing(), Some(v), "{e:?}");
            assert_eq!(c.pc, IVT_BASE + VECTOR_PARCELS * v as u32, "{e:?}");
            assert_eq!(c.irq.irptl, 0, "latch cleared on entry");
        }
    }

    #[test]
    fn a_214xx_core_keeps_its_vector_numbers() {
        for (e, v) in [
            (Event::Sovfi, 3),
            (Event::Cb7i, 30),
            (Event::Tmzli, 32),
            (Event::Fltii, 36),
        ] {
            let (c, got) = dispatch(false, e);
            assert_eq!(got, v);
            assert_eq!(c.pc, IVT_BASE + VECTOR_PARCELS * v as u32, "{e:?}");
        }
    }

    #[test]
    fn a_sharc_plus_core_has_32_vectors_and_the_sec_vector_is_15() {
        let mut c = Core::new(&[]);
        c.sharc_plus = true;
        assert!(c.raise_interrupt(15));
        assert_eq!(c.irq.irptl, 1 << 15);
        assert!(!c.raise_interrupt(32), "no vector 32 on the 2157x");
        assert_eq!(c.irq.lirptl, 0, "no LIRPTL latches");
    }
}
