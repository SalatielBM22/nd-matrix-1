//! [`FxInstallAt`]: an opt-in [`ArmHost`] that gives the firmware's FX stage pump the free write
//! slots it waits for, and runs the pump lists, so the firmware itself writes the FX stage chain.
//!
//! Why (`docs/research/lle-fx-stage-install.md` s2 rounds 11 to 12): after a program recall the
//! recall flags ten FX stage tasks (`[task + 0x18]` bit 0, state 0) but the pump
//! (`0xC021EEA0 (pump, phase)`) skips each of them at `0xC021F408`: the pool of write slots of the
//! task's DSP channel (`[[pump + 0xC8] + ...]`, count at `container + 0x14`, items from
//! `container + 0x18`, byte `item + 0x12` nonzero = free) is empty in `Arm0` and nothing refills it.
//! With one free slot per channel the pump runs the task through its own writers
//! (`0xC021D928` / `0xC021DA80` / `0xC021DC14`) and sets state 4. What creates the slots on hardware
//! is not found: this host does it, and calls the pumps, which on hardware run from the UI task
//! when an event wakes them. Default off (D22 / D136); the stage values are the firmware's.

use crate::arm::{Arm0, ArmHost, ArmTierStats};
use crate::sound_bind::PianoLayer;
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_arm::machine::Machine;
use nord_core::lle_io::PanelEvent;

/// VERIFIED (run, v1.66 boot, `lle-fx-stage-install.md`): the three pump list objects, each
/// `{count, pump...}` from `list + 4` (14 pumps in all). Heap addresses of this boot; the pump
/// vtable check below refuses anything else.
pub const PUMP_LISTS: [u32; 3] = [0x9118_BB90, 0x9118_7810, 0x9116_E3B0];
/// VERIFIED (run): vtable of a pump object.
pub const PUMP_VTABLE: u32 = 0xC044_3C84;
/// VERIFIED (disassembly of `0xC021EEA0`): the pump function `(pump, phase)`; phase 1 runs the
/// install pass (`0xC021F318` to `0xC021F728`).
pub const PUMP_FN: u32 = 0xC021_EEA0;
/// ASSUMED: guest address of the slot objects this host creates (above the firmware heap, which
/// the scan of `0x9000_0000..0x9200_0000` fills only in part); 64 bytes each.
pub const SLOT_BASE: u32 = 0x9300_0000;
const SLOT_SIZE: u32 = 0x40;
/// Instruction budget of one pump call.
const PUMP_BUDGET: u64 = 20_000_000;

/// First slot kind of the 35 stage rows that reach FX core 1 and FX core 2 (`route::resolve`).
/// VERIFIED (run, `lle-fx-stage-install.md` round 14): kinds `0x23..=0x45` post the rows of FX
/// core 1 (`DM 0xB63EE + 8 k`, step 10 after every fifth row), kinds `0x00..=0x22` those of core 2.
/// The routine pointers each kind computes are valid code only in the image of the core they
/// reach: with the two bases the other way round, FX core 1 got `0x123536` (inside an instruction
/// of `core1_sram.bin`, the entry of a stage of `core2_sram.bin`) and faulted.
pub const KIND_CORE1: u32 = 0x23;
pub const KIND_CORE2: u32 = 0x00;
/// Stage rows one pool holds (the five effects of a layer, [fx-chain-install] s3).
pub const ROWS_PER_POOL: u32 = 5;
/// Rows per core.
const ROWS: u32 = 35;
/// Slot kinds `0x46..=0x57` post the 18 stage rows of the PNO core 1 chain (channel 2 of the row
/// table `0xC0547668`, address `0x2830BD28 + ...`, i.e. `DM 0xC2F4A ...`, channel object 1 = comm 1).
/// VERIFIED (row table read from the booted ARM: kinds `0x46..=0x57` hold channel 2, `ip[2]` = 1;
/// `lle-fx-stage-install.md` round 18).
pub const KIND_PNO1: u32 = 0x46;
const PNO_ROWS: u32 = 18;
/// The pump list whose pumps write the PNO chain (their routine pointers are PNO core 1 entries).
pub const PNO_LIST: u32 = 0x9116_E3B0;

/// Gives every empty slot pool of the pumps in `lists` [`ROWS_PER_POOL`] free slots, each the
/// handle of one stage row: a pump's container `q` is core `q + 1`, and the n-th pool of a core
/// gets rows `5 n .. 5 n + 4` (ASSUMED: the real assignment of rows to pools is not found). Returns
/// the number of slots added. A pump whose vtable is not [`PUMP_VTABLE`] is left alone. `next` is
/// the next free slot address, `filled` the pools filled so far per core.
pub fn fill_pools(
    m: &mut Machine,
    lists: &[u32],
    pno_list: u32,
    next: &mut u32,
    filled: &mut [u32; 3],
) -> usize {
    let mut added = 0;
    for &l in lists {
        let n = m.read32(l);
        for k in 0..=n.min(32) {
            let pump = m.read32(l + 4 + 4 * k);
            if pump == 0 || m.read32(pump) != PUMP_VTABLE {
                continue;
            }
            let v = m.read32(pump + 0xC8);
            let cnt = m.read32(v).min(2);
            for q in 0..cnt {
                let cont = m.read32(v + 4 * q + 4);
                if cont == 0 || m.read32(cont + 0x14) != 0 {
                    continue;
                }
                let (core, base, rows) = if l == pno_list {
                    (2, KIND_PNO1, PNO_ROWS)
                } else if q == 0 {
                    (0, KIND_CORE1, ROWS)
                } else {
                    (1, KIND_CORE2, ROWS)
                };
                let first = (ROWS_PER_POOL * filled[core]) % rows;
                filled[core] += 1;
                for j in 0..ROWS_PER_POOL {
                    for w in 0..SLOT_SIZE / 4 {
                        m.write32(*next + 4 * w, 0);
                    }
                    m.write32(*next, base + (first + j) % rows); // kind = stage row
                    m.write32(*next + 0x10, 0x0001_0000); // byte +0x12 = 1: free
                    m.write32(cont + 0x18 + 4 * j, *next);
                    *next += SLOT_SIZE;
                    added += 1;
                }
                m.write32(cont + 0x14, ROWS_PER_POOL);
            }
        }
    }
    added
}

/// Vtable of the FX unit objects (12: five amp units per FX core, two PNO units).
/// VERIFIED (boot probe: `[unit] = 0xC04437D8`, index at `+4`, type at `+8`, pending type `+0x40`).
pub const UNIT_VTABLE: u32 = 0xC044_37D8;
/// The unit commit `0xC0223708 (unit)`: when pending `[unit + 0x40]` differs from `[unit + 8]` it
/// stores it and calls the type apply `0xC021D064 (unit, type)`, which posts the amp biquads and
/// routine pointers. VERIFIED (disassembly + probe: types 0..=9 post 34 words per unit).
const UNIT_COMMIT: u32 = 0xC022_3708;
/// Heap window scanned for the unit objects.
const UNIT_SCAN: std::ops::Range<u32> = 0x9100_0000..0x9140_0000;

/// Sets the pending type of every FX unit object `i` to `types(i)` (`Some`) and runs the commit.
/// The recall of the harness never runs the unit setter (the units keep the constructor default,
/// core 1 amps 6, core 2 amps 0), so this is the host doing what the recall would. Unit index `0..=4` =
/// amp of FX core 1, `5..=9` core 2 (VERIFIED, probe: the posts land in `k1` / `k2`). Returns the
/// number of units committed.
pub fn apply_unit_types(m: &mut Machine, types: impl Fn(u32) -> Option<u32>) -> usize {
    let mut done = 0;
    let mut a = UNIT_SCAN.start;
    while a < UNIT_SCAN.end {
        if m.read32(a) == UNIT_VTABLE {
            let idx = m.read32(a + 4);
            if let Some(t) = (idx < 12).then(|| types(idx)).flatten() {
                m.write32(a + 0x40, t);
                m.call_preserving(UNIT_COMMIT, &[a], PUMP_BUDGET);
                done += 1;
            }
        }
        a += 4;
    }
    done
}

/// Finds the pump lists in the heap: a count `n` (0..=32, `n + 1` entries) followed by pointers of
/// which at least two and more than half are objects of [`PUMP_VTABLE`] (the real lists hold other
/// entries too), in address order. The heap addresses differ with the program that booted (the
/// organ boot has `0x9116E3B0`, `0x91187810`, `0x9118BB90`). The list with the lowest address is
/// the PNO chain list [`PNO_LIST`] (ASSUMED: the boot allocates in the same order for every
/// program; VERIFIED for the organ boot, whose run reproduces the fixed-address hash).
pub fn find_pump_lists(m: &mut Machine) -> Vec<u32> {
    let is_pump = |m: &mut Machine, p: u32| p != 0 && p & 3 == 0 && m.read32(p) == PUMP_VTABLE;
    let mut out = vec![];
    let mut a = UNIT_SCAN.start;
    while a < UNIT_SCAN.end {
        let n = m.read32(a);
        let first = m.read32(a + 4);
        if n <= 32 && is_pump(m, first) {
            let mut cnt = 0;
            for k in 0..=n {
                let p = m.read32(a + 4 + 4 * k);
                if is_pump(m, p) {
                    cnt += 1;
                }
            }
            if cnt >= 2 && 2 * cnt > n {
                out.push(a);
                a += 4 * (n + 2);
                continue;
            }
        }
        a += 4;
    }
    out
}

/// The distinct pumps of `lists` (vtable-checked).
pub fn pumps(m: &mut Machine, lists: &[u32]) -> Vec<u32> {
    let mut out = vec![];
    for &l in lists {
        let n = m.read32(l);
        for k in 0..=n.min(32) {
            let p = m.read32(l + 4 + 4 * k);
            if p != 0 && m.read32(p) == PUMP_VTABLE && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Runs `inner`; from tick `at` on, every `every` ticks it refills the empty slot pools and runs
/// the pump install pass of every pump.
/// An ARM host whose [`Machine`] the install can reach (`Arm0` and the hosts that wrap it).
pub trait HasMachine {
    fn machine_mut(&mut self) -> &mut Machine;
}

impl HasMachine for Arm0 {
    fn machine_mut(&mut self) -> &mut Machine {
        &mut self.machine
    }
}

pub struct FxInstallAt<H: ArmHost + HasMachine = Arm0> {
    inner: H,
    at: u64,
    every: u64,
    ticks: u64,
    next_slot: u32,
    filled: [u32; 3],
    /// The pump lists found in the heap at the first install tick.
    lists: Vec<u32>,
    /// FX units found once for the `NS4_LLE_ARM_WWATCH_FILE` report (the heap scan is 1M loads).
    units: Vec<u32>,
    /// `NS4_LLE_ARM_WWATCH_FILE`: the report is rewritten at every install pass and on drop.
    watch_file: Option<std::path::PathBuf>,
    /// Amp types to apply to the units of FX core 1 and core 2 at the first install tick.
    amp: Option<[u32; 2]>,
    /// Effect edits dispatched to the FX units at the first install tick ([`crate::fx_unit_edit`]).
    edits: Vec<crate::fx_unit_edit::Edit>,
    /// Units committed (telemetry).
    pub units_applied: usize,
    /// Slots added so far and pump calls made (telemetry).
    pub slots_added: usize,
    pub pump_calls: usize,
    /// Messages the pump calls made for chips other than FX and PNO (comm > 1), dropped.
    pub dropped: usize,
    held: Vec<Message>,
}

impl<H: ArmHost + HasMachine> FxInstallAt<H> {
    /// Also sets the amp type of the five amp units of FX core 1 and of core 2 at the first install
    /// tick ([`apply_unit_types`]).
    pub fn with_amp_types(mut self, core1: u32, core2: u32) -> Self {
        self.amp = Some([core1, core2]);
        self
    }

    /// Dispatches `edits` (`NS4_LLE_FX_EDIT`) to the FX units at the first install tick.
    pub fn with_edits(mut self, edits: Vec<crate::fx_unit_edit::Edit>) -> Self {
        self.edits = edits;
        self
    }

    pub fn new(inner: H, at: u64, every: u64) -> Self {
        Self {
            inner,
            at,
            every: every.max(1),
            ticks: 0,
            next_slot: SLOT_BASE,
            filled: [0; 3],
            lists: Vec::new(),
            units: Vec::new(),
            watch_file: std::env::var_os("NS4_LLE_ARM_WWATCH_FILE").map(Into::into),
            amp: None,
            edits: Vec::new(),
            units_applied: 0,
            slots_added: 0,
            pump_calls: 0,
            dropped: 0,
            held: Vec::new(),
        }
    }
}

impl<H: ArmHost + HasMachine> FxInstallAt<H> {
    /// Sends the `NS4_LLE_ARM_WWATCH` report to `path` (the environment sets it in `new`).
    pub fn with_watch_file(mut self, path: std::path::PathBuf) -> Self {
        self.watch_file = Some(path);
        self
    }

    /// Rewrites the watch report: after every install pass and when the run ends.
    fn write_watch_report(&mut self) {
        let Some(path) = self.watch_file.clone() else {
            return;
        };
        let m = self.inner.machine_mut();
        if self.units.is_empty() {
            self.units = crate::fx_unit_edit::find_units(m);
        }
        crate::arm_wwatch::write_to(&path, m, &self.units);
    }
}

impl<H: ArmHost + HasMachine> Drop for FxInstallAt<H> {
    fn drop(&mut self) {
        self.write_watch_report();
    }
}

impl<H: ArmHost + HasMachine> ArmHost for FxInstallAt<H> {
    fn tick(&mut self) -> Result<(), String> {
        if self.ticks >= self.at && (self.ticks - self.at).is_multiple_of(self.every) {
            // what the ARM sent before the install pass stays as it is
            self.inner.take_messages(&mut self.held);
            let m = self.inner.machine_mut();
            if let (Some([c1, c2]), true) = (self.amp, self.ticks == self.at) {
                self.units_applied = apply_unit_types(m, |i| match i {
                    0..=4 => Some(c1),
                    5..=9 => Some(c2),
                    _ => None,
                });
            }
            if self.ticks == self.at {
                crate::arm_wwatch::arm_env(m);
                crate::fx_unit_edit::apply(m, &self.edits);
            }
            if self.lists.is_empty() {
                self.lists = find_pump_lists(m);
            }
            let pno = self.lists.iter().copied().min().unwrap_or(PNO_LIST);
            self.slots_added +=
                fill_pools(m, &self.lists, pno, &mut self.next_slot, &mut self.filled);
            for p in pumps(m, &self.lists) {
                m.call_preserving(PUMP_FN, &[p, 1], PUMP_BUDGET);
                self.pump_calls += 1;
            }
            // the stages of the organ and synth chips are not what this run measures
            let mut made = Vec::new();
            self.inner.take_messages(&mut made);
            self.dropped += made.iter().filter(|m| m.comm > 1).count();
            self.held.extend(made.into_iter().filter(|m| m.comm <= 1));
            self.write_watch_report();
        }
        self.ticks += 1;
        self.inner.tick()
    }
    fn take_messages(&mut self, out: &mut Vec<Message>) {
        out.append(&mut self.held);
        self.inner.take_messages(out);
    }
    fn midi(&mut self, bytes: &[u8]) {
        self.inner.midi(bytes);
    }
    fn bind_piano(
        &mut self,
        npno: &[u8],
        entry: u32,
        layer: PianoLayer,
        select_arg: u32,
        dsp_ready: bool,
    ) -> Result<String, String> {
        self.inner
            .bind_piano(npno, entry, layer, select_arg, dsp_ready)
    }
    fn panel(&mut self, e: PanelEvent) -> bool {
        self.inner.panel(e)
    }
    fn state_hash(&self) -> u64 {
        self.inner.state_hash()
    }
    fn insns(&self) -> u64 {
        self.inner.insns()
    }
    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        self.inner.set_tier(tier)
    }
    fn tier(&self) -> ArmTier {
        self.inner.tier()
    }
    fn tier_stats(&self) -> Option<ArmTierStats> {
        self.inner.tier_stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list with one pump whose single channel container is empty.
    fn world(m: &mut Machine, vtable: u32) -> (u32, u32) {
        let (list, pump, vec, cont) = (0x9100_0000, 0x9100_0100, 0x9100_0200, 0x9100_0300);
        m.write32(list, 0); // count 0 = one pump (indices 0..=count)
        m.write32(list + 4, pump);
        m.write32(pump, vtable);
        m.write32(pump + 0xC8, vec);
        m.write32(vec, 1);
        m.write32(vec + 4, cont);
        (list, cont)
    }

    #[test]
    fn an_empty_pool_gets_five_row_slots_and_a_filled_one_is_left_alone() {
        let mut m = Machine::new();
        let (list, cont) = world(&mut m, PUMP_VTABLE);
        let (mut next, mut filled) = (SLOT_BASE, [0; 3]);
        assert_eq!(
            fill_pools(&mut m, &[list], PNO_LIST, &mut next, &mut filled),
            5
        );
        assert_eq!(m.read32(cont + 0x14), 5);
        for j in 0..5 {
            let slot = m.read32(cont + 0x18 + 4 * j);
            assert_eq!(
                m.read32(slot),
                KIND_CORE1 + j,
                "kind = stage row j of core 1"
            );
            assert_eq!(
                m.read32(slot + 0x10) >> 16 & 0xFF,
                1,
                "byte +0x12 is the free flag"
            );
        }
        assert_eq!(next, SLOT_BASE + 5 * SLOT_SIZE);
        assert_eq!(filled, [1, 0, 0]);
        assert_eq!(
            fill_pools(&mut m, &[list], PNO_LIST, &mut next, &mut filled),
            0,
            "no second fill"
        );
    }

    #[test]
    fn the_second_container_of_a_pump_gets_the_rows_of_core_2() {
        let mut m = Machine::new();
        let (list, _) = world(&mut m, PUMP_VTABLE);
        let (vec, cont2) = (0x9100_0200, 0x9100_0400);
        m.write32(vec, 2);
        m.write32(vec + 8, cont2);
        let (mut next, mut filled) = (SLOT_BASE, [0; 3]);
        fill_pools(&mut m, &[list], PNO_LIST, &mut next, &mut filled);
        let slot = m.read32(cont2 + 0x18);
        assert_eq!(m.read32(slot), KIND_CORE2);
        assert_eq!(filled, [1, 1, 0]);
    }

    #[test]
    fn the_pumps_of_the_pno_list_get_the_rows_of_the_pno_chain() {
        let mut m = Machine::new();
        let (list, cont) = (PNO_LIST, 0x9100_0300);
        let (pump, vec) = (0x9100_0100, 0x9100_0200);
        m.write32(list, 0);
        m.write32(list + 4, pump);
        m.write32(pump, PUMP_VTABLE);
        m.write32(pump + 0xC8, vec);
        m.write32(vec, 1);
        m.write32(vec + 4, cont);
        let (mut next, mut filled) = (SLOT_BASE, [0; 3]);
        assert_eq!(
            fill_pools(&mut m, &[list], PNO_LIST, &mut next, &mut filled),
            5
        );
        for j in 0..5 {
            let slot = m.read32(cont + 0x18 + 4 * j);
            assert_eq!(m.read32(slot), KIND_PNO1 + j);
        }
        assert_eq!(filled, [0, 0, 1]);
    }

    #[test]
    fn unit_types_go_to_the_pending_word_of_the_units_the_closure_selects() {
        let mut m = Machine::new();
        let (u0, u7, other) = (0x9100_1000, 0x9100_2000, 0x9100_3000);
        for (u, idx) in [(u0, 0), (u7, 7), (other, 3)] {
            m.write32(u, if u == other { 0x1234 } else { UNIT_VTABLE });
            m.write32(u + 4, idx);
        }
        let n = apply_unit_types(&mut m, |i| match i {
            0..=4 => Some(3),
            5..=9 => Some(1),
            _ => None,
        });
        assert_eq!(n, 2, "the object without the unit vtable is skipped");
        assert_eq!(m.read32(u0 + 0x40), 3, "core 1 amp unit");
        assert_eq!(m.read32(u7 + 0x40), 1, "core 2 amp unit");
        assert_eq!(m.read32(other + 0x40), 0);
    }

    #[test]
    fn the_install_host_wraps_arm0_and_the_sample_bind_host() {
        fn wraps<H: ArmHost + HasMachine>() {}
        wraps::<Arm0>();
        wraps::<crate::sample_bind_at::BindAtArm>();
    }

    #[test]
    fn pump_lists_are_found_by_their_pumps_in_the_heap() {
        let mut m = Machine::new();
        let (list, pump1, pump2) = (0x9101_0000, 0x9101_0100, 0x9101_0200);
        m.write32(list, 2);
        m.write32(list + 4, pump1);
        m.write32(list + 8, pump2);
        m.write32(list + 12, 0); // a list may hold other entries
        m.write32(pump1, PUMP_VTABLE);
        m.write32(pump2, PUMP_VTABLE);
        // a lone small count before a non-pump is not a list
        m.write32(0x9102_0000, 2);
        m.write32(0x9102_0004, 0x9102_1000);
        assert_eq!(find_pump_lists(&mut m), vec![list]);
    }

    #[test]
    fn an_object_that_is_not_a_pump_is_not_touched() {
        let mut m = Machine::new();
        let (list, cont) = world(&mut m, 0x1234_5678);
        let (mut next, mut filled) = (SLOT_BASE, [0; 3]);
        assert_eq!(
            fill_pools(&mut m, &[list], PNO_LIST, &mut next, &mut filled),
            0
        );
        assert_eq!(m.read32(cont + 0x14), 0);
        assert!(pumps(&mut m, &[list]).is_empty());
    }

    /// A host with a bare [`Machine`] whose store census is armed.
    struct Bare(Machine);
    impl ArmHost for Bare {
        fn tick(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn take_messages(&mut self, _: &mut Vec<Message>) {}
        fn midi(&mut self, _: &[u8]) {}
        fn state_hash(&self) -> u64 {
            0
        }
        fn insns(&self) -> u64 {
            0
        }
    }
    impl HasMachine for Bare {
        fn machine_mut(&mut self) -> &mut Machine {
            &mut self.0
        }
    }

    #[test]
    fn the_watch_report_is_written_again_when_the_run_ends() {
        let path = std::env::temp_dir().join(format!("ns4-wwatch-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut m = Machine::new();
        crate::arm_wwatch::arm(&mut m, &[(0x9100_0000, 0x9100_0010)]);
        // `at` far away: no install pass runs, so only the end-of-run write can make the file
        let fx = FxInstallAt::new(Bare(m), 1_000_000, 50).with_watch_file(path.clone());
        assert!(!path.exists());
        drop(fx);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("dropped 0"));
    }
}
