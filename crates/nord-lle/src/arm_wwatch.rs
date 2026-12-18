//! Opt-in ARM store census for the FX install runs (`NS4_LLE_ARM_WWATCH`, `NS4_LLE_ARM_WWATCH_FILE`),
//! default off, measurement only.
//!
//! `NS4_LLE_ARM_WWATCH=LO-HI[,LO-HI...]` (hex, `[LO, HI)`) arms [`nord_arm::machine::regtrace`] on
//! the booted ARM at the first install tick of [`crate::fx_install_at::FxInstallAt`]. Every install
//! pass rewrites `NS4_LLE_ARM_WWATCH_FILE` with one line `addr pc value count` per distinct store
//! and, per FX unit object, `unit <addr> +<off> <ptr> [+34] <w> [+38] <w>` for the module pointers
//! at `unit + 0x208 .. 0x250`, so the record of a module can be found before a narrow second run
//! (`docs/research/lle-program-reverb.md`: who sets `[obj + 0x34]`, `[obj + 0x38]`).
//! It changes no guest state, so the run digest of an unwatched run is unchanged.

use nord_arm::machine::{Hook, Machine};

/// ASSUMED: module pointer window of the FX unit class (`fx-type-map.md` s3 lists the
/// constructors at `unit + 0x208 ..`); it is only printed, nothing depends on it.
const MODULES: std::ops::Range<u32> = 0x208..0x250;

/// Parses `LO-HI,...` (hex); an error names the bad item.
pub fn parse(spec: &str) -> Result<Vec<(u32, u32)>, String> {
    let hex = |s: &str| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16);
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let bad = |e: String| format!("NS4_LLE_ARM_WWATCH item {item:?}: {e}");
            let (lo, hi) = item.split_once('-').ok_or(bad("want LO-HI".into()))?;
            let (lo, hi) = (
                hex(lo).map_err(|e| bad(e.to_string()))?,
                hex(hi).map_err(|e| bad(e.to_string()))?,
            );
            (lo < hi)
                .then_some((lo, hi))
                .ok_or(bad("LO must be below HI".into()))
        })
        .collect()
}

/// The windows of the environment; unset or malformed is none (off).
pub fn from_env() -> Vec<(u32, u32)> {
    std::env::var("NS4_LLE_ARM_WWATCH")
        .ok()
        .and_then(|v| parse(&v).ok())
        .unwrap_or_default()
}

/// Arms the census on `m` for `windows` (nothing when empty).
pub fn arm(m: &mut Machine, windows: &[(u32, u32)]) {
    if !windows.is_empty() {
        m.bus.watch_registers(windows);
    }
}

/// The report text: the stores seen, then the module pointers of every FX unit in `units`.
pub fn report(m: &mut Machine, units: &[u32]) -> String {
    let mut out = String::new();
    if let Some(t) = &m.bus.trace {
        for ((a, pc, v), n) in &t.stores {
            out += &format!("store {a:08x} pc {pc:08x} value {v:08x} count {n}\n");
        }
        out += &format!("dropped {}\n", t.dropped);
    }
    for (a, rows) in &m.call_captures {
        if rows.len() >= nord_arm::machine::CALL_CAPTURE_CAP {
            out += &format!(
                "truncated call {a:08x} at {} rows: later callers are not listed\n",
                rows.len()
            );
        }
        for r in rows {
            out += &format!(
                "call {a:08x} r0 {:08x} r1 {:08x} r2 {:08x} lr {:08x}\n",
                r[0], r[1], r[2], r[3]
            );
        }
    }
    for &u in units {
        for off in MODULES.step_by(4) {
            let p = m.read32(u + off);
            if p >= 0x9000_0000 {
                let (w34, w38) = (m.read32(p + 0x34), m.read32(p + 0x38));
                out += &format!("unit {u:08x} +{off:x} {p:08x} [+34] {w34:08x} [+38] {w38:08x}\n");
            }
        }
    }
    out
}

/// Where the report goes and the FX units it lists (scanned once: the heap scan is 1M loads).
#[derive(Debug, Default)]
pub struct WatchReport {
    path: Option<std::path::PathBuf>,
    windows: Vec<(u32, u32)>,
    calls: Vec<u32>,
    armed: bool,
    units: Vec<u32>,
}

impl WatchReport {
    /// `NS4_LLE_ARM_WWATCH_FILE` (none when unset).
    pub fn from_env() -> Self {
        let mut w = Self::to(std::env::var_os("NS4_LLE_ARM_WWATCH_FILE").map(Into::into));
        w.windows = from_env();
        w.calls = calls_from_env();
        w
    }

    /// A report to `path` (none writes nothing).
    pub fn to(path: Option<std::path::PathBuf>) -> Self {
        Self {
            path,
            units: Vec::new(),
            windows: Vec::new(),
            calls: Vec::new(),
            armed: false,
        }
    }

    /// Arms the store census and the call captures once (the later calls do nothing); a call
    /// address that already has a hook is refused, with a stderr note.
    pub fn arm(&mut self, m: &mut Machine) {
        if std::mem::replace(&mut self.armed, true) {
            return;
        }
        arm(m, &self.windows);
        for a in hook_calls(m, &self.calls) {
            eprintln!("NS4_LLE_ARM_CALLS: {a:08x} already has a hook, not captured");
        }
    }

    /// Rewrites the file (after every install pass and when the run ends); nothing when off.
    pub fn write(&mut self, m: &mut Machine) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.units.is_empty() {
            self.units = crate::fx_unit_edit::find_units(m);
        }
        write_to(&path, m, &self.units);
    }
}

/// Writes [`report`] to `path` (a write error is ignored).
pub fn write_to(path: &std::path::Path, m: &mut Machine, units: &[u32]) {
    let text = report(m, units);
    let _ = std::fs::write(path, text);
}

/// Entry addresses of `NS4_LLE_ARM_CALLS=ADDR[,ADDR...]` (hex): each gets `Hook::CaptureCall`, the
/// report lists `call ADDR r0 r1 r2 lr` per captured call (who calls `ADDR`, with which object).
pub fn calls_from_env() -> Vec<u32> {
    std::env::var("NS4_LLE_ARM_CALLS")
        .map(|v| {
            v.split(',')
                .filter_map(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Puts `Hook::CaptureCall` on each of `addrs` that has no hook yet and returns the addresses it
/// refused: a capture there would replace the firmware stand-in (a `DspRead`, a return stub) and
/// change guest behaviour.
pub fn hook_calls(m: &mut Machine, addrs: &[u32]) -> Vec<u32> {
    let mut refused = Vec::new();
    for &a in addrs {
        if m.has_hook(a) {
            refused.push(a);
        } else {
            m.add_hook(a, Hook::CaptureCall);
        }
    }
    refused
}

/// The report is written once more when the run ends: the last pump calls and ticks after the
/// final install pass show up in it.
impl<H: crate::arm::ArmHost + crate::fx_install_at::HasMachine> Drop
    for crate::fx_install_at::FxInstallAt<H>
{
    fn drop(&mut self) {
        self.watch.write(self.inner.machine_mut());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_parse_and_bad_ones_are_named() {
        assert_eq!(
            parse("9100f000-9100f040,0x10-0x20"),
            Ok(vec![(0x9100_F000, 0x9100_F040), (0x10, 0x20)])
        );
        assert!(parse("10").unwrap_err().contains("LO-HI"));
        assert!(parse("20-10").unwrap_err().contains("below"));
        assert_eq!(parse(""), Ok(vec![]));
    }

    #[test]
    fn the_report_lists_the_module_pointers_of_a_unit_with_their_two_length_words() {
        let mut m = Machine::new();
        m.bus.mem.map(0x9100_0000, 0x1000);
        arm(&mut m, &[(0x9100_0100, 0x9100_0104)]);
        assert!(m.bus.trace.is_some());
        m.write32(0x9100_0000 + 0x208, 0x9100_0400);
        m.write32(0x9100_0434, 0xAA);
        let r = report(&mut m, &[0x9100_0000]);
        assert!(r.contains("unit 91000000 +208 91000400 [+34] 000000aa [+38] 00000000"));
        assert!(!r.contains("+20c"));
        m.call_captures.insert(
            0xC020_FECC,
            vec![[0x9117_4A70, 0x9117_4A70, 0, 0xC021_203C]],
        );
        let r = report(&mut m, &[]);
        assert!(r.contains("call c020fecc r0 91174a70 r1 91174a70 r2 00000000 lr c021203c"));
    }

    #[test]
    fn a_capture_never_replaces_a_hook_that_is_already_there() {
        let mut m = Machine::new();
        m.add_hook(0xC000_1000, Hook::DspRead);
        let refused = hook_calls(&mut m, &[0xC000_1000, 0xC000_2000]);
        assert_eq!(refused, vec![0xC000_1000]);
        assert!(m.has_hook(0xC000_2000));
    }

    #[test]
    fn a_full_call_capture_is_flagged_in_the_report() {
        let mut m = Machine::new();
        let full = vec![[0u32; 4]; nord_arm::machine::CALL_CAPTURE_CAP];
        m.call_captures.insert(0xC020_FECC, full);
        m.call_captures.insert(0xC020_FED0, vec![[0; 4]; 3]);
        let r = report(&mut m, &[]);
        assert!(r.contains("truncated call c020fecc"));
        assert!(!r.contains("truncated call c020fed0"));
    }

    use crate::arm::ArmHost;
    /// A host with a bare [`Machine`] whose store census is armed.
    struct Bare(Machine);
    impl ArmHost for Bare {
        fn tick(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn take_messages(&mut self, _: &mut Vec<nord_arm::machine::system::Message>) {}
        fn midi(&mut self, _: &[u8]) {}
        fn state_hash(&self) -> u64 {
            0
        }
        fn insns(&self) -> u64 {
            0
        }
    }
    impl crate::fx_install_at::HasMachine for Bare {
        fn machine_mut(&mut self) -> &mut Machine {
            &mut self.0
        }
    }

    #[test]
    fn the_watch_report_is_written_again_when_the_run_ends() {
        let path = std::env::temp_dir().join(format!("ns4-wwatch-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut m = Machine::new();
        arm(&mut m, &[(0x9100_0000, 0x9100_0010)]);
        // `at` far away: no install pass runs, so only the end-of-run write can make the file
        let mut fx = crate::fx_install_at::FxInstallAt::new(Bare(m), 1_000_000, 50);
        fx.watch = WatchReport::to(Some(path.clone()));
        assert!(!path.exists());
        drop(fx);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("dropped 0"));
    }

    #[test]
    fn a_call_hook_is_armed_before_the_amp_types_commit_the_units() {
        let mut m = Machine::new();
        m.bus.mem.map(0x9100_0000, 0x1000);
        m.bus.mem.map(0xC022_3000, 0x1000);
        m.write32(0xC022_3708, 0xE12F_FF1E); // bx lr: the unit commit returns at once
        m.write32(0x9100_0000, crate::fx_install_at::UNIT_VTABLE);
        m.write32(0x9100_0004, 3); // unit index 3: amp of FX core 1
        let mut fx = crate::fx_install_at::FxInstallAt::new(Bare(m), 0, 50).with_amp_types(7, 0);
        fx.watch = WatchReport::to(None);
        fx.watch.calls = vec![0xC022_3708];
        fx.tick().unwrap();
        assert_eq!(fx.units_applied, 1, "the commit ran for the unit");
        let rows = &fx.inner.0.call_captures[&0xC022_3708];
        assert_eq!(rows.len(), 1, "and the capture saw that call");
        assert_eq!(rows[0][0], 0x9100_0000);
    }
}
