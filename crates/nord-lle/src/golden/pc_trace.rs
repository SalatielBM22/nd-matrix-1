//! Opt-in pc-range trace of one chip (`NS4_LLE_PC_TRACE`, `NS4_LLE_PC_TRACE_FILE`), default off.
//!
//! `NS4_LLE_PC_TRACE=name:LOPC:HIPC:LIMIT[:DMBASE:DMCOUNT]` (hex pcs and DM base, decimal limit
//! and count) switches on the core's own step trace ([`nord_sharc::core::Core::trace`]): every
//! executed instruction with `LOPC <= pc <= HIPC` logs the pc and the R, S, I and M register
//! files (and `DMCOUNT` data words from `DMBASE`) until `LIMIT` lines exist; after the run the
//! lines go to `NS4_LLE_PC_TRACE_FILE`. Only the interpreter tier runs through `Core::step`.
//! An experiment aid for "where does this routine read its input" questions (round 47 of
//! `docs/research/lle-fx-stage-install.md` follow-ups, `docs/research/lle-amp-stage.md`).
use nord_sharc::core::Core;

/// One parsed `NS4_LLE_PC_TRACE` request.
#[derive(Debug, PartialEq, Eq)]
pub struct PcTrace {
    pub name: String,
    pub lo: u32,
    pub hi: u32,
    pub limit: usize,
    pub dm: (u32, u32),
}

/// Parses the `NS4_LLE_PC_TRACE` text; an error names the bad part.
pub fn parse(spec: &str) -> Result<PcTrace, String> {
    let bad = |e: String| format!("NS4_LLE_PC_TRACE {spec:?}: {e}");
    let p: Vec<&str> = spec.split(':').collect();
    if p.len() != 4 && p.len() != 6 {
        return Err(bad("want name:LOPC:HIPC:LIMIT[:DMBASE:DMCOUNT]".into()));
    }
    let hex = |s: &str| {
        u32::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| bad(e.to_string()))
    };
    let dec = |s: &str| s.parse::<u32>().map_err(|e| bad(e.to_string()));
    let dm = if p.len() == 6 {
        (hex(p[4])?, dec(p[5])?)
    } else {
        (0, 0)
    };
    Ok(PcTrace {
        name: p[0].into(),
        lo: hex(p[1])?,
        hi: hex(p[2])?,
        limit: dec(p[3])? as usize,
        dm,
    })
}

/// The request in the environment (none when unset).
pub fn from_env() -> Result<Option<PcTrace>, String> {
    std::env::var("NS4_LLE_PC_TRACE")
        .ok()
        .map(|s| parse(&s))
        .transpose()
}

impl PcTrace {
    /// Switches the trace on in `core`.
    pub fn apply(&self, core: &mut Core) {
        core.trace = Some((self.lo, self.hi, self.limit));
        core.trace_dm = self.dm;
        core.trace_log.clear();
    }

    /// Writes the lines of `core` to `NS4_LLE_PC_TRACE_FILE` (an error when it is not set).
    pub fn write(&self, core: &Core) -> Result<(), String> {
        let path = std::env::var_os("NS4_LLE_PC_TRACE_FILE")
            .ok_or("NS4_LLE_PC_TRACE needs NS4_LLE_PC_TRACE_FILE=PATH")?;
        std::fs::write(&path, core.trace_log.join("\n") + "\n")
            .map_err(|e| format!("{}: {e}", path.to_string_lossy()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_parse_and_bad_ones_are_errors() {
        let t = parse("fx1:124af2:124b20:50:c0000:4").unwrap();
        assert_eq!(
            (t.lo, t.hi, t.limit, t.dm),
            (0x124AF2, 0x124B20, 50, (0xC_0000, 4))
        );
        assert_eq!(parse("fx1:1:2:3").unwrap().dm, (0, 0));
        assert!(parse("fx1:1:2").is_err() && parse("fx1:zz:2:3").is_err());
    }

    #[test]
    fn apply_sets_the_core_trace_and_write_needs_a_file() {
        let mut c = Core::new(&[]);
        let t = parse("x:10:20:5").unwrap();
        t.apply(&mut c);
        assert_eq!(c.trace, Some((0x10, 0x20, 5)));
    }
}
