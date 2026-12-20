//! SFZ MIDI-CC conditions (`locc<N>` / `hicc<N>`, `on_locc<N>` / `on_hicc<N>`, `set_cc<N>`).
//!
//! The engine has no SFZ controller state, so a region is kept or dropped once at load time,
//! evaluated with the controller values the `<control>` header sets (`set_cc<N>=V`, default 0).
//! Accurate Salamander ships its sampled release, hammer noise, pedal noise and pedal resonance
//! as regions gated on CC20..23 and CC64, all off at their `<control>` defaults (CC=0).

/// One CC opcode, split into its kind and controller number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CcOp {
    /// `locc<N>`: region plays only while CC N is at least the value.
    Lo(u8),
    /// `hicc<N>`: region plays only while CC N is at most the value.
    Hi(u8),
    /// `on_locc<N>` / `on_hicc<N>`: the region is fired by a CC change, not by a note.
    Trigger,
    /// `set_cc<N>`: initial value of CC N (`<control>` header).
    Set(u8),
}

/// Parses an opcode name such as `locc64` or `set_cc7`; `None` for every other opcode.
pub(super) fn parse_cc_opcode(key: &str) -> Option<CcOp> {
    let num = |s: &str| s.parse::<u8>().ok().filter(|n| *n < 128);
    if let Some(n) = key
        .strip_prefix("on_locc")
        .or_else(|| key.strip_prefix("on_hicc"))
    {
        return num(n).map(|_| CcOp::Trigger);
    }
    if let Some(n) = key.strip_prefix("locc") {
        return num(n).map(CcOp::Lo);
    }
    if let Some(n) = key.strip_prefix("hicc") {
        return num(n).map(CcOp::Hi);
    }
    key.strip_prefix("set_cc").and_then(num).map(CcOp::Set)
}

/// CC window of a region: `(cc, lo, hi)` entries plus the note-less trigger flag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct CcConditions {
    ranges: Vec<(u8, u8, u8)>,
    triggered: bool,
}

impl CcConditions {
    fn entry(&mut self, cc: u8) -> &mut (u8, u8, u8) {
        if let Some(i) = self.ranges.iter().position(|r| r.0 == cc) {
            return &mut self.ranges[i];
        }
        self.ranges.push((cc, 0, 127));
        self.ranges.last_mut().expect("just pushed")
    }

    /// Applies a `locc` / `hicc` / `on_*cc` opcode value; `Set` is not a region condition.
    pub(super) fn apply(&mut self, op: CcOp, val: &str) {
        match op {
            CcOp::Lo(cc) => {
                if let Ok(v) = val.parse::<u8>() {
                    self.entry(cc).1 = v.min(127);
                }
            }
            CcOp::Hi(cc) => {
                if let Ok(v) = val.parse::<u8>() {
                    self.entry(cc).2 = v.min(127);
                }
            }
            CcOp::Trigger => self.triggered = true,
            CcOp::Set(_) => {}
        }
    }

    /// `true` when a note-on at the controller values `cc` plays the region.
    pub(super) fn active(&self, cc: &[u8; 128]) -> bool {
        !self.triggered
            && self
                .ranges
                .iter()
                .all(|&(n, lo, hi)| (lo..=hi).contains(&cc[n as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opcode_names_split_into_kind_and_controller() {
        assert_eq!(parse_cc_opcode("locc64"), Some(CcOp::Lo(64)));
        assert_eq!(parse_cc_opcode("hicc24"), Some(CcOp::Hi(24)));
        assert_eq!(parse_cc_opcode("on_hicc64"), Some(CcOp::Trigger));
        assert_eq!(parse_cc_opcode("set_cc7"), Some(CcOp::Set(7)));
        assert_eq!(parse_cc_opcode("locc200"), None);
        assert_eq!(parse_cc_opcode("volume_oncc24"), None);
        assert_eq!(parse_cc_opcode("amp_veltrack_oncc99"), None);
    }

    #[test]
    fn region_is_active_only_inside_its_window_at_the_defaults() {
        let mut cc = [0u8; 128];
        let mut gate = CcConditions::default();
        assert!(gate.active(&cc), "no condition: always active");
        gate.apply(CcOp::Lo(20), "1");
        assert!(!gate.active(&cc), "locc20=1 with CC20=0 is off");
        cc[20] = 5;
        assert!(gate.active(&cc));
        gate.apply(CcOp::Hi(20), "4");
        assert!(!gate.active(&cc), "CC20=5 is above hicc20=4");
    }

    #[test]
    fn cc_triggered_regions_never_play_on_a_note() {
        let mut gate = CcConditions::default();
        gate.apply(CcOp::Trigger, "127");
        assert!(!gate.active(&[0; 128]));
    }
}
