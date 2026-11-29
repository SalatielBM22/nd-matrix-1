//! Tests of `lle_engine_run`: arguments, replay files, the report lines and the DSP-only run.
use super::*;
use nord_core::lle_io::LleEvent;
use nord_lle::keybed::InputMode;
use nord_lle::tick_budget::TickBudget;

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn arguments_and_events_parse() {
    let a = parse(&v(&[
        "--dir",
        "d",
        "--ticks",
        "5",
        "--runs",
        "3",
        "--note-on",
        "10:60:100",
        "--note-off",
        "4:60",
        "--no-arm",
    ]))
    .unwrap();
    assert_eq!((a.ticks, a.runs, a.no_arm), (5, 3, true));
    assert_eq!(a.events[0].0, 4, "events are sorted by tick");
    assert!(matches!(
        a.events[1].1,
        LleEvent::NoteOn {
            note: 60,
            velocity: 100,
            ..
        }
    ));
    for bad in [
        &["--ticks", "5"][..],
        &["--dir", "d", "--runs", "0"],
        &["--dir", "d", "--bogus"],
        &["--dir", "d", "--note-on", "1:2"],
        &["--dir", "d", "--note-on", "1:300:1"],
        &["--dir"],
    ] {
        assert!(parse(&v(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn a_directory_with_no_images_runs_dsp_only_and_reports_everything_missing() {
    let dir = std::env::temp_dir().join(format!("lle_engine_run_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let d = dir.to_string_lossy().into_owned();
    let e = run(&v(&["--dir", &d])).unwrap_err();
    assert!(e.contains("ARM images missing"), "{e}");
    let t = run(&v(&[
        "--dir", &d, "--no-arm", "--ticks", "10", "--runs", "2",
    ]))
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(t.contains("determinism over 2 runs: IDENTICAL"), "{t}");
    assert!(t.contains("missing"), "{t}");
    assert!(run(&v(&["--dir", "/no/such/dir"])).is_err());
}

#[test]
fn input_mode_defaults_to_the_old_path_and_rejects_unknown_values() {
    assert_eq!(
        parse(&v(&["--dir", "d"])).unwrap().input,
        InputMode::Instant
    );
    let a = parse(&v(&["--dir", "d", "--input-mode", "paced"])).unwrap();
    assert_eq!(a.input, InputMode::Paced);
    assert!(parse(&v(&["--dir", "d", "--input-mode", "fast"])).is_err());
    assert!(parse(&v(&["--dir", "d", "--input-mode"])).is_err());
}

#[test]
fn the_tick_budget_and_delivery_flags_parse_and_default_off() {
    let d = parse(&v(&["--dir", "d"])).unwrap();
    assert_eq!((d.budget, d.delivery), (None, false));
    for (arg, want) in [
        ("hardware", TickBudget::Hardware),
        ("legacy", TickBudget::Legacy),
        ("12500", TickBudget::Insns(12_500)),
    ] {
        let a = parse(&v(&["--dir", "d", "--tick-budget", arg, "--delivery"])).unwrap();
        assert_eq!((a.budget, a.delivery), (Some(want), true));
    }
    for bad in ["0", "fast", ""] {
        assert!(parse(&v(&["--dir", "d", "--tick-budget", bad])).is_err());
    }
    assert!(parse(&v(&["--dir", "d", "--tick-budget"])).is_err());
}
