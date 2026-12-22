//! `fx_live_install SLOT TYPE [RATE AMOUNT]`: prints the oracle install of a Mod 1 / Mod 2 port
//! (`nord_core::fx::live_install`) as `pc 0x.. i1 0x..` followed by `0xADDR 0xWORD` lines, the
//! input of `tools/fx_vs_oracle.py`. Words only (derived from the port tables), no firmware data.
//! `fx_live_install eq FRAMES BASS MID TREBLE FREQ` prints the Amp EQ tone stack of 2 or 4 frames
//! per call (knob counts -60..60, `kAmpMidFreq` index 0..127); a trailing `laws` takes the words
//! from the ARM's laws (`firmware_fx.eq_word_laws`).
use nord_core::fx::{live_install, live_install_eq, LiveInstall};

/// The tone stack install of `args = [frames, bass, mid, treble, freq, "laws"?]`.
fn eq_install(args: &[String]) -> Result<LiveInstall, String> {
    let num = |i: usize| -> Result<f32, String> {
        let s = args.get(i).ok_or("eq needs FRAMES BASS MID TREBLE FREQ")?;
        s.parse().map_err(|_| format!("bad number {s:?}"))
    };
    let frames = num(0)? as usize;
    let laws = match args.get(5).map(String::as_str) {
        None => false,
        Some("laws") => true,
        Some(other) => return Err(format!("unknown argument {other:?}")),
    };
    live_install_eq(frames, laws, num(1)?, num(2)?, num(3)?, num(4)?)
        .ok_or_else(|| format!("no tone stack of {frames} frames"))
}

/// Renders the install of `args = [slot, type, rate?, amount?]` or `["eq", ..]` as text.
fn render(args: &[String]) -> Result<String, String> {
    let num = |i: usize, d: u32| -> Result<u32, String> {
        args.get(i).map_or(Ok(d), |s| {
            s.parse().map_err(|_| format!("bad number {s:?}"))
        })
    };
    let li = if args.first().is_some_and(|a| a == "eq") {
        eq_install(&args[1..])?
    } else {
        let (slot, ty) = (num(0, u32::MAX)?, num(1, u32::MAX)?);
        live_install(slot as u8, ty as u8, num(2, 64)?, num(3, 64)?)
            .ok_or_else(|| format!("no port export for slot {slot} type {ty}"))?
    };
    let mut out = format!("pc {:#x} i1 {:#x}\n", li.pc, li.i1);
    for (a, w) in li.words {
        out.push_str(&format!("{a:#x} {w:#010x}\n"));
    }
    Ok(out)
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match render(&args) {
        Ok(s) => {
            print!("{s}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn prints_the_header_and_word_lines() {
        let s = render(&a(&["2", "4", "64", "64"])).unwrap();
        assert!(s.starts_with("pc 0x123798 i1 0xb2040\n"));
        assert!(s.lines().count() > 0x400);
        assert!(s.lines().skip(1).all(|l| l.split(' ').count() == 2));
    }

    #[test]
    fn prints_the_tone_stack_of_both_call_lengths() {
        for (frames, pc) in [("2", "0x124d68"), ("4", "0x124e0b")] {
            let s = render(&a(&["eq", frames, "48", "0", "0", "64"])).unwrap();
            assert!(s.starts_with(&format!("pc {pc} i1 0xb2040\n")), "{s}");
            assert_eq!(s.lines().count(), 33);
        }
        let joint = |extra: &[&str]| {
            render(&a(
                &[&["eq", "2", "0", "-60", "0", "127"][..], extra].concat()
            ))
        };
        assert_ne!(joint(&[]).unwrap(), joint(&["laws"]).unwrap());
        assert!(joint(&["law"]).is_err());
        assert!(render(&a(&["eq", "3", "0", "0", "0", "0"])).is_err());
        assert!(render(&a(&["eq", "2"])).is_err());
    }

    #[test]
    fn rejects_unwired_and_malformed_requests() {
        assert!(render(&a(&["1", "12"])).is_err());
        assert!(render(&a(&["2", "x"])).is_err());
        assert!(render(&[]).is_err());
    }
}
