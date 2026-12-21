//! `NS4_LLE_KEYS` end to end through `golden::cli::run` on the synthetic world (no firmware).
//!
//! One test in its own process: it sets and unsets the variable in sequence, so nothing else can
//! read it meanwhile. It fails if the key script is not applied in `golden/run.rs` (the checked
//! digest would match the pin) or if `--write` stops refusing a set variable (`golden/cli`).

use nord_lle::golden::cli::run;

fn go(extra: &[&str], pins: &str) -> (Result<bool, String>, String) {
    let mut args: Vec<String> = ["--synthetic", "--scenario", "pno-key", "--ticks", "80"]
        .map(String::from)
        .into();
    args.extend(["--pins", pins].map(String::from));
    args.extend(extra.iter().map(|s| s.to_string()));
    let mut out = String::new();
    let r = run(&args, &mut out);
    (r, out)
}

#[test]
fn a_set_key_script_changes_the_run_and_cannot_be_pinned() {
    let dir = std::env::temp_dir().join(format!("ns4_keys_env_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pins = dir.join("pins.txt");
    let pins = pins.to_str().unwrap();
    std::env::remove_var("NS4_LLE_KEYS");

    // default run: pin it, and the check against the pin passes
    assert_eq!(go(&["--write"], pins).0, Ok(true));
    assert_eq!(
        go(&["--check"], pins).0,
        Ok(true),
        "the default run equals its pin"
    );

    // a key at another velocity and tick must change the digest (the script is applied)
    std::env::set_var("NS4_LLE_KEYS", "60:32:10:50");
    let (r, out) = go(&["--check"], pins);
    assert_eq!(
        r,
        Ok(false),
        "the key script must change the digest:\n{out}"
    );

    // ... and `--write` refuses to pin it
    let (r, _) = go(&["--write"], pins);
    let e = r.expect_err("--write must refuse a set NS4_LLE_KEYS");
    assert!(e.contains("NS4_LLE_KEYS"), "{e}");

    // a bad value is an error, not a silent default
    std::env::set_var("NS4_LLE_KEYS", "60:0:1:2");
    assert!(go(&["--check"], pins).0.is_err());

    // unset again: the pin still matches (the variable left no state behind)
    std::env::remove_var("NS4_LLE_KEYS");
    assert_eq!(go(&["--check"], pins).0, Ok(true));
    let _ = std::fs::remove_dir_all(&dir);
}
