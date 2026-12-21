//! `sharc-org IMAGE [options]` drives the ORG Core2 section of the Nord Stage 4 DSP firmware in
//! the SHARC oracle: boot to the mailbox poll loop, then run N processing passes with scripted
//! data pokes between them, and dump the changed memory and the audio buffers.
//!
//! ```text
//! --entry PC          section entry (default 0x125C88, ORG Core2)
//! --boot N            boot instructions before the first pass (default 100000)
//! --trigger ADDR      mailbox word (default 0xB00E2)    --idle-pc PC  poll loop (default 0x125DDF)
//! --passes N          number of passes (default 1)      --max-pass-steps N  (default 200000)
//! --dev ADDR=V        scripted device read              --set REG=V   preset R/I/M/L/B register
//! --pre ADDR=V        data poke after boot, before pass 0
//! --poke PASS:ADDR=V  data poke right before pass PASS (0-based); V may be a float as f0.5
//! --lenient           skip unmodelled compute ops (exploration only, never for VERIFIED claims)
//! --diff [LO:HI]      list the data words each pass changed (optionally inside LO..HI)
//! --buf SPEC          capture channel `[@]ADDR:COUNT[:f32|q31[:STRIDE]]` after every pass
//! --wav FILE --rate R write the captured channels as a float WAV (default 48000 Hz)
//! --csv FILE          write pass,channel,index,address,raw,value rows
//! --watch LO:LEN[:LIMIT]  list the store sites (pc, count, address span) inside the window
//! --rwatch LO:LEN[:LIMIT]  list the load sites (pc, count, address span) inside the window
//! --trace LO:HI[:LIMIT]  log R/S/I/M before every step with pc in LO..=HI (per pass)
//! --trace-dm ADDR:COUNT  append COUNT SRAM data words from ADDR (hex, `-` outside SRAM) to every trace line
//! --boot-stores      with --watch, also list the store sites of the boot phase
//! --coverage         list the program-counter ranges each pass executed
//! --dump ADDR:COUNT   print data words after the last pass
//! --msg [PASS:]W1=W2  ARM message before pass PASS: DM(msg-base + W1) = W2   (repeatable)
//! --msg-script FILE   messages from a file, lines `PASS W1 W2` (`#` comments)
//! --msg-base ADDR     base of word 1 (default 0xE0000, the channel strips)
//! --rx-irq VEC:ST     start every pass by raising VEC (P4I on Core1) with SEC source id ST
//! --sc57x CORE        ADSP-2157x peripherals (SEC0, SPI2, DMA, TRU, L2) for core 1 or 2
//! --l2 ADDR:FILE      L2 image (with --sc57x)     --spi2-rx W,W  ARM master words for SPI2 before pass 0
//! --sec-raise ID      raise SEC source ID before every pass (with --sc57x)
//! --sport-rx CH:W,W   words queued on SPORT channel CH (0..7) for its receive DMA (with --sport-dma)
//! --sport-dma         SPORT channels move one work unit per pass; report the words sent (D364)
//! ```
//! Used with the images of `python tools/ns4_dsp_ldr.py IMG --sram DIR`; see
//! `docs/research/org-dsp-map.md`.
#[path = "sharc_org/args.rs"]
mod args;

use args::parse_args;
use nord_sharc::core::periph::l2::{BASE as L2_BASE, BYTES as L2_BYTES};
use nord_sharc::core::Core;
use nord_sharc::runner::audio::{capture, wav_bytes};
use nord_sharc::runner::msg;
use nord_sharc::runner::pass::{self, pc_ranges, run_pass, run_steps, runs, store_sites, PassEnd};
use std::fmt::Write as _;
use std::process::ExitCode;

/// Runs the script and returns the text report.
fn run(args: &[String]) -> Result<String, String> {
    let o = parse_args(args)?;
    let mut cfg = o.cfg.ok_or("no pass configuration")?;
    let data = std::fs::read(&o.image).map_err(|e| format!("{}: {e}", o.image))?;
    let mut core = Core::new(&data);
    core.lenient = o.lenient;
    core.pc = o.entry;
    for &(code, v) in &o.regs {
        core.write_ureg(code, v);
    }
    for &(n, high) in &o.flags {
        core.set_flag_input(n, high);
    }
    for &(a, v) in &o.devs {
        core.preset_device(a, v);
    }
    if let Some((lo, len, limit)) = o.watch {
        (core.watch, core.watch_len, core.watch_limit) = (lo, len, limit);
    }
    if let Some((lo, len, limit)) = o.rwatch {
        (core.rwatch, core.rwatch_len, core.watch_limit) = (lo, len, limit);
    }
    core.trace = None;
    if let Some(c) = o.sc57x {
        core.enable_sc57x(c);
        for (addr, file) in &o.l2 {
            let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
            let end = u64::from(*addr) + bytes.len() as u64;
            let l2 = u64::from(L2_BASE)..u64::from(L2_BASE) + L2_BYTES as u64;
            if !l2.contains(&u64::from(*addr)) || end > l2.end {
                return Err(format!(
                    "--l2 0x{addr:x}:{file}: {} bytes do not fit L2 (0x{L2_BASE:x}..0x{:x})",
                    bytes.len(),
                    l2.end
                ));
            }
            if let Some(s) = core.sc57x() {
                s.l2.load(*addr, &bytes);
            }
        }
        core.sc57x_feed_spi2(&o.spi2_rx);
        if o.sport_dma {
            core.enable_sport_dma();
        }
        for (ch, words) in &o.sport_rx {
            core.sc57x_sport_feed_rx(*ch, words);
        }
    } else if o.sport_dma || !o.l2.is_empty() || !o.sec_raise.is_empty() || !o.spi2_rx.is_empty() {
        return Err("--l2, --sec-raise, --spi2-rx and --sport-dma need --sc57x".into());
    }
    if let Some((name, st)) = &o.rx_irq {
        let v = core
            .vector_map()
            .by_name(name)
            .ok_or(format!("bad --rx-irq vector {name:?} for this core"))?;
        cfg.irq = Some((v, *st));
    }
    let mut out = String::new();
    if let Some(f) = run_steps(&mut core, o.boot) {
        return Err(format!("boot faulted: {}", pass::fault_text(&f)));
    }
    let _ = writeln!(out, "booted {} steps, pc 0x{:x}", core.steps, core.pc);
    if o.watch.is_some() && o.boot_stores {
        let boot: Vec<_> = core
            .watch_hits
            .iter()
            .zip(&core.watch_addrs)
            .map(|(&(_, pc, v), &a)| (pc, a, v))
            .collect();
        for (pc, n, lo, hi) in store_sites(&boot) {
            let _ = writeln!(
                out,
                "  boot store pc 0x{pc:x}: {n} stores, DM(0x{lo:x})..DM(0x{hi:x})"
            );
        }
    }
    for &(a, v) in &o.pre {
        core.dm_write(a, v)
            .map_err(|a| format!("bad --pre address 0x{a:x}"))?;
    }
    let mut channels: Vec<Vec<f32>> = vec![Vec::new(); o.bufs.len()];
    let mut csv = String::from("pass,channel,index,address,raw,value\n");
    core.trace = o.trace;
    core.trace_dm = o.trace_dm;
    for p in 0..o.passes {
        core.trace_log.clear();
        for &(_, a, v) in o.pokes.iter().filter(|q| q.0 == p) {
            core.dm_write(a, v)
                .map_err(|a| format!("bad --poke address 0x{a:x}"))?;
        }
        for m in o.msgs.iter().filter(|m| m.pass == p) {
            let a = msg::deliver(&mut core, o.msg_base, m)?;
            let _ = writeln!(
                out,
                "msg before pass {p}: 0x{:x}=0x{:x} -> DM(0x{a:x}) = 0x{:x}",
                m.word1, m.word2, m.word2
            );
        }
        for id in &o.sec_raise {
            core.sc57x_raise_source(*id);
        }
        let before = pass::snapshot(&mut core);
        let mut r = run_pass(&mut core, &cfg);
        if o.sport_dma {
            core.sc57x_sport_clock();
            for n in 0..8 {
                let w = core.sc57x_sport_take_tx(n);
                if !w.is_empty() {
                    let head: Vec<String> = w.iter().take(8).map(|v| format!("{v:x}")).collect();
                    let _ = writeln!(out, "  sport {n} tx {} words: {}", w.len(), head.join(" "));
                }
            }
            // receive writes of the clock belong to this pass: diff against the pre-pass snapshot
            r.changed = pass::diff(&mut core, &before);
        }
        let end = match &r.end {
            PassEnd::Idle => "back in the poll loop".to_string(),
            PassEnd::StepLimit => "step limit".to_string(),
            PassEnd::Fault(t) => format!("fault: {t}"),
        };
        let _ = writeln!(
            out,
            "pass {p}: {} steps, {end}, {} words changed, skipped ops {}",
            r.steps,
            r.changed.len(),
            core.skipped
        );
        if let Some((lo, hi)) = o.diff {
            let sel: Vec<_> = r
                .changed
                .iter()
                .copied()
                .filter(|c| c.0 >= lo && c.0 <= hi)
                .collect();
            for (addr, words) in runs(&sel) {
                let w: Vec<String> = words.iter().take(12).map(|v| format!("{v:x}")).collect();
                let _ = writeln!(out, "  DM(0x{addr:x}) +{}: {}", words.len(), w.join(" "));
            }
        }
        if o.coverage {
            let calls: Vec<String> = r
                .calls
                .iter()
                .map(|(t, ret)| format!("{t:x}<{ret:x}"))
                .collect();
            let _ = writeln!(out, "  calls (target<return): {}", calls.join(" "));
            let r: Vec<String> = pc_ranges(&r.visited)
                .iter()
                .map(|(a, b)| format!("{a:x}-{b:x}"))
                .collect();
            let _ = writeln!(out, "  executed pcs: {}", r.join(" "));
        }
        if o.watch.is_some() {
            for (pc, n, lo, hi) in store_sites(&r.writes) {
                let _ = writeln!(
                    out,
                    "  store pc 0x{pc:x}: {n} stores, DM(0x{lo:x})..DM(0x{hi:x})"
                );
            }
        }
        for l in &core.trace_log {
            let _ = writeln!(out, "  trace {l}");
        }
        if o.rwatch.is_some() {
            let loads: Vec<(u32, u32, u32)> =
                core.rwatch_hits.iter().map(|&(pc, a)| (pc, a, 0)).collect();
            for (pc, n, lo, hi) in store_sites(&loads) {
                let _ = writeln!(
                    out,
                    "  load pc 0x{pc:x}: {n} loads, DM(0x{lo:x})..DM(0x{hi:x})"
                );
            }
        }
        for (ch, spec) in o.bufs.iter().enumerate() {
            for (k, (addr, raw, v)) in capture(&mut core, spec).into_iter().enumerate() {
                channels[ch].push(v);
                let _ = writeln!(csv, "{p},{ch},{k},0x{addr:x},0x{raw:08x},{v}");
            }
        }
        if !matches!(r.end, PassEnd::Idle) {
            break;
        }
    }
    for (addr, n) in &o.dumps {
        let w: Vec<String> = (0..*n)
            .map(|k| format!("{:x}", core.dm_read(addr.wrapping_add(k)).unwrap_or(0)))
            .collect();
        let _ = writeln!(out, "DM(0x{addr:x}..): {}", w.join(" "));
    }
    if let Some(f) = &o.wav {
        std::fs::write(f, wav_bytes(&channels, o.rate)).map_err(|e| format!("{f}: {e}"))?;
        let _ = writeln!(out, "wrote {f}");
    }
    if let Some(f) = &o.csv {
        std::fs::write(f, csv).map_err(|e| format!("{f}: {e}"))?;
        let _ = writeln!(out, "wrote {f}");
    }
    Ok(out)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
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

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// Image whose code at 0x120000 is `DM(I0, M0) = 0` (Type 16b) followed by NOPs.
    fn tiny_image(name: &str) -> String {
        let path = std::env::temp_dir().join(name);
        let mut image = vec![0u8; 0x24_0000 + 32];
        for (k, p) in [0x9004u16, 0, 1, 1, 1].iter().enumerate() {
            image[0x24_0000 + 2 * k..0x24_0000 + 2 * k + 2].copy_from_slice(&p.to_le_bytes());
        }
        std::fs::write(&path, &image).unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn sport_dma_reports_the_words_a_transmit_channel_read_and_needs_sc57x() {
        let img = tiny_image("nord_sharc_org_sport_test.bin");
        let base = [
            &img[..],
            "--entry",
            "0x120000",
            "--boot",
            "0",
            "--idle-pc",
            "0x120002",
            "--set",
            "I0=0xB00E2",
            "--max-pass-steps",
            "10",
        ];
        let mut a: Vec<&str> = base.to_vec();
        a.push("--sport-dma");
        assert!(run(&args(&a)).is_err(), "--sport-dma without --sc57x");
        // SPORT2A (DMA4): two words of DM(0xB0010) of core 2 through the global byte view
        a.extend([
            "--sc57x",
            "2",
            "--pre",
            "0xB0010=0x11",
            "--pre",
            "0xB0011=0x12",
            "--pre",
            "0x31022204=0x28AC0040",
            "--pre",
            "0x3102220C=2",
            "--pre",
            "0x31022210=4",
            "--pre",
            "0x31022208=0x221",
        ]);
        let text = run(&args(&a)).unwrap();
        assert!(text.contains("sport 4 tx 2 words: 11 12"), "{text}");
    }

    #[test]
    fn l2_images_must_fit_rx_irq_names_follow_the_core_and_sport_receive_shows_in_the_diff() {
        let img = tiny_image("nord_sharc_org_sport2_test.bin");
        let l2 = std::env::temp_dir().join("nord_sharc_org_l2_test.bin");
        std::fs::write(&l2, [0u8; 8]).unwrap();
        let base = [
            &img[..],
            "--entry",
            "0x120000",
            "--boot",
            "0",
            "--idle-pc",
            "0x120002",
            "--set",
            "I0=0xB00E2",
            "--max-pass-steps",
            "10",
            "--sc57x",
            "1",
        ];
        let mut a: Vec<&str> = base.to_vec();
        let spec = format!("0x200ffffc:{}", l2.to_string_lossy());
        a.extend(["--l2", &spec]);
        let e = run(&args(&a)).unwrap_err();
        assert!(e.contains("do not fit L2"), "{e}");
        // names resolve with the 2157x table once --sc57x is given
        for name in ["TMZHI:1", "SECI:1"] {
            let mut a: Vec<&str> = base.to_vec();
            a.extend(["--rx-irq", name]);
            let r = run(&args(&a));
            assert!(
                r.as_ref().err().is_none_or(|e| !e.contains("bad --rx-irq")),
                "{name}: {r:?}"
            );
        }
        // SPORT2B (channel 5) receive: two words into DM(0xB0010..) of core 1 through the global view
        let mut a: Vec<&str> = base.to_vec();
        a.extend([
            "--sport-dma",
            "--sport-rx",
            "5:0x31,0x32",
            "--diff",
            "0xB0010:0xB0011",
            "--pre",
            "0x31022284=0x282C0040",
            "--pre",
            "0x3102228C=2",
            "--pre",
            "0x31022290=4",
            "--pre",
            "0x31022288=0x223",
        ]);
        let text = run(&args(&a)).unwrap();
        assert!(text.contains("DM(0xb0010) +2: 31 32"), "{text}");
    }

    #[test]
    fn a_scripted_run_pokes_diffs_and_writes_wav_and_csv() {
        let img = tiny_image("nord_sharc_org_test.bin");
        let wav = std::env::temp_dir().join("nord_sharc_org_test.wav");
        let csv = std::env::temp_dir().join("nord_sharc_org_test.csv");
        let text = run(&args(&[
            &img,
            "--entry",
            "0x120000",
            "--boot",
            "0",
            "--idle-pc",
            "0x120002",
            "--passes",
            "2",
            "--max-pass-steps",
            "10",
            "--set",
            "I0=0xB00E2",
            "--poke",
            "1:0xB0010=f1.0",
            "--diff",
            "--buf",
            "0xB0010:2",
            "--dump",
            "0xB0010:2",
            "--wav",
            &wav.to_string_lossy(),
            "--csv",
            &csv.to_string_lossy(),
        ]))
        .unwrap();
        assert!(
            text.contains("pass 0: 1 steps, back in the poll loop"),
            "{text}"
        );
        assert!(text.contains("pass 1:"), "{text}");
        assert!(text.contains("DM(0xb0010..): 3f800000 0"), "{text}");
        let w = std::fs::read(&wav).unwrap();
        assert_eq!(w.len(), 44 + 2 * 2 * 4); // two passes, two samples, one channel
        let rows = std::fs::read_to_string(&csv).unwrap();
        assert!(rows.contains("1,0,0,0xb0010,0x3f800000,1"), "{rows}");
        std::fs::remove_file(img).ok();
        std::fs::remove_file(wav).ok();
        std::fs::remove_file(csv).ok();
    }

    #[test]
    fn a_message_is_stored_before_its_pass_and_reported() {
        let img = tiny_image("nord_sharc_org_msg_test.bin");
        let text = run(&args(&[
            &img,
            "--entry",
            "0x120000",
            "--boot",
            "0",
            "--idle-pc",
            "0x120002",
            "--passes",
            "2",
            "--max-pass-steps",
            "10",
            "--set",
            "I0=0xB00E2",
            "--msg",
            "1:3=0x8012082f",
            "--msg-base",
            "0xB0010",
            "--dump",
            "0xB0010:5",
        ]))
        .unwrap();
        assert!(
            text.contains("msg before pass 1: 0x3=0x8012082f -> DM(0xb0013) = 0x8012082f"),
            "{text}"
        );
        assert!(text.contains("DM(0xb0010..): 0 0 0 8012082f 0"), "{text}");
        std::fs::remove_file(img).ok();
    }

    #[test]
    fn bad_arguments_are_rejected() {
        assert!(run(&args(&[])).is_err());
        assert!(run(&args(&["x.bin", "--bogus"])).is_err());
        assert!(run(&args(&["x.bin", "--passes"])).is_err());
        assert!(run(&args(&["no_such_file.bin"])).is_err());
    }
}
