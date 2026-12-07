//! Opt-in print of the ARM message router counters (`NS4_LLE_ROUTER_STATS=1`), default off.
//!
//! After the run, one line per router classification bucket `(comm, core, path)` (`seen`) and
//! per `(comm, core)` delivered to a node (`delivered`), plus the skipped, counted and L2
//! counters of [`crate::route::Router`]. `seen` is the bucket the router classified a message
//! into, not always the core that received it: an L2 window store (`0x20000000..0x28000000`) is
//! classified as core 1 and forwarded to core 2 of the same chip when the chip has one (else counted under `l2_dropped`), and is counted under
//! `l2_forwarded`, not under `delivered`. An experiment aid for "does the ARM address this core
//! at all" questions (`docs/research/lle-amp-stage.md`, addendum 14).
use crate::route::{Router, CHIP_NAMES};

/// True for any `NS4_LLE_ROUTER_STATS` value except the empty string and `0`.
fn on(v: &str) -> bool {
    !v.is_empty() && v != "0"
}

/// True when `NS4_LLE_ROUTER_STATS` is set to anything but `0` or the empty string.
pub fn enabled() -> bool {
    std::env::var("NS4_LLE_ROUTER_STATS").is_ok_and(|v| on(&v))
}

/// The text to print after a run: `None` when the switch `on` is off.
pub fn report(on: bool, r: &Router) -> Option<String> {
    on.then(|| format(r))
}

/// The counters as text, one line each.
pub fn format(r: &Router) -> String {
    let name = |c: u8| CHIP_NAMES.get(c as usize).copied().unwrap_or("?");
    let mut s = String::new();
    for (&(comm, core, path), n) in &r.seen {
        s += &format!("seen {} bucket core {core} path {path}: {n}\n", name(comm));
    }
    for (&(comm, core), n) in &r.sent {
        s += &format!("delivered {} core {core}: {n}\n", name(comm));
    }
    s += &format!(
        "skipped {} counted {} l2_forwarded {} (counted in the core 1 seen bucket, forwarded to core 2, not in delivered; no core 2 node: l2_dropped) l2_dropped {}\n",
        r.skipped, r.counted, r.l2_forwarded, r.l2_dropped
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_print_one_line_each_with_chip_names() {
        let mut r = Router::default();
        r.seen.insert((0, 2, 2), 7);
        r.sent.insert((1, 1), 3);
        r.skipped = 1;
        let t = format(&r);
        assert!(t.contains("seen FX bucket core 2 path 2: 7\n"), "{t}");
        assert!(t.contains("delivered PNO core 1: 3\n"), "{t}");
        assert!(t.contains("skipped 1 counted 0 l2_forwarded 0"), "{t}");
    }

    #[test]
    fn the_report_exists_only_when_the_switch_is_on() {
        let r = Router::default();
        assert_eq!(report(false, &r), None);
        assert_eq!(report(true, &r), Some(format(&r)));
    }

    #[test]
    fn only_unset_empty_and_zero_leave_the_print_off() {
        assert!(!on("") && !on("0"));
        assert!(on("1") && on("yes") && on("00"));
    }
}
