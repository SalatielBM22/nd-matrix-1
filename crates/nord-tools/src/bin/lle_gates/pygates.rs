//! The structural gates (G2 counts, K3 model) are evaluated by `tools/uop_gates.py`, which this tool
//! feeds with `--uop-reports`; running it from here prints its verdict next to the timing gates
//! without copying its thresholds into Rust, and its exit status is kept (0 pass, 1 a gate failed,
//! 2 unreadable input).
//!
//! The interpreter is chosen by running `--version`, not by whether the program starts: on Windows
//! `python3.exe` is normally the Microsoft Store stub, which starts and exits with 9009.

use std::path::Path;
use std::process::Command;

/// An interpreter and the arguments that precede the script.
pub type Candidate<'a> = (&'a str, &'a [&'a str]);

/// What the script printed and how it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyRun {
    pub text: String,
    /// The exit status of the script; `None` when it could not be run at all.
    pub status: Option<i32>,
}

impl PyRun {
    fn not_run(why: String) -> Self {
        PyRun {
            text: format!("not run: {why}"),
            status: None,
        }
    }
}

fn works((prog, pre): Candidate) -> bool {
    Command::new(prog)
        .args(pre)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Runs `script report` with the first working candidate.
pub fn run_with(candidates: &[Candidate], script: &Path, report: &Path) -> PyRun {
    if !script.is_file() {
        return PyRun::not_run(format!(
            "{} not found (run from the repository root)",
            script.display()
        ));
    }
    let Some((prog, pre)) = candidates.iter().copied().find(|c| works(*c)) else {
        let tried: Vec<&str> = candidates.iter().map(|c| c.0).collect();
        return PyRun::not_run(format!(
            "no working Python interpreter (tried {})",
            tried.join(", ")
        ));
    };
    match Command::new(prog)
        .args(pre)
        .arg(script)
        .arg(report)
        .output()
    {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            text += &String::from_utf8_lossy(&o.stderr);
            PyRun {
                text: text.trim_end().to_string(),
                // a signal exit has no code: count it as an unreadable run
                status: Some(o.status.code().unwrap_or(2)),
            }
        }
        Err(e) => PyRun::not_run(format!("{prog}: {e}")),
    }
}

/// [`run_with`] with the interpreters the repository uses, in the order they are tried.
pub fn uop_gates(report: &Path) -> PyRun {
    run_with(
        &[
            ("python", &[]),
            ("python3", &[]),
            ("uv", &["run", "python"]),
        ],
        Path::new("tools/uop_gates.py"),
        report,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(name: &str, body: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("pygates_{name}_{}.py", std::process::id()));
        std::fs::write(&p, body).unwrap();
        p
    }

    fn python() -> Option<Candidate<'static>> {
        [("python", &[][..]), ("python3", &[][..])]
            .into_iter()
            .find(|c| works(*c))
    }

    #[test]
    fn a_missing_script_or_interpreter_is_said_and_has_no_status() {
        let none = run_with(
            &[("python3", &[])],
            Path::new("/nonexistent/uop_gates.py"),
            Path::new("r.json"),
        );
        assert!(
            none.text.contains("not found") && none.status.is_none(),
            "{none:?}"
        );
        let s = script("none", "print('ok')");
        let no_py = run_with(
            &[("definitely-not-a-python-xyz", &[])],
            &s,
            Path::new("r.json"),
        );
        let _ = std::fs::remove_file(&s);
        assert!(no_py.text.contains("no working Python interpreter") && no_py.status.is_none());
    }

    #[test]
    fn an_interpreter_that_starts_but_fails_its_version_check_is_skipped() {
        // `false` starts and exits 1 whatever it is given, like the Windows Store stub
        let Some(py) = python() else { return };
        let s = script("stub", "print('real')");
        let stub: Candidate = ("false", &[]);
        let out = run_with(&[stub, py], &s, Path::new("r.json"));
        let _ = std::fs::remove_file(&s);
        if Path::new("/bin/false").exists() || Path::new("/usr/bin/false").exists() {
            assert_eq!(
                (out.text.as_str(), out.status),
                ("real", Some(0)),
                "{out:?}"
            );
        }
    }

    #[test]
    fn the_exit_status_of_the_script_is_kept() {
        let Some(py) = python() else { return };
        let s = script(
            "fail",
            "import sys\nprint('FAIL G2', sys.argv[1])\nsys.exit(1)",
        );
        let out = run_with(&[py], &s, Path::new("r.json"));
        let _ = std::fs::remove_file(&s);
        assert_eq!(
            (out.text.as_str(), out.status),
            ("FAIL G2 r.json", Some(1)),
            "{out:?}"
        );
    }
}
