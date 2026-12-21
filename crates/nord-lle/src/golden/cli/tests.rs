use super::*;

fn go(args: &[&str]) -> (Result<bool, String>, String) {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut out = String::new();
    (run(&a, &mut out), out)
}

fn tmp(name: &str) -> String {
    std::env::temp_dir()
        .join(format!("nord_lle_cli_{}_{name}", std::process::id()))
        .display()
        .to_string()
}

#[test]
fn a_sharc_tier_runs_against_the_interpreters_pins() {
    let pins = tmp("tier_pins.txt");
    let base = [
        "--synthetic",
        "--pins",
        &pins,
        "--scenario",
        "pno-key",
        "--ticks",
        "120",
    ];
    let with = |m: &[&'static str]| [&base[..], m].concat();
    let (r, out) = go(&with(&["--write"]));
    assert_eq!(r, Ok(true), "{out}");
    for tier in ["uop", "uop-checked"] {
        let (r, out) = go(&with(&["--check", "--sharc-tier", tier]));
        assert_eq!(r, Ok(true), "{tier}: {out}");
        assert!(out.contains("matches the pin"), "{tier}: {out}");
    }
    let (r, _) = go(&with(&["--check", "--sharc-tier", "bogus"]));
    assert!(r.unwrap_err().contains("unknown SHARC tier"));
    let _ = std::fs::remove_file(&pins);
}

#[test]
fn write_then_check_then_a_changed_run_length_has_no_pin() {
    let pins = tmp("pins.txt");
    let base = [
        "--synthetic",
        "--pins",
        &pins,
        "--scenario",
        "pno-key",
        "--ticks",
        "120",
    ];
    let with = |m: &'static str| [&base[..], &[m]].concat();
    let (r, out) = go(&with("--check"));
    assert_eq!(r, Ok(false), "{out}");
    assert!(out.contains("no pin"), "{out}");
    let (r, out) = go(&with("--write"));
    assert_eq!(r, Ok(true), "{out}");
    assert!(
        out.contains("driven"),
        "the key drives the synthetic chips: {out}"
    );
    let (r, out) = go(&with("--check"));
    assert_eq!(r, Ok(true), "{out}");
    assert!(out.contains("matches the pin"));
    let (r, out) = go(&[
        "--synthetic",
        "--pins",
        &pins,
        "--scenario",
        "pno-key",
        "--ticks",
        "121",
    ]);
    assert_eq!(r, Ok(false), "{out}");
    // a pin that differs is reported, not accepted
    let text = std::fs::read_to_string(&pins)
        .unwrap()
        .replacen("frames=", "frames=9", 1);
    std::fs::write(&pins, text).unwrap();
    let (r, out) = go(&with("--check"));
    let _ = std::fs::remove_file(&pins);
    assert_eq!(r, Ok(false), "{out}");
    assert!(out.contains("MISMATCH"), "{out}");
}

#[test]
fn wav_writes_the_host_buffer_as_float_stereo() {
    let dir = std::env::temp_dir().join(format!("nord_lle_wav_{}", std::process::id()));
    let pins = tmp("wavpins.txt");
    let d = dir.display().to_string();
    let (r, out) = go(&[
        "--synthetic",
        "--pins",
        &pins,
        "--scenario",
        "pno-key",
        "--ticks",
        "120",
        "--write",
        "--wav",
        &d,
    ]);
    let _ = std::fs::remove_file(&pins);
    assert_eq!(r, Ok(true), "{out}");
    assert!(out.contains("host wav:"), "{out}");
    let b = std::fs::read(dir.join("pno-key_120.wav")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(&b[..4], b"RIFF");
    assert_eq!(u16::from_le_bytes([b[20], b[21]]), 3, "float format");
    assert_eq!(u16::from_le_bytes([b[22], b[23]]), 2, "stereo");
    assert_eq!(
        u32::from_le_bytes([b[24], b[25], b[26], b[27]]),
        super::super::wav::WAV_RATE
    );
    assert!(b.len() > 44, "frames were written");
}

#[test]
fn synthetic_write_refuses_the_default_pin_file_and_leaves_it_alone() {
    let default = default_path();
    let before = std::fs::read(&default).ok();
    for args in [
        &["--synthetic", "--write"][..],
        &[
            "--synthetic",
            "--write",
            "--pins",
            default.to_str().unwrap(),
        ],
    ] {
        let (r, out) = go(args);
        let err = r.unwrap_err();
        assert!(err.contains("needs --pins FILE other than"), "{err}");
        assert!(out.is_empty(), "nothing ran: {out}");
    }
    assert_eq!(
        std::fs::read(&default).ok(),
        before,
        "the real pins are untouched"
    );
    // an explicit other file is fine
    let other = tmp("other_pins.txt");
    let args = ["--synthetic", "--write", "--pins", &other];
    let (r, _) = go(&[&args[..], &["--scenario", "idle", "--ticks", "30"]].concat());
    let _ = std::fs::remove_file(&other);
    assert_eq!(r, Ok(true));
}

#[test]
fn every_chip_gets_a_message_count_line_after_its_digest() {
    let (r, out) = go(&[
        "--synthetic",
        "--scenario",
        "sy-key",
        "--ticks",
        "60",
        "--pins",
        &tmp("none2.txt"),
    ]);
    assert_eq!(r, Ok(false), "no pin, so the run is not ok: {out}");
    let line = out
        .lines()
        .find(|l| l.contains(" posts="))
        .unwrap_or_else(|| panic!("{out}"));
    assert!(line.starts_with("sy-key@60 "), "{line}");
    assert!(
        line.contains("after-pass-2=") && line.contains("last-pass="),
        "{line}"
    );
}

#[test]
fn the_matrix_runs_every_runnable_scenario_and_lists_the_pending_ones() {
    let (r, out) = go(&[
        "--synthetic",
        "--matrix",
        "--ticks",
        "100",
        "--threads",
        "3",
        "--pins",
        &tmp("none.txt"),
    ]);
    assert_eq!(r, Ok(true), "{out}");
    for want in [
        "idle @ 100",
        "pno-key @ 100",
        "org-key @ 100",
        "fx-chain @ 100",
        "sy-key @ 100",
        "smp-key @ 100",
        "replay bus=threaded threads=3",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
    assert!(
        !out.contains("PENDING"),
        "every scenario runs now
{out}"
    );
}

#[test]
fn sustain_is_an_opt_in_flag_that_reaches_the_event_script() {
    let to = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(!parse(&to(&["--synthetic", "--matrix"])).unwrap().sustain);
    let a = parse(&to(&["--synthetic", "--matrix", "--sustain"])).unwrap();
    assert!(a.sustain);
    // the matrix (no pins) runs the pedal script through every replay row
    let (r, out) = go(&[
        "--synthetic",
        "--matrix",
        "--sustain",
        "--scenario",
        "pno-key",
        "--ticks",
        "100",
        "--threads",
        "2",
    ]);
    assert_eq!(r, Ok(true), "{out}");
}

#[test]
fn a_pending_scenario_is_listed_and_not_run() {
    let mut s = *find("idle").unwrap();
    let mut out = String::new();
    assert!(!announce_pending(&s, &mut out) && out.is_empty());
    s.pending = Some("waits for X");
    assert!(announce_pending(&s, &mut out));
    assert_eq!(
        out,
        "idle: PENDING, not run (waits for X)
"
    );
}

#[test]
fn usage_errors_are_errors() {
    for bad in [
        &["--bogus"][..],
        &["--synthetic", "--ticks", "0"],
        &["--synthetic", "--scenario", "nope"],
        &["--synthetic", "--ticks"],
        &["--synthetic", "--threads", "x"],
        &["--synthetic", "--write"],
        &["--synthetic", "--check"],
        &["--synthetic", "--velocity", "0"],
        &["--synthetic", "--velocity", "128"],
        &["--synthetic", "--velocity", "x"],
    ] {
        assert!(go(bad).0.is_err(), "{bad:?}");
    }
    let parsed = parse(&[
        "--synthetic".into(),
        "--matrix".into(),
        "--velocity".into(),
        "64".into(),
    ])
    .unwrap();
    assert_eq!(parsed.velocity, Some(64));
    if std::env::var_os("NS4_LLE_DIR").is_none() {
        assert!(go(&[]).0.unwrap_err().starts_with("usage"));
    }
    assert!(go(&["--dir", "/definitely/not/here", "--ticks", "5"])
        .0
        .is_err());
}

#[test]
fn non_default_velocity_uses_a_distinct_pin_key_and_does_not_overwrite_default() {
    let pins = tmp("vel_pins.txt");
    let (r, out) = go(&[
        "--synthetic",
        "--pins",
        &pins,
        "--scenario",
        "smp-key",
        "--ticks",
        "60",
        "--write",
    ]);
    assert_eq!(r, Ok(true), "{out}");
    let (r, out) = go(&[
        "--synthetic",
        "--pins",
        &pins,
        "--scenario",
        "smp-key",
        "--ticks",
        "60",
        "--velocity",
        "32",
        "--write",
    ]);
    assert_eq!(r, Ok(true), "{out}");
    let saved = std::fs::read_to_string(&pins).unwrap();
    let _ = std::fs::remove_file(&pins);
    assert!(saved.contains("smp-key@60 "), "{saved}");
    assert!(saved.contains("smp-key@60:v32 "), "{saved}");
}

#[test]
fn write_is_refused_while_a_key_script_is_set_and_check_is_not() {
    let pins = tmp("keys_pins.txt");
    let a = |m: &str| -> Vec<String> {
        [
            "--synthetic",
            "--pins",
            &pins,
            "--scenario",
            "pno-key",
            "--ticks",
            "120",
            m,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    };
    let mut out = String::new();
    let err = run_with(&a("--write"), &mut out, true).unwrap_err();
    assert!(err.contains("NS4_LLE_KEYS"), "{err}");
    assert!(
        out.is_empty() && !std::path::Path::new(&pins).exists(),
        "nothing ran"
    );
    // unset: the same command writes; set: --check still runs (it prints the digests)
    assert_eq!(run_with(&a("--write"), &mut out, false), Ok(true), "{out}");
    let mut out2 = String::new();
    assert!(run_with(&a("--check"), &mut out2, true).is_ok(), "{out2}");
    let _ = std::fs::remove_file(&pins);
}
