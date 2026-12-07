//! Opt-in print of the ARM message router counters (`NS4_LLE_ROUTER_STATS=1`), default off.
//!
//! After the run, one line per `(comm, core, path)` the ARM sent to (`seen`) and per `(comm,
//! core)` that was delivered to a node (`sent`), plus the skipped, counted and L2 counters of
//! [`crate::route::Router`]. An experiment aid for "does the ARM address this core at all"
//! questions (`docs/research/lle-amp-stage.md`, addendum 14).
use crate::route::{Router, CHIP_NAMES};

/// True when `NS4_LLE_ROUTER_STATS` is set to anything but `0` or the empty string.
pub fn enabled() -> bool {
    std::env::var("NS4_LLE_ROUTER_STATS").is_ok_and(|v| !v.is_empty() && v != "0")
}

/// The counters as text, one line each.
pub fn format(r: &Router) -> String {
    let name = |c: u8| CHIP_NAMES.get(c as usize).copied().unwrap_or("?");
    let mut s = String::new();
    for (&(comm, core, path), n) in &r.seen {
        s += &format!("seen {} core {core} path {path}: {n}\n", name(comm));
    }
    for (&(comm, core), n) in &r.sent {
        s += &format!("delivered {} core {core}: {n}\n", name(comm));
    }
    s += &format!(
        "skipped {} counted {} l2_forwarded {} l2_dropped {}\n",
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
        assert!(t.contains("seen FX core 2 path 2: 7\n"), "{t}");
        assert!(t.contains("delivered PNO core 1: 3\n"), "{t}");
        assert!(
            t.contains("skipped 1 counted 0 l2_forwarded 0 l2_dropped 0\n"),
            "{t}"
        );
    }
}
