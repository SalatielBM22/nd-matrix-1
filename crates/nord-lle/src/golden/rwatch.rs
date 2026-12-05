//! Opt-in data read watch of one chip (`NS4_LLE_DM_RWATCH`, `NS4_LLE_DM_RWATCH_FILE`), default off.
//!
//! `NS4_LLE_DM_RWATCH=name:ADDR:LEN:LIMIT` (hex ADDR, decimal LEN and LIMIT) switches on the
//! core's load watch ([`nord_sharc::core::Core::rwatch`]): the first `LIMIT` loads from
//! `ADDR..ADDR+LEN` are recorded as `(pc, address)`. After the run `NS4_LLE_DM_RWATCH_FILE`
//! gets one line `pc <hex> reads <n> first <hex addr>` per distinct pc, most frequent first.
//! Only the interpreter tier loads through `Core::dm_read` with the watch check.
//! An experiment aid for "who reads this buffer" questions (`docs/research/lle-amp-stage.md`).
use nord_sharc::core::Core;
use std::collections::BTreeMap;

/// One parsed `NS4_LLE_DM_RWATCH` request.
#[derive(Debug, PartialEq, Eq)]
pub struct Rwatch {
    pub name: String,
    pub addr: u32,
    pub len: u32,
    pub limit: usize,
}

/// Parses the `NS4_LLE_DM_RWATCH` text; an error names the bad part.
pub fn parse(spec: &str) -> Result<Rwatch, String> {
    let bad = |e: String| format!("NS4_LLE_DM_RWATCH {spec:?}: {e}");
    let p: Vec<&str> = spec.split(':').collect();
    let [name, addr, len, limit] = p[..] else {
        return Err(bad("want name:ADDR:LEN:LIMIT".into()));
    };
    Ok(Rwatch {
        name: name.into(),
        addr: u32::from_str_radix(addr.trim_start_matches("0x"), 16)
            .map_err(|e| bad(e.to_string()))?,
        len: len
            .parse()
            .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?,
        limit: limit
            .parse()
            .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?,
    })
}

/// The request in the environment (none when unset).
pub fn from_env() -> Result<Option<Rwatch>, String> {
    std::env::var("NS4_LLE_DM_RWATCH")
        .ok()
        .map(|s| parse(&s))
        .transpose()
}

/// Per distinct pc: `(pc, reads, first address)`, most frequent first.
pub fn summarize(hits: &[(u32, u32)]) -> Vec<(u32, usize, u32)> {
    let mut m: BTreeMap<u32, (usize, u32)> = BTreeMap::new();
    for &(pc, a) in hits {
        m.entry(pc).or_insert((0, a)).0 += 1;
    }
    let mut v: Vec<_> = m.into_iter().map(|(pc, (n, a))| (pc, n, a)).collect();
    v.sort_by_key(|&(pc, n, _)| (std::cmp::Reverse(n), pc));
    v
}

impl Rwatch {
    /// Switches the watch on in `core`.
    pub fn apply(&self, core: &mut Core) {
        core.rwatch = self.addr;
        core.rwatch_len = self.len;
        core.rwatch_on = true;
        core.watch_limit = self.limit;
        core.rwatch_hits.clear();
    }

    /// Writes the summary of `core` to `NS4_LLE_DM_RWATCH_FILE` (an error when it is not set).
    pub fn write(&self, core: &Core) -> Result<(), String> {
        let path = std::env::var_os("NS4_LLE_DM_RWATCH_FILE")
            .ok_or("NS4_LLE_DM_RWATCH needs NS4_LLE_DM_RWATCH_FILE=PATH")?;
        let text: String = summarize(&core.rwatch_hits)
            .iter()
            .map(|(pc, n, a)| format!("pc {pc:x} reads {n} first {a:x}\n"))
            .collect();
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.to_string_lossy()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_parse_and_bad_ones_are_errors() {
        let r = parse("fx1:b62be:16:1000").unwrap();
        assert_eq!((r.addr, r.len, r.limit), (0xB_62BE, 16, 1000));
        assert!(parse("fx1:b62be:16").is_err() && parse("fx1:zz:1:1").is_err());
    }

    #[test]
    fn hits_are_grouped_by_pc_most_frequent_first() {
        let s = summarize(&[(5, 10), (7, 11), (5, 12), (5, 13)]);
        assert_eq!(s, vec![(5, 3, 10), (7, 1, 11)]);
    }

    #[test]
    fn apply_arms_the_core_watch() {
        let mut c = Core::new(&[]);
        parse("x:100:4:9").unwrap().apply(&mut c);
        assert!(c.rwatch_on && c.rwatch == 0x100 && c.rwatch_len == 4 && c.watch_limit == 9);
    }
}
