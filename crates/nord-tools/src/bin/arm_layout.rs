//! `arm-layout`: show or generate the ARM0 firmware layout of a `bank0_CODE.bin`.
//!
//! ```text
//! arm-layout show <bank0_CODE.bin>...           discovered addresses, source, check against the table
//! arm-layout anchors <ref.bin> [<other.bin>...] anchor table (crates/nord-arm/src/machine/layout/anchors.txt)
//! ```
//!
//! `anchors` needs every image to be one of the reference tables of `layout/known.rs` (it takes
//! the expected addresses from there); the first image is the reference, the others must give the
//! same windows. Derived values only: no firmware word is printed.

use std::process::ExitCode;

use nord_arm::machine::layout::{fnv1a64, generate, Anchors, Image, Layout, FIELD_NAMES};

const USAGE: &str = "usage: arm-layout show <bank0_CODE.bin>...\n       arm-layout anchors <reference.bin> [<other.bin>...]";

/// The reference table of the image `code`, or why there is none.
fn known(code: &[u8], path: &str) -> Result<Layout, String> {
    let h = fnv1a64(code);
    Layout::by_hash(h).ok_or_else(|| format!("{path}: fnv1a64 {h:016x} is in no reference table"))
}

/// Text of `show` for one image.
fn show(code: &[u8], path: &str) -> String {
    let mut s = format!(
        "{path}: {} bytes, fnv1a64 {:016x}\n",
        code.len(),
        fnv1a64(code)
    );
    match Layout::resolve(code) {
        Err(e) => s.push_str(&format!("  not resolved: {e}\n")),
        Ok(r) => {
            let table = Layout::by_hash(r.layout.image_hash);
            s.push_str(&format!(
                "  source {:?}, reference table {}\n",
                r.source,
                table.map_or("none (new image)".into(), |t| format!(
                    "v1.{}",
                    t.version % 100
                ))
            ));
            for n in FIELD_NAMES {
                let v = r.layout.get(n).unwrap_or(0);
                let tag = match table.and_then(|t| t.get(n)) {
                    Some(t) if t == v => " (= table)",
                    Some(_) => " (DIFFERS from table)",
                    None => "",
                };
                s.push_str(&format!("  {n:<20} {v:#010x}{tag}\n"));
            }
        }
    }
    s
}

/// The anchor table text for `images` (`(path, bytes)`, reference first).
fn anchors(images: &[(String, Vec<u8>)]) -> Result<String, String> {
    let mut built = Vec::new();
    for (path, code) in images {
        built.push((Image::new(code), known(code, path)?));
    }
    let (first, rest) = built.split_first().ok_or("no image given")?;
    let others: Vec<(&Image, &Layout)> = rest.iter().map(|(i, l)| (i, l)).collect();
    let table: Anchors = generate((&first.0, &first.1), &others)?;
    let list: Vec<String> = built
        .iter()
        .map(|(_, l)| format!("v1.{}", l.version % 100))
        .collect();
    Ok(format!(
        "# Anchors of the ARM0 harness addresses (`arm-layout anchors`; images {}).\n\
         # code NAME LEN HASH: masked window starting at the address. cell NAME LEN HASH: window\n\
         # starting at `ldr rX,[pc,#imm]` whose literal is the cell. Hashes only, no firmware words.\n{}",
        list.join(" "),
        table.render()
    ))
}

fn run(args: &[String]) -> Result<String, String> {
    let read = |p: &String| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
    match args.first().map(String::as_str) {
        Some("show") if args.len() > 1 => {
            let mut out = String::new();
            for p in &args[1..] {
                out.push_str(&show(&read(p)?, p));
            }
            Ok(out)
        }
        Some("anchors") if args.len() > 1 => {
            let images: Vec<(String, Vec<u8>)> = args[1..]
                .iter()
                .map(|p| Ok((p.clone(), read(p)?)))
                .collect::<Result<_, String>>()?;
            anchors(&images)
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(s) => {
            print!("{s}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_prints_the_usage_without_arguments() {
        assert!(run(&[]).unwrap_err().contains("usage: arm-layout"));
        assert!(run(&["show".into()]).is_err());
        assert!(run(&["frobnicate".into(), "x".into()]).is_err());
    }

    #[test]
    fn an_unreadable_file_names_the_path() {
        let e = run(&["show".into(), "/no/such/bank0_CODE.bin".into()]).unwrap_err();
        assert!(e.contains("/no/such/bank0_CODE.bin"), "{e}");
    }

    #[test]
    fn show_reports_an_image_that_is_no_os_without_failing() {
        let s = show(&[0u8; 64], "stub.bin");
        assert!(
            s.contains("stub.bin: 64 bytes") && s.contains("not resolved"),
            "{s}"
        );
    }

    #[test]
    fn anchors_refuse_an_image_that_is_in_no_table() {
        let e = anchors(&[("x.bin".into(), vec![0u8; 64])]).unwrap_err();
        assert!(
            e.contains("x.bin") && e.contains("no reference table"),
            "{e}"
        );
        assert!(anchors(&[]).is_err());
    }
}
