//! Opt-in data memory dump of a chip at the end of a golden run (`NS4_LLE_DM_DUMP`).
//!
//! `NS4_LLE_DM_DUMP=name:BASE:LEN[,name:BASE:LEN...]` (BASE hex word address, LEN decimal words)
//! prints `dm name BASE: w0 w1 ...` lines (hex words) to stderr after the last tick. It reads only
//! (`Core::dm_read`) and never changes a run; unset, nothing happens. Used to look at the serial
//! transmit buffers of the tone chips (`docs/research/lle-fx-stage-install.md`).

/// One requested range.
#[derive(Debug, PartialEq, Eq)]
pub struct Range {
    pub name: String,
    pub base: u32,
    pub len: u32,
}

/// Parses the `NS4_LLE_DM_DUMP` text; a malformed item is an error naming it.
pub fn parse(spec: &str) -> Result<Vec<Range>, String> {
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let p: Vec<&str> = item.split(':').collect();
            let [name, base, len] = p[..] else {
                return Err(format!("NS4_LLE_DM_DUMP item {item:?}: want name:BASE:LEN"));
            };
            let base = u32::from_str_radix(base.trim_start_matches("0x"), 16)
                .map_err(|e| format!("NS4_LLE_DM_DUMP item {item:?}: base: {e}"))?;
            let len = len
                .parse()
                .map_err(|e| format!("NS4_LLE_DM_DUMP item {item:?}: len: {e}"))?;
            Ok(Range {
                name: name.into(),
                base,
                len,
            })
        })
        .collect()
}

/// The ranges requested by the environment (none when unset).
pub fn from_env() -> Result<Vec<Range>, String> {
    std::env::var("NS4_LLE_DM_DUMP").map_or(Ok(vec![]), |s| parse(&s))
}

/// One printed line for `words`.
pub fn line(r: &Range, words: &[u32]) -> String {
    let body: Vec<String> = words.iter().map(|w| format!("{w:08x}")).collect();
    format!("dm {} {:#x}: {}", r.name, r.base, body.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_parse_and_bad_items_are_errors() {
        let r = parse("org1:c0000:80,pno1:0xB0000:4").unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].base, r[0].len), (0xC0000, 80));
        assert_eq!(r[1].base, 0xB0000);
        assert!(parse("org1:c0000").is_err());
        assert!(parse("org1:zz:4").is_err());
        assert!(parse("").unwrap().is_empty());
    }

    #[test]
    fn a_line_lists_hex_words() {
        let r = Range {
            name: "x".into(),
            base: 0x10,
            len: 2,
        };
        assert_eq!(line(&r, &[1, 0xFF]), "dm x 0x10: 00000001 000000ff");
    }
}
