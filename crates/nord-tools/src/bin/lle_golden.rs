//! `lle_golden`: golden render digests of the LLE engine, and the tier and bus equivalence matrix.
//!
//! ```text
//! cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --write     # pin
//! cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --check     # compare
//! cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --matrix    # tiers, buses
//! cargo run -p nord-tools --bin lle_golden -- --synthetic --matrix                     # no firmware
//! ```
//! All logic lives in `nord_lle::golden::cli` (tested there); see its docs for the flags and
//! `docs/research/golden-audio.md` for when a pin may be regenerated.

/// Exit status of a run: 0 all good, 1 a check failed, 2 usage or a fault.
fn status(res: &Result<bool, String>) -> i32 {
    match res {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(_) => 2,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = String::new();
    let res = nord_lle::golden::cli::run(&args, &mut out);
    print!("{out}");
    if let Err(e) = &res {
        eprintln!("lle_golden: {e}");
    }
    std::process::exit(status(&res));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_status_separates_a_failed_check_from_a_bad_command_line() {
        assert_eq!(status(&Ok(true)), 0);
        assert_eq!(status(&Ok(false)), 1);
        assert_eq!(status(&Err("usage".into())), 2);
    }

    #[test]
    fn the_synthetic_matrix_passes_through_the_library_entry_point() {
        let args: Vec<String> = [
            "--synthetic",
            "--matrix",
            "--scenario",
            "idle",
            "--ticks",
            "40",
        ]
        .map(String::from)
        .into();
        let mut out = String::new();
        assert_eq!(
            nord_lle::golden::cli::run(&args, &mut out),
            Ok(true),
            "{out}"
        );
    }
}
