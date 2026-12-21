//! Environment-variable helpers for [`super::FirmwareWorld`].

use crate::arm::ArmHost;
use crate::fx_install_at::{FxInstallAt, HasMachine};
use nord_core::lle_io::{LleEvent, PanelEvent};

/// (organ `pno-key` / `fx-chain`, piano `smp-key`, sample `sy-key`): from engine tick `AT` on,
/// every `EVERY` ticks. Unset or malformed: off (D22 / D136).
pub fn fx_install_from_env() -> Option<(u64, u64)> {
    let v = std::env::var("NS4_LLE_FX_INSTALL").ok()?;
    let (a, e) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, e.trim().parse().ok()?))
}

/// Parses `AT,N` of `NS4_LLE_SMP_PACE`: burst delivery of the SMP's ARM pairs until its `AT`-th
/// FIFO feed, then `N` pairs per audio interrupt.
pub fn parse_smp_pace(v: &str) -> Option<(u64, usize)> {
    let (a, n) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, n.trim().parse().ok()?))
}

/// `NS4_LLE_SMP_PACE=AT,N` (opt-in, off by default) paces the SMP chip of a piano scenario after
/// the boot log: the burst delivery of D275 turns a key's start history into a runaway decode
/// (`docs/research/smp-voice-pitch.md` s2, D205), the pace restores the note (s24 of
/// `golden-audio.md`). Unset or malformed: off.
pub fn smp_pace_from_env() -> Option<(u64, usize)> {
    parse_smp_pace(&std::env::var("NS4_LLE_SMP_PACE").ok()?)
}

/// `NS4_LLE_SMP_NO_BUS_TAP=1` (opt-in, off by default) leaves the SMP chip reading its post stage
/// ring buffer instead of the `SMP_BUS_TAP` stand-in (`0x9404E`). Used for OQ20 measurement M3.
pub fn parse_smp_no_bus_tap(v: &str) -> bool {
    matches!(v.trim(), "1" | "true" | "yes")
}

/// Whether `NS4_LLE_SMP_NO_BUS_TAP` disables the `SMP_BUS_TAP` stand-in.
pub fn smp_no_bus_tap_from_env() -> bool {
    std::env::var("NS4_LLE_SMP_NO_BUS_TAP")
        .ok()
        .is_some_and(|v| parse_smp_no_bus_tap(&v))
}

/// Whether the SY and SMP chips run the D283 default (burst through the boot log, then pace 1):
/// true unless `--legacy-unpaced` or `NS4_LLE_LEGACY_UNPACED` asks for the burst.
pub(super) fn p_default_paced() -> bool {
    !nord_sharc::runner::live_sy::legacy_unpaced()
}

/// `NS4_LLE_FX_AMP=C1,C2` (needs `NS4_LLE_FX_INSTALL`): the amp type of the five amp units of FX
/// core 1 and core 2 (`fx_install_at::apply_unit_types`). Unset or malformed: the unit defaults.
pub fn fx_amp_from_env() -> Option<(u32, u32)> {
    let v = std::env::var("NS4_LLE_FX_AMP").ok()?;
    let (a, b) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Parses `TICK,ID,DELTA[;TICK,ID,DELTA...]` of `NS4_LLE_PANEL`: encoder turns (`ID` is the
/// firmware's own: Program 6, PIANO SELECT 7) at engine tick `TICK`. A malformed entry is skipped.
pub fn parse_panel(v: &str) -> Vec<(u64, LleEvent)> {
    v.split(';')
        .filter_map(|e| {
            let mut it = e.split(',').map(str::trim);
            let at: u64 = it.next()?.parse().ok()?;
            let index: u8 = it.next()?.parse().ok()?;
            let delta: i16 = it.next()?.parse().ok()?;
            Some((at, LleEvent::Panel(PanelEvent::Encoder { index, delta })))
        })
        .collect()
}

/// `NS4_LLE_PANEL` (opt-in, off by default): panel encoder turns added to the scenario's input,
/// so the firmware's own UI path (Program dial, PIANO SELECT) runs ([`crate::panel_seq`], s25 of
/// `golden-audio.md`). Unset: no event.
pub fn panel_from_env() -> Vec<(u64, LleEvent)> {
    std::env::var("NS4_LLE_PANEL").map_or_else(|_| Vec::new(), |v| parse_panel(&v))
}

/// Applies the `NS4_LLE_FX_AMP` types to an install host, when set.
pub(super) fn fx_install<H: ArmHost + HasMachine>(fx: FxInstallAt<H>) -> FxInstallAt<H> {
    let fx = fx.with_edits(crate::fx_unit_edit::from_env());
    match fx_amp_from_env() {
        Some((c1, c2)) => fx.with_amp_types(c1, c2),
        None => fx,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_smp_no_bus_tap_is_strict() {
        assert!(parse_smp_no_bus_tap("1"));
        assert!(parse_smp_no_bus_tap("true"));
        assert!(parse_smp_no_bus_tap("yes"));
        assert!(parse_smp_no_bus_tap(" 1 "));
        assert!(!parse_smp_no_bus_tap("0"));
        assert!(!parse_smp_no_bus_tap(""));
        assert!(!parse_smp_no_bus_tap("no"));
    }

    #[test]
    fn parse_smp_pace_handles_valid_and_invalid_values() {
        assert_eq!(parse_smp_pace("12, 1"), Some((12, 1)));
        assert_eq!(parse_smp_pace("bad"), None);
        assert_eq!(parse_smp_pace("12,nope"), None);
    }

    #[test]
    fn parse_panel_skips_malformed_entries() {
        let evs = parse_panel("10,6,1;bad;20,7,-1");
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].0, 10);
        assert_eq!(evs[1].0, 20);
    }
}
