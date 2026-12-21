//! Code hooks: function stubs and one-instruction patches of the Python harness, as enum arms.

use super::{Machine, LOW_MEMORY};
use crate::cpu::Bus;

/// A hook runs when the instruction at its address is about to execute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    /// Replace the function: `r0 = value`, then return to the caller (`pc = lr & !1`, Thumb state
    /// from `lr` bit 0; `arm_emu.ArmEmu._stub_hook` left the state unchanged, which differs only
    /// for an interworking return).
    Return(u32),
    /// `operator new` bump allocator over zero pages (`ArmEmu.bump_new`).
    BumpNew,
    /// Board configuration query: `*r2 = 0`, returns 1 (`arm_boot.install_boot_stubs`).
    BoardConfig,
    /// SPI master transfer: the fifth argument (`[sp]`) receives 0, returns 0
    /// (`arm_boot_full.install_ui_stubs`).
    SpiTransfer,
    /// Make the instruction a no-op (`pc += 4`), e.g. the MMU-enable `mcr`.
    SkipInsn,
    /// Set `r5 = 0` and execute the instruction normally (`SPI_COUNT_CHECK`).
    ZeroR5,
    /// Board probe reports "present": `[r0 + 0x12..0x14] = 1, 1`, then run normally
    /// (`arm_keydown.install_board_present`).
    BoardPresent,
    /// DSP to ARM SPI read routine, answered by `DspReturn`.
    DspRead,
    /// The one-word SPI read `0xC0011B60(handle, comm, address, &out)` answered by `DspReturn`
    /// (opt-in, [`Machine::install_dsp_word_read`]).
    DspReadWord,
    /// Counter only: records the entry (count and the first four argument registers of the last
    /// call) in `Machine::hit_counts`, then runs the instruction normally. For probes that ask
    /// "is this function ever called" without changing behaviour.
    Count,
    /// Capture r0..r3 at a return site and run the instruction normally. Intended for bounded
    /// probes that need actual firmware return values rather than an entry-only call count.
    Capture,
    /// Capture r0..r2 and lr at a function entry, then run the instruction normally. For bounded
    /// dynamic caller tracing where a store wrapper's input arguments identify the operation.
    CaptureCall,
    /// Capture four chosen registers (indices into `r0..r15`, e.g. `[3, 4, 6, 13]`) and run the
    /// instruction normally; rows go to `Machine::call_captures` like `CaptureCall`. For probes of
    /// a mid-function state whose interesting values sit in callee-saved registers.
    CaptureRegs([u8; 4]),
    /// Event-observer call site (`blx` with `r0` = observer, `r1` = event): records
    /// `(r0, r1, [r1 + 4], lr)` in `Machine::call_captures` (the type word is read at the call, the
    /// event object is reused afterwards), then runs the instruction normally. Probe only
    /// (`docs/research/ffs-mount.md` s8).
    CaptureEvent,
    /// Pool-count read of the FX pump constructor (`pool_dm.rs`): answered from the DSP boot images.
    PoolRead,
    /// Served sound library: the file read `0xC0094EA0` (see `library.rs`).
    LibraryRead,
    /// Served sound library: the directory lookup `0xC0096264`.
    LibraryLookup,
    /// DSP serial link always ready: at the GPIO poll of `0xC006CCBC` (`pc 0xC006CD60`) the loaded
    /// bit is replaced by the expected level (`r3 = (r1 & 1) << (r12 & 31)`), then the instruction
    /// runs. ASSUMED: the real DSP answers at once (`tools/arm_piano_load.install_dsp_ready`).
    GpioReady,
    /// Voice allocation status word ready: `[sp + 0x14] = 1` at `pc 0xC00B658C`, then the
    /// instruction runs (`arm_piano_load.STATUS_POLL_PC`). ASSUMED as above.
    StatusReady,
}

impl Machine {
    /// Run the hook at `pc`. Returns true when `pc` was redirected (the caller re-examines it).
    pub(crate) fn run_hook(&mut self, pc: u32) -> bool {
        if pc < LOW_MEMORY && self.null_guard {
            self.null_call_count += 1;
            if self.null_calls.len() < super::NULL_CALL_CAP {
                self.null_calls.push((pc, self.cpu.r[14]));
            }
            self.cpu.r[0] = 0;
            self.return_to_lr();
            return true;
        }
        let Some(h) = self.hooks.get(&pc).copied() else {
            return false;
        };
        match h {
            Hook::Return(v) => self.stub_return(v),
            Hook::BumpNew => {
                let p = self.heap_top;
                self.heap_top = p.wrapping_add((self.cpu.r[0].wrapping_add(15) & !15).max(16));
                self.stub_return(p);
            }
            Hook::BoardConfig => {
                let a = self.cpu.r[2];
                self.bus.write32(a, 0);
                self.stub_return(1);
            }
            Hook::SpiTransfer => {
                let out = self.bus.read32(self.cpu.r[13]);
                if out != 0 {
                    self.bus.write32(out, 0);
                }
                self.stub_return(0);
            }
            Hook::SkipInsn => self.cpu.r[15] = pc.wrapping_add(4),
            Hook::DspRead => self.dsp_read(pc),
            Hook::DspReadWord => self.dsp_read_word(pc),
            Hook::BoardPresent => {
                let a = self.cpu.r[0].wrapping_add(super::uart::BOARD_PRESENT_OFFSET);
                self.bus.mem.write8(a, 1);
                self.bus.mem.write8(a.wrapping_add(1), 1);
                return false;
            }
            Hook::ZeroR5 => {
                self.cpu.r[5] = 0;
                return false;
            }
            Hook::PoolRead => return self.pool_read(),
            Hook::LibraryRead => self.library_read(),
            Hook::LibraryLookup => self.library_lookup(),
            Hook::GpioReady => {
                self.cpu.r[3] = (self.cpu.r[1] & 1) << (self.cpu.r[12] & 31);
                return false;
            }
            Hook::StatusReady => {
                let a = self.cpu.r[13].wrapping_add(0x14);
                self.write32(a, 1);
                return false;
            }
            Hook::Count => {
                let args = [self.cpu.r[0], self.cpu.r[1], self.cpu.r[2], self.cpu.r[3]];
                let e = self.hit_counts.entry(pc).or_insert((0, args));
                *e = (e.0 + 1, args);
                return false;
            }
            Hook::Capture => {
                let rows = self.return_captures.entry(pc).or_default();
                if rows.len() < super::RETURN_CAPTURE_CAP {
                    rows.push([self.cpu.r[0], self.cpu.r[1], self.cpu.r[2], self.cpu.r[3]]);
                }
                return false;
            }
            Hook::CaptureEvent => {
                let (obs, ev, lr) = (self.cpu.r[0], self.cpu.r[1], self.cpu.r[14]);
                let ty = self.read32(ev.wrapping_add(4));
                let rows = self.call_captures.entry(pc).or_default();
                if rows.len() < super::CALL_CAPTURE_CAP {
                    rows.push([obs, ev, ty, lr]);
                }
                return false;
            }
            Hook::CaptureRegs(idx) => {
                let rows = self.call_captures.entry(pc).or_default();
                if rows.len() < super::CALL_CAPTURE_CAP {
                    rows.push(idx.map(|i| self.cpu.r[usize::from(i & 15)]));
                }
                return false;
            }
            Hook::CaptureCall => {
                let rows = self.call_captures.entry(pc).or_default();
                if rows.len() < super::CALL_CAPTURE_CAP {
                    rows.push([self.cpu.r[0], self.cpu.r[1], self.cpu.r[2], self.cpu.r[14]]);
                }
                return false;
            }
        }
        true
    }

    pub(super) fn stub_return(&mut self, r0: u32) {
        self.cpu.r[0] = r0;
        self.return_to_lr();
    }

    /// `bx lr`: the return address picks the instruction set (bit 0 = Thumb), as the real return
    /// of the replaced function would.
    pub(crate) fn return_to_lr(&mut self) {
        let lr = self.cpu.r[14];
        self.cpu.thumb = lr & 1 != 0;
        self.cpu.r[15] = lr & !1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::Stop;

    fn m() -> Machine {
        let mut m = Machine::new();
        m.cpu.r[15] = 0xC000_0000;
        m
    }

    #[test]
    fn ready_hooks_set_the_expected_level_and_the_status_word_and_run_on() {
        let mut m = m();
        m.bus.mem.map(0x9000_0000, 0x1000);
        m.cpu.r[13] = 0x9000_0800;
        m.add_hook(0xC000_0000, Hook::GpioReady);
        m.cpu.r[1] = 1;
        m.cpu.r[12] = 5;
        m.cpu.r[3] = 0xFFFF;
        assert!(!m.run_hook(0xC000_0000));
        assert_eq!(m.cpu.r[3], 1 << 5);
        m.add_hook(0xC000_0004, Hook::StatusReady);
        assert!(!m.run_hook(0xC000_0004));
        assert_eq!(m.read32(0x9000_0814), 1);
    }

    #[test]
    fn library_hooks_serve_through_run_hook_and_return_to_the_caller() {
        use crate::machine::library::Library;
        let mut m = m();
        m.bus.mem.map(0x9000_0000, 0x1_0000);
        m.cpu.r[13] = 0x9000_8000;
        m.write32(0x9000_8000, 4); // stack word: length of the read
        let mut lib = Library::default();
        lib.files.insert(2, vec![9, 8, 7, 6, 5]);
        m.set_library(lib);
        m.add_hook(0xC000_0100, Hook::LibraryRead);
        m.add_hook(0xC000_0200, Hook::LibraryLookup);
        // read(storage, entry 2, offset 1, buf, len 4 on the stack), called from 0xC000_0040
        m.cpu.r[..4].copy_from_slice(&[0x9000_0010, 2, 1, 0x9000_0100]);
        m.cpu.r[14] = 0xC000_0040;
        assert!(m.run_hook(0xC000_0100));
        assert_eq!((m.cpu.r[0], m.cpu.r[15]), (0, 0xC000_0040));
        assert_eq!(
            (0..4)
                .map(|i| m.bus.mem.read8(0x9000_0100 + i))
                .collect::<Vec<_>>(),
            vec![8, 7, 6, 5]
        );
        // lookup of an entry that is not served returns 1
        m.cpu.r[..3].copy_from_slice(&[0x9000_0010, 3, 0x9000_0200]);
        assert!(m.run_hook(0xC000_0200));
        assert_eq!(m.cpu.r[0], 1);
        let lib = m.library.as_ref().unwrap();
        assert_eq!(
            (lib.reads, lib.lookups, lib.served, lib.missed),
            (1, 1, 1, 1)
        );
    }

    #[test]
    fn count_hook_records_entries_and_last_args_and_runs_on() {
        let mut m = m();
        m.add_hook(0xC000_0000, Hook::Count);
        m.cpu.r[0] = 7;
        m.cpu.r[1] = 9;
        assert!(!m.run_hook(0xC000_0000));
        m.cpu.r[0] = 8;
        assert!(!m.run_hook(0xC000_0000));
        assert_eq!(m.hit_counts[&0xC000_0000], (2, [8, 9, 0, 0]));
        assert!(!m.run_hook(0xC000_0004));
    }

    #[test]
    fn has_hook_reports_registered_addresses_only() {
        let mut m = m();
        assert!(!m.has_hook(0xC000_0000));
        m.add_hook(0xC000_0000, Hook::Count);
        assert!(m.has_hook(0xC000_0000));
        assert!(!m.has_hook(0xC000_0004));
    }

    #[test]
    fn capture_hook_records_return_registers_and_runs_on() {
        let mut m = m();
        m.add_hook(0xC000_0000, Hook::Capture);
        m.cpu.r[..4].copy_from_slice(&[0, 0x7c, 7, 0x1234]);
        assert!(!m.run_hook(0xC000_0000));
        assert_eq!(m.return_captures[&0xC000_0000], vec![[0, 0x7c, 7, 0x1234]]);
        assert!(!m.run_hook(0xC000_0004));
    }

    #[test]
    fn capture_hook_stops_recording_at_the_cap() {
        let mut m = m();
        m.add_hook(0xC000_0000, Hook::Capture);
        for _ in 0..super::super::RETURN_CAPTURE_CAP + 5 {
            assert!(!m.run_hook(0xC000_0000));
        }
        assert_eq!(
            m.return_captures[&0xC000_0000].len(),
            super::super::RETURN_CAPTURE_CAP
        );
    }

    #[test]
    fn capture_event_hook_records_observer_event_type_and_lr() {
        let mut m = m();
        m.add_hook(0xC000_0000, Hook::CaptureEvent);
        let ev = 0xC010_0000;
        m.write32(ev + 4, 0xB);
        m.cpu.r[..2].copy_from_slice(&[0x1234, ev]);
        m.cpu.r[14] = 0xC001_2348;
        assert!(!m.run_hook(0xC000_0000));
        assert_eq!(
            m.call_captures[&0xC000_0000],
            vec![[0x1234, ev, 0xB, 0xC001_2348]]
        );
    }

    #[test]
    fn capture_call_hook_records_lr_and_the_entry_arguments_and_runs_on() {
        let mut m = m();
        m.add_hook(0xC000_0000, Hook::CaptureCall);
        m.cpu.r[..4].copy_from_slice(&[4, 0x9403e, 0, 0xDEAD]);
        m.cpu.r[14] = 0xC001_2348;
        assert!(!m.run_hook(0xC000_0000));
        assert_eq!(
            m.call_captures[&0xC000_0000],
            vec![[4, 0x9403e, 0, 0xC001_2348]]
        );
    }

    #[test]
    fn capture_regs_hook_records_the_chosen_registers_and_runs_on() {
        let mut m = m();
        m.add_hook(0xC000_0000, Hook::CaptureRegs([7, 4, 13, 0]));
        m.cpu.r[0] = 1;
        m.cpu.r[4] = 0x44;
        m.cpu.r[7] = 0x77;
        m.cpu.r[13] = 0x7000_0000;
        assert!(!m.run_hook(0xC000_0000));
        assert_eq!(
            m.call_captures[&0xC000_0000],
            vec![[0x77, 0x44, 0x7000_0000, 1]]
        );
    }

    #[test]
    fn return_stub_replaces_function_and_sets_r0() {
        let mut m = m();
        // bl 0xC0000010 ; mov r2,#9 ; ... stub at 0xC0000010
        m.bus.mem.write32(0xC000_0000, 0xEB00_0002);
        m.bus.mem.write32(0xC000_0004, 0xE3A0_2009);
        m.add_hook(0xC000_0010, Hook::Return(0x55));
        let (n, stop) = m.run(2, 0, None);
        assert_eq!((n, stop), (2, Stop::Budget));
        assert_eq!((m.reg(0), m.reg(2)), (0x55, 9));
    }

    #[test]
    fn stub_return_takes_the_instruction_set_from_lr() {
        let mut m = m();
        m.add_hook(0xC000_0100, Hook::Return(1));
        // Thumb caller: lr has bit 0 set
        m.cpu.thumb = true;
        m.cpu.r[14] = 0xC000_0201;
        m.cpu.r[15] = 0xC000_0100;
        assert!(m.run_hook(0xC000_0100));
        assert_eq!((m.cpu.r[15], m.cpu.thumb), (0xC000_0200, true));
        // ARM caller of the same stub, machine left in Thumb state by the callee
        m.cpu.thumb = true;
        m.cpu.r[14] = 0xC000_0300;
        assert!(m.run_hook(0xC000_0100));
        assert_eq!((m.cpu.r[15], m.cpu.thumb), (0xC000_0300, false));
    }

    #[test]
    fn a_stub_returning_to_a_hooked_pc_stops_instead_of_spinning() {
        let mut m = m();
        m.add_hook(0xC000_0100, Hook::Return(1));
        m.cpu.r[14] = 0xC000_0100;
        m.cpu.r[15] = 0xC000_0100;
        let (n, stop) = m.run(1_000, 0, None);
        assert_eq!((n, stop), (0, Stop::HookLoop(0xC000_0100)));
    }

    #[test]
    fn bump_new_hands_out_aligned_blocks() {
        let mut m = m();
        m.heap_top = 0x9000_0000;
        m.add_hook(0xC000_0100, Hook::BumpNew);
        m.cpu.r[14] = 0xC000_0000;
        for expect in [0x9000_0000u32, 0x9000_0010, 0x9000_0030] {
            m.cpu.r[15] = 0xC000_0100;
            m.cpu.r[0] = if expect == 0x9000_0010 { 20 } else { 1 };
            assert!(m.run_hook(0xC000_0100));
            assert_eq!(m.reg(0), expect);
        }
        assert_eq!(m.heap_top, 0x9000_0040);
    }

    #[test]
    fn null_guard_returns_zero_to_the_caller() {
        let mut m = m();
        m.guard_null_calls();
        // mov lr,#0xC0000008 can't be encoded; put lr by hand and jump to 0x20
        m.cpu.r[14] = 0xC000_0008;
        m.cpu.r[15] = 0x20;
        m.cpu.r[0] = 7;
        m.bus.mem.write32(0xC000_0008, 0xE3A0_1001);
        m.run(2, 0, None);
        assert_eq!((m.reg(0), m.reg(1)), (0, 1));
        assert_eq!(m.null_calls, vec![(0x20, 0xC000_0008)]);
    }

    #[test]
    fn skip_zero_r5_and_board_config() {
        let mut m = m();
        m.cpu.r[5] = 9;
        m.add_hook(0xC000_0000, Hook::ZeroR5);
        m.bus.mem.write32(0xC000_0000, 0xE1A0_6005); // mov r6,r5
        m.run(1, 0, None);
        assert_eq!(m.reg(6), 0);
        m.add_hook(0xC000_0004, Hook::SkipInsn);
        m.bus.mem.write32(0xC000_0004, 0xE3A0_7001);
        assert!(m.run_hook(0xC000_0004));
        assert_eq!((m.reg(7), m.reg(15)), (0, 0xC000_0008));
        m.add_hook(0xC000_0008, Hook::BoardConfig);
        m.cpu.r[2] = 0x2000;
        m.bus.mem.write32(0x2000, 5);
        m.cpu.r[14] = 0xC000_0100;
        assert!(m.run_hook(0xC000_0008));
        assert_eq!((m.reg(0), m.bus.mem.read32(0x2000)), (1, 0));
    }
}
