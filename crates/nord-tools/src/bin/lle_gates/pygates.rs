//! The structural gates (G2 counts, K3 model) are evaluated by `tools/uop_gates.py`, which this tool
//! feeds with `--uop-reports`; running it from here prints its verdict next to the timing gates
//! without copying its thresholds into Rust.

use std::path::Path;
use std::process::Command;

/// Runs `script report` with the first interpreter of `programs` that starts; the text is what it
/// printed (stdout then stderr), or why it could not run.
pub fn run_with(programs: &[&str], script: &Path, report: &Path) -> String {
    if !script.is_file() {
        return format!(
            "not run: {} not found (run from the repository root)",
            script.display()
        );
    }
    for prog in programs {
        match Command::new(prog).arg(script).arg(report).output() {
            Ok(o) => {
                let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
                text += &String::from_utf8_lossy(&o.stderr);
                return text.trim_end().to_string();
            }
            Err(_) => continue,
        }
    }
    format!(
        "not run: no Python interpreter found (tried {})",
        programs.join(", ")
    )
}

/// [`run_with`] with the interpreters the repository uses.
pub fn uop_gates(report: &Path) -> String {
    run_with(
        &["python3", "python"],
        Path::new("tools/uop_gates.py"),
        report,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_script_or_interpreter_is_said_and_never_a_verdict() {
        let none = run_with(
            &["python3"],
            Path::new("/nonexistent/uop_gates.py"),
            Path::new("r.json"),
        );
        assert!(
            none.starts_with("not run:") && none.contains("not found"),
            "{none}"
        );
        let script = std::env::temp_dir().join(format!("pygates_{}.py", std::process::id()));
        std::fs::write(&script, "print('ok')").unwrap();
        let no_py = run_with(
            &["definitely-not-a-python-xyz"],
            &script,
            Path::new("r.json"),
        );
        assert!(no_py.contains("no Python interpreter"), "{no_py}");
        let _ = std::fs::remove_file(&script);
    }

    #[test]
    fn the_script_output_is_returned_when_an_interpreter_runs() {
        let script = std::env::temp_dir().join(format!("pygates_ok_{}.py", std::process::id()));
        std::fs::write(&script, "import sys\nprint('verdict: PASS', sys.argv[1])").unwrap();
        let out = run_with(&["python3", "python"], &script, Path::new("r.json"));
        let _ = std::fs::remove_file(&script);
        if !out.starts_with("not run") {
            assert_eq!(out, "verdict: PASS r.json");
        }
    }
}
