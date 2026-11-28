//! Command line of `lle-gates`.

use crate::load::LOAD_LIMIT_PCT;
use std::path::PathBuf;

pub const USAGE: &str = "usage: lle-gates [--fw DIR] [--sram-dir DIR] [--bank N] [--synthetic] [--only sharc|arm]\n\
  [--engines interp,aot,uop,uop-checked,uop-native] [--tiers plain,predecode,noskip,sb,sb-native]\n\
  [--runs N] [--passes N] [--warmup N] [--budgets 200000,300000,456000] [--tick-insns N] [--phase-scale PCT]\n\
  [--org-image F] [--pno-image F] [--org-msgs F] [--pno-msgs F] [--pno-preset NAME] [--eeprom F]\n\
  [--aot-tag-org T] [--aot-tag-pno T] [--uop-ranges extent|probe] [--load-limit PCT]\n\
  [--load-window-ms N] [--indicative] [--strict] [--json FILE] [--uop-reports FILE]\n\
see docs/research/lle-gates-howto.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Only {
    Both,
    Sharc,
    Arm,
}

#[derive(Debug, Clone)]
pub struct Args {
    /// Directory with the ARM images of the user's own firmware (`target/fw_unpacked` by default, as
    /// `AGENTS.md`; git-ignored, never committed).
    pub fw: PathBuf,
    /// Directory with the SHARC core SRAM images (see [`Args::org_candidates`]).
    pub sram_dir: Option<PathBuf>,
    pub bank: u32,
    /// Measure the synthetic poll core instead of firmware (no files needed).
    pub synthetic: bool,
    pub only: Only,
    pub engines: Vec<String>,
    pub tiers: Vec<String>,
    /// Measured rounds after one discarded warm-up round.
    pub runs: usize,
    pub passes: u32,
    pub warmup: u32,
    /// ARM instruction budgets per 1 ms tick, one group each.
    pub budgets: Vec<u64>,
    pub phase_scale: usize,
    pub org_image: Option<PathBuf>,
    pub pno_image: Option<PathBuf>,
    /// ARM message scripts (`--msg [PASS:]W1=W2` tokens as `lle_sharc_bench` takes them).
    pub org_msgs: Option<PathBuf>,
    pub pno_msgs: Option<PathBuf>,
    /// Preset of PNO Core2: `org`, because it shares the `0x125C88` loader entry (`pno` is PNO core 1).
    pub pno_preset: String,
    pub eeprom: Option<PathBuf>,
    pub aot_tag_org: Option<String>,
    pub aot_tag_pno: Option<String>,
    pub ranges: String,
    pub load_limit: f64,
    pub load_window_ms: u64,
    /// Print timings even when the host load invalidates them, marked as indicative.
    pub indicative: bool,
    /// Exit non-zero unless every gate PASSes (indicative and n/a count as not passing).
    pub strict: bool,
    pub json: Option<PathBuf>,
    pub uop_reports: Option<PathBuf>,
}

/// ASSUMED: seven measured rounds, as the A/B protocol of `arm_sb_ab.rs` (one more is discarded).
pub const RUNS_DEFAULT: usize = 7;
/// ASSUMED: 300 measured passes and 16 warm-up passes per run, as `lle_sharc_bench`.
pub const PASSES_DEFAULT: u32 = 300;
pub const WARMUP_DEFAULT: u32 = 16;
/// ASSUMED: the budgets the design asks for ("tier 2 is marginal at 200k and fails at 300k and
/// 456k", `arm0-jit-design.md` G3), instructions per 1 ms tick; 200,000 is `arm-lle-bench`'s
/// `TICK_DEFAULT`, itself ASSUMED (`tools/arm_steady.py`), what would confirm it: a firmware delay
/// loop of known wall-clock duration.
pub const BUDGETS_DEFAULT: [u64; 3] = [200_000, 300_000, 456_000];

fn list(v: &str) -> Vec<String> {
    v.split(',')
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        fw: PathBuf::from("target/fw_unpacked"),
        sram_dir: None,
        bank: 0,
        synthetic: false,
        only: Only::Both,
        engines: list("interp,aot,uop,uop-checked,uop-native"),
        tiers: list("plain,predecode,noskip,sb,sb-native"),
        runs: RUNS_DEFAULT,
        passes: PASSES_DEFAULT,
        warmup: WARMUP_DEFAULT,
        budgets: BUDGETS_DEFAULT.to_vec(),
        phase_scale: 100,
        org_image: None,
        pno_image: None,
        org_msgs: None,
        pno_msgs: None,
        pno_preset: "org".into(),
        eeprom: None,
        aot_tag_org: None,
        aot_tag_pno: None,
        ranges: "extent".into(),
        load_limit: LOAD_LIMIT_PCT,
        load_window_ms: 250,
        indicative: false,
        strict: false,
        json: None,
        uop_reports: None,
    };
    let mut it = args.into_iter();
    while let Some(k) = it.next() {
        if k == "-h" || k == "--help" {
            return Err(USAGE.into());
        }
        let flag = match k.as_str() {
            "--synthetic" => Some(&mut a.synthetic),
            "--indicative" => Some(&mut a.indicative),
            "--strict" => Some(&mut a.strict),
            _ => None,
        };
        if let Some(f) = flag {
            *f = true;
            continue;
        }
        let v = it.next().ok_or(format!("{k} needs a value\n{USAGE}"))?;
        let num = |what: &str| v.parse::<u64>().map_err(|e| format!("{what}: {e}"));
        match k.as_str() {
            "--fw" => a.fw = v.into(),
            "--bank" => a.bank = num("--bank")? as u32,
            "--only" => {
                a.only = match v.as_str() {
                    "sharc" => Only::Sharc,
                    "arm" => Only::Arm,
                    _ => return Err(format!("--only {v:?}: want sharc or arm")),
                }
            }
            "--engines" => a.engines = list(&v),
            "--tiers" => a.tiers = list(&v),
            "--runs" => a.runs = num("--runs")? as usize,
            "--passes" => a.passes = num("--passes")? as u32,
            "--warmup" => a.warmup = num("--warmup")? as u32,
            "--tick-insns" => a.budgets = vec![num("--tick-insns")?],
            "--budgets" => {
                a.budgets = list(&v)
                    .iter()
                    .map(|b| b.parse().map_err(|e| format!("--budgets {b:?}: {e}")))
                    .collect::<Result<_, _>>()?
            }
            "--sram-dir" => a.sram_dir = Some(v.into()),
            "--org-msgs" => a.org_msgs = Some(v.into()),
            "--pno-msgs" => a.pno_msgs = Some(v.into()),
            "--pno-preset" => a.pno_preset = v,
            "--phase-scale" => a.phase_scale = num("--phase-scale")? as usize,
            "--org-image" => a.org_image = Some(v.into()),
            "--pno-image" => a.pno_image = Some(v.into()),
            "--eeprom" => a.eeprom = Some(v.into()),
            "--aot-tag-org" => a.aot_tag_org = Some(v),
            "--aot-tag-pno" => a.aot_tag_pno = Some(v),
            "--uop-ranges" => a.ranges = v,
            "--load-limit" => a.load_limit = v.parse().map_err(|e| format!("--load-limit: {e}"))?,
            "--load-window-ms" => a.load_window_ms = num("--load-window-ms")?,
            "--json" => a.json = Some(v.into()),
            "--uop-reports" => a.uop_reports = Some(v.into()),
            _ => return Err(format!("unknown option {k}\n{USAGE}")),
        }
    }
    if a.runs == 0
        || a.passes == 0
        || a.phase_scale == 0
        || a.budgets.is_empty()
        || a.budgets.contains(&0)
    {
        return Err("--runs, --passes, --phase-scale and --budgets must be positive".into());
    }
    if nord_sharc::runner::live_presets::preset_named(&a.pno_preset).is_none() {
        return Err(format!("--pno-preset {:?}: unknown preset", a.pno_preset));
    }
    for e in &a.engines {
        if crate::sharc::ENGINES.iter().all(|x| x.name != e) {
            return Err(format!("--engines {e:?}: unknown engine"));
        }
    }
    for t in &a.tiers {
        if crate::arm::TIERS.iter().all(|x| x.0 != t) {
            return Err(format!("--tiers {t:?}: unknown tier"));
        }
    }
    Ok(a)
}

impl Args {
    /// Where a core image is looked for, in order: the explicit option, then `--sram-dir`, then the
    /// two layouts the repository's docs use (`target/sram/{ORG,PNO}/`, and
    /// `target/fw168/sram66/{2_ORG,1_PNO}/`).
    fn candidates(&self, explicit: &Option<PathBuf>, names: [&str; 2]) -> Vec<PathBuf> {
        if let Some(p) = explicit {
            return vec![p.clone()];
        }
        let dirs: Vec<PathBuf> = self
            .sram_dir
            .iter()
            .cloned()
            .chain(["target/sram", "target/fw168/sram66"].map(PathBuf::from))
            .collect();
        dirs.iter()
            .flat_map(|d| names.iter().map(move |n| d.join(n).join("core2_sram.bin")))
            .collect()
    }

    pub fn org_candidates(&self) -> Vec<PathBuf> {
        self.candidates(&self.org_image, ["ORG", "2_ORG"])
    }

    pub fn pno_candidates(&self) -> Vec<PathBuf> {
        self.candidates(&self.pno_image, ["PNO", "1_PNO"])
    }

    /// `(code, sram, eeprom)` of the ARM0 image of the chosen bank.
    pub fn arm_paths(&self) -> [PathBuf; 3] {
        [
            self.fw.join(format!("bank{}_CODE.bin", self.bank)),
            self.fw.join(format!("bank{}_SRAM.bin", self.bank)),
            self.eeprom
                .clone()
                .unwrap_or_else(|| self.fw.join("eeprom_image_256k.bin")),
        ]
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn defaults_follow_the_repository_layout_and_the_design_budgets() {
        let a = parse_args(args(&[])).unwrap();
        assert_eq!(
            (a.runs, a.passes, a.warmup, a.load_limit),
            (7, 300, 16, 10.0)
        );
        assert_eq!(a.budgets, [200_000, 300_000, 456_000]);
        assert_eq!(
            a.pno_preset, "org",
            "PNO Core2 shares the 0x125C88 loader entry"
        );
        assert_eq!(a.fw, PathBuf::from("target/fw_unpacked"));
        let [code, sram, ee] = a.arm_paths();
        assert!(code.ends_with("bank0_CODE.bin") && sram.ends_with("bank0_SRAM.bin"));
        assert!(ee.ends_with("eeprom_image_256k.bin"));
        let org = a.org_candidates();
        assert!(org.contains(&PathBuf::from("target/sram/ORG/core2_sram.bin")));
        assert!(org.contains(&PathBuf::from("target/fw168/sram66/2_ORG/core2_sram.bin")));
        assert!(a
            .pno_candidates()
            .contains(&PathBuf::from("target/fw168/sram66/1_PNO/core2_sram.bin")));
        assert_eq!((a.engines.len(), a.tiers.len()), (5, 5));
    }

    #[test]
    fn options_override_the_layout() {
        let a = parse_args(args(&[
            "--fw",
            "/x",
            "--bank",
            "1",
            "--org-image",
            "o.bin",
            "--synthetic",
            "--only",
            "sharc",
            "--engines",
            "uop,interp",
            "--runs",
            "3",
            "--indicative",
            "--strict",
            "--load-limit",
            "5",
            "--budgets",
            "1000,2000",
            "--org-msgs",
            "m.txt",
            "--sram-dir",
            "/s",
            "--pno-preset",
            "pno",
        ]))
        .unwrap();
        assert_eq!(a.org_candidates(), vec![PathBuf::from("o.bin")]);
        assert_eq!(
            a.pno_candidates()[0],
            PathBuf::from("/s/PNO/core2_sram.bin"),
            "--sram-dir comes first"
        );
        assert!(a.arm_paths()[0].ends_with("bank1_CODE.bin"));
        assert!(a.synthetic && a.indicative && a.strict && a.only == Only::Sharc);
        assert_eq!(
            (a.runs, a.load_limit, a.budgets.clone()),
            (3, 5.0, vec![1000, 2000])
        );
        assert_eq!(a.org_msgs, Some(PathBuf::from("m.txt")));
        assert_eq!(
            (a.engines.clone(), a.pno_preset.as_str()),
            (vec!["uop".to_string(), "interp".to_string()], "pno")
        );
        assert_eq!(
            parse_args(args(&["--tick-insns", "300000"]))
                .unwrap()
                .budgets,
            [300_000]
        );
    }

    #[test]
    fn bad_command_lines_are_rejected_with_a_reason() {
        for bad in [
            &["--bogus", "1"][..],
            &["--runs", "0"],
            &["--runs"],
            &["--engines", "turbo"],
            &["--tiers", "t9"],
            &["--only", "both"],
            &["--passes", "x"],
            &["--budgets", "0"],
            &["--budgets", "1,x"],
            &["--pno-preset", "nope"],
        ] {
            assert!(parse_args(args(bad)).is_err(), "{bad:?}");
        }
        assert!(parse_args(args(&["--help"]))
            .unwrap_err()
            .starts_with("usage"));
    }
}
