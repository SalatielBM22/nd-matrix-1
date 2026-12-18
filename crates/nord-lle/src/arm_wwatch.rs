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

/// [`arm`] with the windows and call hooks of the environment; a refused address is named on
/// stderr.
pub fn arm_env(m: &mut Machine) {
    arm(m, &from_env());
    for a in hook_calls(m, &calls_from_env()) {
        eprintln!("NS4_LLE_ARM_CALLS: {a:08x} already has a hook, not captured");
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
}
