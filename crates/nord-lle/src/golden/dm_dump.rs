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

/// One `NS4_LLE_DM_POKE` item: write `value` to `DM(addr)` of chip `name` before tick `tick`.
///
/// `NS4_LLE_DM_POKE=name:ADDR:VALUE:TICK,...` (hex ADDR and VALUE, decimal TICK). An experiment
/// aid for "what if this word were set" questions on a run (round 35 of
/// `docs/research/lle-fx-stage-install.md`); unset, nothing happens.
#[derive(Debug, PartialEq, Eq)]
pub struct Poke {
    pub name: String,
    pub addr: u32,
    pub value: u32,
    pub tick: u64,
}

/// Parses the `NS4_LLE_DM_POKE` text; a malformed item is an error naming it.
pub fn parse_pokes(spec: &str) -> Result<Vec<Poke>, String> {
    let hex = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16);
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let bad = |e: String| format!("NS4_LLE_DM_POKE item {item:?}: {e}");
            let p: Vec<&str> = item.split(':').collect();
            let [name, addr, value, tick] = p[..] else {
                return Err(bad("want name:ADDR:VALUE:TICK".into()));
            };
            Ok(Poke {
                name: name.into(),
                addr: hex(addr).map_err(|e| bad(e.to_string()))?,
                value: hex(value).map_err(|e| bad(e.to_string()))?,
                tick: tick
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?,
            })
        })
        .collect()
}

/// The pokes requested by the environment (none when unset).
pub fn pokes_from_env() -> Result<Vec<Poke>, String> {
    std::env::var("NS4_LLE_DM_POKE").map_or(Ok(vec![]), |s| parse_pokes(&s))
}

/// One `NS4_LLE_DM_COPY` item: after every tick copy `len` words from `DM(from_addr)` of chip
/// `from` to `DM(to_addr)` of chip `to`.
///
/// `NS4_LLE_DM_COPY=from:ADDR:to:ADDR:LEN,...` (hex addresses, decimal LEN). An experiment aid for
/// the inter-core data memory window, which the cores do not model (round 43 of
/// `docs/research/lle-fx-stage-install.md`); unset, nothing happens.
#[derive(Debug, PartialEq, Eq)]
pub struct Copy {
    pub from: String,
    pub from_addr: u32,
    pub to: String,
    pub to_addr: u32,
    pub len: u32,
}

/// Parses the `NS4_LLE_DM_COPY` text; a malformed item is an error naming it.
pub fn parse_copies(spec: &str) -> Result<Vec<Copy>, String> {
    let hex = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16);
    spec.split(',')
        .filter(|s| !s.is_empty())
        .map(|item| {
            let bad = |e: String| format!("NS4_LLE_DM_COPY item {item:?}: {e}");
            let p: Vec<&str> = item.split(':').collect();
            let [from, fa, to, ta, len] = p[..] else {
                return Err(bad("want from:ADDR:to:ADDR:LEN".into()));
            };
            Ok(Copy {
                from: from.into(),
                from_addr: hex(fa).map_err(|e| bad(e.to_string()))?,
                to: to.into(),
                to_addr: hex(ta).map_err(|e| bad(e.to_string()))?,
                len: len
                    .parse()
                    .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?,
            })
        })
        .collect()
}

/// The copies requested by the environment (none when unset).
pub fn copies_from_env() -> Result<Vec<Copy>, String> {
    std::env::var("NS4_LLE_DM_COPY").map_or(Ok(vec![]), |s| parse_copies(&s))
}

/// Opt-in per tick trace: `NS4_LLE_DM_TRACE=name:BASE:LEN,...` and `NS4_LLE_DM_TRACE_FILE=PATH`.
///
/// Appends one `tick name BASE: words` line per range after every tick (read only; unset, nothing
/// happens and no file is written). Used to follow the FX input buses `DM 0xC0458 / 0xC0460 /
/// 0xC0468` over time (round 32 of `docs/research/lle-fx-stage-install.md`).
pub struct Trace {
    pub ranges: Vec<Range>,
    pub out: String,
    pub path: std::path::PathBuf,
}

impl Trace {
    /// The trace requested by the environment, if any.
    pub fn from_env() -> Result<Option<Self>, String> {
        let Ok(spec) = std::env::var("NS4_LLE_DM_TRACE") else {
            return Ok(None);
        };
        let path = std::env::var_os("NS4_LLE_DM_TRACE_FILE")
            .ok_or("NS4_LLE_DM_TRACE needs NS4_LLE_DM_TRACE_FILE=PATH")?;
        Ok(Some(Self {
            ranges: parse(&spec)?,
            out: String::new(),
            path: path.into(),
        }))
    }

    /// Adds the line of `tick` for range `r` read as `words`.
    pub fn push(&mut self, tick: u64, r: &Range, words: &[u32]) {
        self.out.push_str(&format!(
            "{tick} {}
",
            line(r, words)
        ));
    }

    /// Writes the collected lines to the file.
    pub fn finish(&self) -> Result<(), String> {
        std::fs::write(&self.path, &self.out).map_err(|e| format!("{}: {e}", self.path.display()))
    }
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
    fn a_trace_collects_one_line_per_push_and_writes_them() {
        let path = std::env::temp_dir().join("ns4_dm_trace_test.txt");
        let mut t = Trace {
            ranges: parse("x:10:2").unwrap(),
            out: String::new(),
            path: path.clone(),
        };
        let r = Range {
            name: "x".into(),
            base: 0x10,
            len: 2,
        };
        t.push(0, &r, &[1, 2]);
        t.push(1, &r, &[3, 4]);
        t.finish().unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(
            text,
            "0 dm x 0x10: 00000001 00000002
1 dm x 0x10: 00000003 00000004
"
        );
    }

    #[test]
    fn pokes_parse_and_bad_items_are_errors() {
        let p = parse_pokes("fx1:c2893:3f800000:100,fx1:0xC2894:1:7").unwrap();
        assert_eq!(
            p[0],
            Poke {
                name: "fx1".into(),
                addr: 0xC2893,
                value: 0x3F80_0000,
                tick: 100
            }
        );
        assert_eq!((p[1].addr, p[1].value, p[1].tick), (0xC2894, 1, 7));
        assert!(parse_pokes("fx1:c2893:3f800000").is_err());
        assert!(parse_pokes("fx1:zz:1:1").is_err());
        assert!(parse_pokes("fx1:1:1:x").is_err());
        assert!(parse_pokes("").unwrap().is_empty());
    }

    #[test]
    fn copies_parse_and_bad_items_are_errors() {
        let c = parse_copies("pno1:a2c0000:pno2:c0000:512,a:1:b:2:3").unwrap();
        assert_eq!(
            c[0],
            Copy {
                from: "pno1".into(),
                from_addr: 0xA2C_0000,
                to: "pno2".into(),
                to_addr: 0xC_0000,
                len: 512
            }
        );
        assert_eq!(c.len(), 2);
        assert!(parse_copies("a:1:b:2").is_err());
        assert!(parse_copies("a:x:b:2:3").is_err());
        assert!(parse_copies("a:1:b:2:z").is_err());
        assert!(parse_copies("").unwrap().is_empty());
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
