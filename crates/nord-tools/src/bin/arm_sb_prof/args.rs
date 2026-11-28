//! Command line of `arm-sb-prof`.

use std::path::PathBuf;

pub const USAGE: &str =
    "usage: arm-sb-prof <bank0_CODE.bin> <bank0_SRAM.bin> <eeprom_image_256k.bin> \
[--tier t1|sb] [--prelude-scale N] [--warm N] [--ticks N] [--tick-insns N] [--hot N] [--check]";

/// Which executor the measured window uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// `Machine::run` (predecode cache, the baseline).
    T1,
    /// `run_sb_full` with the superblock tier on.
    Sb,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub code: PathBuf,
    pub sram: PathBuf,
    pub eeprom: PathBuf,
    pub tier: Tier,
    /// Percent of the phase lengths run (on the T1 idle-skipping path) before the window.
    pub prelude_scale: u64,
    /// Ticks run in the window's mode before the counters start (cache warm-up).
    pub warm: u64,
    /// Ticks of the measured window.
    pub ticks: u64,
    pub tick_insns: u64,
    pub hot: u16,
    /// Run both tiers from the same booted state and fail unless every observable matches.
    pub check: bool,
}

/// Parse the arguments after the program name.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let (mut files, mut a) = (
        Vec::new(),
        Args {
            code: PathBuf::new(),
            sram: PathBuf::new(),
            eeprom: PathBuf::new(),
            tier: Tier::Sb,
            prelude_scale: 10,
            warm: 2,
            ticks: 8,
            tick_insns: 200_000,
            hot: 24,
            check: false,
        },
    );
    let mut it = args.into_iter();
    let num = |it: &mut dyn Iterator<Item = String>, name: &str| -> Result<u64, String> {
        it.next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("{name} needs a number"))
    };
    while let Some(s) = it.next() {
        match s.as_str() {
            "--tier" => {
                a.tier = match it.next().as_deref() {
                    Some("t1") => Tier::T1,
                    Some("sb") => Tier::Sb,
                    _ => return Err("--tier is t1 or sb".into()),
                }
            }
            "--prelude-scale" => a.prelude_scale = num(&mut it, "--prelude-scale")?,
            "--warm" => a.warm = num(&mut it, "--warm")?,
            "--ticks" => a.ticks = num(&mut it, "--ticks")?,
            "--tick-insns" => a.tick_insns = num(&mut it, "--tick-insns")?,
            "--hot" => a.hot = num(&mut it, "--hot")?.min(u64::from(u16::MAX)) as u16,
            "--check" => a.check = true,
            "-h" | "--help" => return Err(USAGE.into()),
            o if o.starts_with("--") => return Err(format!("unknown option {o}\n{USAGE}")),
            _ => files.push(PathBuf::from(s)),
        }
    }
    let [code, sram, eeprom]: [PathBuf; 3] = files
        .try_into()
        .map_err(|_| format!("expected three input files\n{USAGE}"))?;
    if a.ticks == 0 || a.tick_insns == 0 {
        return Err("--ticks and --tick-insns must be positive".into());
    }
    (a.code, a.sram, a.eeprom) = (code, sram, eeprom);
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn defaults_and_options_parse() {
        let a = parse_args(v(&["c", "s", "e"])).unwrap();
        assert_eq!(
            (a.tier, a.warm, a.ticks, a.tick_insns, a.hot, a.check),
            (Tier::Sb, 2, 8, 200_000, 24, false)
        );
        let a = parse_args(v(&[
            "--tier", "t1", "c", "--ticks", "3", "s", "--hot", "0", "e", "--check",
        ]))
        .unwrap();
        assert_eq!((a.tier, a.ticks, a.hot, a.check), (Tier::T1, 3, 0, true));
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(parse_args(v(&["c", "s"])).is_err());
        assert!(parse_args(v(&["c", "s", "e", "--ticks", "0"])).is_err());
        assert!(parse_args(v(&["c", "s", "e", "--tier", "x"])).is_err());
        assert!(parse_args(v(&["c", "s", "e", "--nope"])).is_err());
        assert!(parse_args(v(&["c", "s", "e", "--warm"])).is_err());
    }
}
