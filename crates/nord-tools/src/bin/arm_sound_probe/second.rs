//! `--second-npno` of `arm_sound_probe`: after the first bind, serves and selects a second entry
//! with the select method's third argument (OQ50, `docs/research/a52-library-bind.md` s5).
//!
//! The third argument is passed to the binder as the firmware method takes it; whether it is a
//! layer number is unresolved (ASSUMED not, from one run in which `[core+8]` stayed 0).

use nord_lle::arm::Arm0;
use nord_lle::sound_bind::bind_library_with_arg;
use std::path::PathBuf;

/// `(file, entry, select argument)` from `--second-npno F [--second-entry N] [--second-select-arg N]`
/// (defaults: entry 2, argument 1).
pub fn parse(args: &[String]) -> Result<Option<(PathBuf, u32, u32)>, String> {
    let arg = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let Some(p) = arg("--second-npno") else {
        return Ok(None);
    };
    let num = |k: &str, d: u32| -> Result<u32, String> {
        arg(k).map_or(Ok(d), |v| v.parse().map_err(|e| format!("{k}: {e}")))
    };
    Ok(Some((
        PathBuf::from(p),
        num("--second-entry", 2)?,
        num("--second-select-arg", 1)?,
    )))
}

/// Binds the second entry on `arm` and returns the report line.
pub fn bind(arm: &mut Arm0, path: &PathBuf, entry: u32, select_arg: u32) -> Result<String, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let r = bind_library_with_arg(&mut arm.machine, &raw, entry, 0, select_arg)?;
    Ok(format!(
        "second select entry {entry}, arg {select_arg}: {r:x?}; [core+4] {:#010x}, [core+8] {:#010x}",
        arm.machine.read32(r.core + 4),
        arm.machine.read32(r.core + 8)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn absent_flag_means_no_second_bind() {
        assert_eq!(parse(&s(&["--dir", "x"])), Ok(None));
    }

    #[test]
    fn defaults_are_entry_two_and_select_argument_one() {
        assert_eq!(
            parse(&s(&["--second-npno", "b.npno"])),
            Ok(Some((PathBuf::from("b.npno"), 2, 1)))
        );
    }

    #[test]
    fn explicit_entry_and_argument_are_parsed_and_bad_numbers_name_the_flag() {
        let a = s(&[
            "--second-npno",
            "b",
            "--second-entry",
            "3",
            "--second-select-arg",
            "0",
        ]);
        assert_eq!(parse(&a), Ok(Some((PathBuf::from("b"), 3, 0))));
        let bad = s(&["--second-npno", "b", "--second-entry", "x"]);
        assert!(parse(&bad).unwrap_err().contains("--second-entry"));
    }

    #[test]
    fn bind_reports_the_select_argument_stored_at_core_plus_eight() {
        let dir = std::env::temp_dir().join(format!("probe_second_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("b.npno");
        let mut raw = vec![0u8; 0x60];
        raw[0x2C..0x30].copy_from_slice(b"CNSP");
        std::fs::write(&f, &raw).unwrap();
        let mut arm = Arm0::from_booted(nord_lle::sound_bind::synthetic_machine(), 0);
        let line = bind(&mut arm, &f, 5, 1).unwrap();
        assert!(
            line.contains("[core+4] 0x00000005, [core+8] 0x00000001"),
            "{line}"
        );
        assert!(bind(&mut arm, &dir.join("missing.npno"), 5, 1).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
