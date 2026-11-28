//! `arm-tick-census` (audit row A01, bean `ns4-lla1`): what one real 24 kHz ARM tick is, from the
//! firmware itself, and how many guest instructions the firmware executes per tick. Counters only:
//! no clock is read, the output of one image and one argument list is the same on every host.
//!
//! ```text
//! arm-tick-census scan CODE.bin
//!     clock integers (24, 228, 456 MHz ...) and peripheral base literals an image holds
//! arm-tick-census run CODE.bin SRAM.bin [--eeprom blank|formatted|FILE] [--budgets A,B,...] [--scale PCT] [--save-eeprom FILE]
//!     boots the image with a store census of the clock, timer, SPI, UART and I2C windows, then runs
//!     the load / idle / key phases at every budget and prints, per phase, the instructions the
//!     firmware needed per tick, the ticks that used the whole budget and when the DSP messages came
//!       --eeprom   blank = all 0xFF (default); formatted = the image the blank boot leaves behind,
//!                  booted a second time; FILE = a 256 KB image
//!       --budgets  instructions per tick, default 200000,19000,15625,12500,8333
//!       --scale    percent of the phase lengths of arm-lle-bench (default 300)
//!       --save-eeprom  writes the EEPROM image the boot started from (for `arm/eeprom.bin` of
//!                  `lle_engine_run`)
//! ```
//! The firmware is the user's own update, never committed (D20, D128): `bank0_CODE.bin` and
//! `bank0_SRAM.bin` come from `ns4 inspect <container> --unpack DIR`.

use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Machine, Stop};
use nord_core::firmware_setting::fnv1a64;
use nord_tools::arm_bench::RESERVE_PAGES;
use nord_tools::clock_census::{report, scan_report, watch_windows};
use nord_tools::tick_census::{row, run_budget, summarise, timed_digest, HEADER};
use std::fmt::Write as _;

/// ASSUMED: default budgets: the engine's legacy figure, the hardware ceiling (456 MHz at CPI 1)
/// and the ceilings of 375, 300 MHz and of the 1/24 of the legacy "1 ms" tick (`tick_budget.rs`).
const DEFAULT_BUDGETS: [u64; 5] = [200_000, 19_000, 15_625, 12_500, 8_333];
const DEFAULT_SCALE: usize = 300;

#[derive(Debug, PartialEq, Eq)]
enum Eeprom {
    Blank,
    Formatted,
    File(String),
}

#[derive(Debug, PartialEq, Eq)]
enum Cmd {
    Scan(String),
    Run {
        code: String,
        sram: String,
        eeprom: Eeprom,
        budgets: Vec<u64>,
        scale: usize,
        save: Option<String>,
    },
}

fn parse(args: &[String]) -> Result<Cmd, String> {
    const USAGE: &str = "usage: arm-tick-census scan CODE | run CODE SRAM [--eeprom blank|formatted|FILE] [--budgets A,B,..] [--scale PCT]";
    let mut it = args.iter();
    match it.next().map(String::as_str) {
        Some("scan") => match (it.next(), it.next()) {
            (Some(c), None) => Ok(Cmd::Scan(c.clone())),
            _ => Err(USAGE.into()),
        },
        Some("run") => {
            let (code, sram) = match (it.next(), it.next()) {
                (Some(c), Some(s)) => (c.clone(), s.clone()),
                _ => return Err(USAGE.into()),
            };
            let (mut eeprom, mut budgets, mut scale, mut save) =
                (Eeprom::Blank, DEFAULT_BUDGETS.to_vec(), DEFAULT_SCALE, None);
            while let Some(k) = it.next() {
                let v = it.next().ok_or(format!("{k} needs a value"))?;
                match k.as_str() {
                    "--eeprom" => {
                        eeprom = match v.as_str() {
                            "blank" => Eeprom::Blank,
                            "formatted" => Eeprom::Formatted,
                            f => Eeprom::File(f.into()),
                        }
                    }
                    "--budgets" => {
                        budgets = v
                            .split(',')
                            .map(|x| {
                                x.parse::<u64>()
                                    .map_err(|e| format!("--budgets {x:?}: {e}"))
                            })
                            .collect::<Result<_, _>>()?;
                        if budgets.is_empty() || budgets.contains(&0) {
                            return Err("--budgets must be positive".into());
                        }
                    }
                    "--save-eeprom" => save = Some(v.clone()),
                    "--scale" => {
                        scale = v.parse().map_err(|e| format!("--scale: {e}"))?;
                        if scale == 0 {
                            return Err("--scale must be positive".into());
                        }
                    }
                    _ => return Err(format!("unknown argument {k:?}\n{USAGE}")),
                }
            }
            Ok(Cmd::Run {
                code,
                sram,
                eeprom,
                budgets,
                scale,
                save,
            })
        }
        _ => Err(USAGE.into()),
    }
}

/// Boots to the main loop with the store census on; returns the machine, the boot counters and the
/// 256 KB EEPROM image as the boot left it.
fn boot(
    code: &[u8],
    sram: &[u8],
    eeprom: &[u8],
) -> Result<(Machine, IdleStats, u64, Vec<u8>), String> {
    let mut m = Machine::new();
    m.bus.watch_registers(&watch_windows());
    m.prepare_system(code, sram)
        .map_err(|s| format!("init array stopped: {s:?}"))?;
    m.bus.i2c.as_mut().ok_or("no I2C bus")?.load_image(eeprom);
    let mut idle = IdleStats::default();
    let (n, _, stop) = m.boot_system(1_500_000_000, &mut idle);
    if stop != Stop::StopPc {
        return Err(format!("boot stopped with {stop:?} after {n} instructions"));
    }
    m.install_dsp_ports();
    m.install_dsp_return();
    m.enable_real_timer();
    m.bus.mem.reserve_pages(RESERVE_PAGES);
    let image = m
        .bus
        .i2c
        .as_ref()
        .map(|b| {
            b.eeproms
                .iter()
                .flat_map(|e| e.data.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    Ok((m, idle, n, image))
}

fn run(
    code: &[u8],
    sram: &[u8],
    eeprom: &Eeprom,
    budgets: &[u64],
    scale: usize,
    save: Option<&str>,
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "image bank0_CODE {} bytes fnv1a64 {:016x}, bank0_SRAM {} bytes fnv1a64 {:016x}",
        code.len(),
        fnv1a64(code),
        sram.len(),
        fnv1a64(sram)
    );
    let blank = vec![0xFFu8; 4 * 0x1_0000];
    let image = match eeprom {
        Eeprom::Blank => blank.clone(),
        Eeprom::Formatted => boot(code, sram, &blank)?.3,
        Eeprom::File(f) => std::fs::read(f).map_err(|e| format!("{f}: {e}"))?,
    };
    if let Some(f) = save {
        std::fs::write(f, &image).map_err(|e| format!("{f}: {e}"))?;
    }
    let _ = writeln!(
        out,
        "eeprom {} fnv1a64 {:016x}",
        match eeprom {
            Eeprom::Blank => "blank",
            Eeprom::Formatted => "formatted by a first blank boot",
            Eeprom::File(_) => "file",
        },
        fnv1a64(&image)
    );
    let (base, idle, n, _) = boot(code, sram, &image)?;
    let _ = writeln!(
        out,
        "boot: {n} virtual instructions, {} executed, {} skipped (boot ticks are 200,000 instructions, not the engine tick)",
        idle.executed, idle.skipped
    );
    let _ = writeln!(out, "\n== clock and timer stores of the boot ==");
    out.push_str(&report(base.bus.trace.as_ref().ok_or("no trace")?));
    let _ = writeln!(out, "\n== instructions the firmware needs per tick ==");
    let _ = writeln!(
        out,
        "need = executed + interrupt handlers per tick, skipped spin excluded; bound = ticks that used the whole budget; >ceil = ticks above 19,000"
    );
    let mut digests = Vec::new();
    for &b in budgets {
        let r = run_budget(&base, b, scale)?;
        let _ = writeln!(out, "\n-- budget {b} instructions per tick --\n{HEADER}");
        for p in &r.phases {
            let _ = writeln!(out, "{}", row(&summarise(p.name, &p.recs)));
        }
        let td = timed_digest(&r.timed);
        let _ = writeln!(
            out,
            "messages {} digest {:016x} set digest {:016x} timed digest {td:016x} state {:016x}",
            r.timed.len(),
            r.digest,
            r.set_digest,
            r.state
        );
        digests.push((b, r.digest, r.set_digest, td));
    }
    let _ = writeln!(out, "\n== does the budget change the message stream? ==");
    let first = digests.first().copied();
    for (b, d, sd, td) in &digests {
        let _ = writeln!(
            out,
            "budget {b:>7} against {}: same message set {}, same order {}, same arrival ticks {}",
            first.map_or(0, |f| f.0),
            first.is_some_and(|f| f.2 == *sd),
            first.is_some_and(|f| f.1 == *d),
            first.is_some_and(|f| f.3 == *td)
        );
    }
    Ok(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = parse(&args).and_then(|c| match c {
        Cmd::Scan(code) => std::fs::read(&code)
            .map(|b| scan_report(&b))
            .map_err(|e| format!("{code}: {e}")),
        Cmd::Run {
            code,
            sram,
            eeprom,
            budgets,
            scale,
            save,
        } => {
            let rd = |p: &str| std::fs::read(p).map_err(|e| format!("{p}: {e}"));
            run(
                &rd(&code)?,
                &rd(&sram)?,
                &eeprom,
                &budgets,
                scale,
                save.as_deref(),
            )
        }
    });
    match result {
        Ok(t) => print!("{t}"),
        Err(e) => {
            eprintln!("arm-tick-census: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn arguments_parse_with_defaults_and_options() {
        assert_eq!(parse(&v(&["scan", "c.bin"])), Ok(Cmd::Scan("c.bin".into())));
        assert_eq!(
            parse(&v(&["run", "c", "s"])),
            Ok(Cmd::Run {
                code: "c".into(),
                sram: "s".into(),
                eeprom: Eeprom::Blank,
                budgets: DEFAULT_BUDGETS.to_vec(),
                scale: DEFAULT_SCALE,
                save: None
            })
        );
        let Ok(Cmd::Run {
            eeprom,
            budgets,
            scale,
            save,
            ..
        }) = parse(&v(&[
            "run",
            "c",
            "s",
            "--eeprom",
            "formatted",
            "--budgets",
            "1,2",
            "--scale",
            "50",
            "--save-eeprom",
            "e.bin",
        ]))
        else {
            panic!("run expected")
        };
        assert_eq!(
            (eeprom, budgets, scale),
            (Eeprom::Formatted, vec![1, 2], 50)
        );
        assert_eq!(save.as_deref(), Some("e.bin"));
    }

    #[test]
    fn bad_arguments_are_refused() {
        for bad in [
            v(&[]),
            v(&["scan"]),
            v(&["run", "c"]),
            v(&["run", "c", "s", "--budgets", "0"]),
            v(&["run", "c", "s", "--budgets", "x"]),
            v(&["run", "c", "s", "--scale", "0"]),
            v(&["run", "c", "s", "--scale"]),
            v(&["run", "c", "s", "--nope", "1"]),
        ] {
            assert!(parse(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_default_budgets_are_the_legacy_one_then_the_hardware_ladder() {
        use nord_lle::tick_budget::{HARDWARE_TICK_INSNS, LEGACY_TICK_INSNS};
        assert_eq!(DEFAULT_BUDGETS[0], LEGACY_TICK_INSNS);
        assert_eq!(DEFAULT_BUDGETS[1], HARDWARE_TICK_INSNS);
        assert!(DEFAULT_BUDGETS[1..].windows(2).all(|w| w[0] > w[1]));
    }
}
