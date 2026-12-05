//! One core of `lle_sharc_bench`: the `--core` argument, and the booted, armed job it makes.
use nord_sharc::core::UopBuildReport;
use nord_sharc::runner::live_presets::{boot_core, preset_named};
use nord_sharc::runner::msg::parse_msg_text;
use nord_sharc::runner::pass_sched::{Engine, PassJob};
use nord_sharc::runner::periph_run::PeriphOpts;
use nord_sharc::runner::uop_pass::{arm_for, ranges_for, RangeMode};

#[derive(Debug)]
pub struct CoreSpec {
    pub name: String,
    pub image: String,
    pub preset: String,
    pub msgs: Option<String>,
    pub tag: Option<String>,
}

/// `NAME=IMAGE,PRESET[,MSGFILE[,TAG]]`.
pub fn parse_core(s: &str) -> Result<CoreSpec, String> {
    let bad = || format!("bad --core {s:?} (want NAME=IMAGE,PRESET[,MSGFILE[,TAG]])");
    let (name, rest) = s.split_once('=').ok_or_else(bad)?;
    let f: Vec<&str> = rest.split(',').collect();
    if f.len() < 2 || f.len() > 4 {
        return Err(bad());
    }
    let opt = |i: usize| f.get(i).filter(|v| !v.is_empty()).map(|v| v.to_string());
    Ok(CoreSpec {
        name: name.into(),
        image: f[0].into(),
        preset: f[1].into(),
        msgs: opt(2),
        tag: opt(3),
    })
}

/// One line per interrupt-driven core (SY1SY2, SMP): what its tapped frames held over every pass
/// it ran, warm-up included, and the model's own counters (interrupts, FIFO resets, pairs taken,
/// messages still queued). The proof that the chip made sound (`audible`) and the digest that two
/// runs compare.
pub fn isr_text(jobs: &[PassJob]) -> String {
    let mut out = String::new();
    for j in jobs {
        if let Some(d) = &j.isr {
            let s = d.stats;
            out += &format!(
                "{} | isr passes={} frames={} nonzero={} peak={:.6e} non-finite={} audible={} digest={:016x} | {}\n",
                j.name,
                s.passes,
                s.frames,
                s.nonzero_frames,
                s.peak,
                s.non_finite,
                s.is_audible(),
                s.digest,
                d.model.report()
            );
        }
    }
    out
}

/// A job and, for the uop engines, what arming it built.
pub struct Armed {
    pub job: PassJob,
    pub build: Option<UopBuildReport>,
}

/// How a uop engine is armed: the `native::FAM_*` bit set, how the code is found and, for the probe,
/// the number of passes it runs.
#[derive(Clone, Copy, Debug)]
pub struct Arming {
    pub families: u32,
    pub ranges: RangeMode,
    pub probe_passes: u32,
}

pub fn job(spec: &CoreSpec, engine: Engine, arming: Arming) -> Result<Armed, String> {
    let data = std::fs::read(&spec.image).map_err(|e| format!("{}: {e}", spec.image))?;
    let preset = preset_named(&spec.preset).ok_or_else(|| format!("preset {:?}", spec.preset))?;
    let msgs = match &spec.msgs {
        Some(f) => parse_msg_text(&std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?)?,
        None => Vec::new(),
    };
    // FX, PNO and ORG run on an ADSP-2157x (SHARC+), SY and SMP on an ADSP-21489, like the cores of
    // `nord_lle::load::periph_for`; `NS4_BENCH_21489` set runs them with the 21489 rules instead,
    // to read the cost of the SHARC+ rules as a ratio
    let plus = !(preset.sy || preset.smp) && std::env::var_os("NS4_BENCH_21489").is_none();
    let boot = || {
        boot_core(
            &data,
            &preset,
            &PeriphOpts {
                sharc_plus: plus,
                ..PeriphOpts::default()
            },
        )
    };
    let mut core = boot()?;
    // the sample chips (`sy`, `smp`) are interrupt driven: their job runs audio interrupts on
    // the interpreter whatever engine was asked for (`PassJob::from_preset`)
    let mut engine = if preset.sy { Engine::Interp } else { engine };
    let mut build = None;
    match (&spec.tag, engine) {
        (Some(tag), Engine::Aot) => {
            core.enable_aot_tag(tag)?;
        }
        (_, Engine::Uop | Engine::UopChecked | Engine::UopNative) => {
            let fail = |e: String| format!("{}: {e}", spec.name);
            let ranges = ranges_for(arming.ranges, boot, &preset, &msgs, arming.probe_passes)
                .map_err(fail)?;
            let idle_pc = preset.idle_pc;
            build = arm_for(
                &mut core,
                engine,
                arming.families,
                idle_pc,
                ranges.as_deref(),
            )
            .map_err(fail)?;
        }
        _ => engine = Engine::Interp,
    }
    let job = PassJob::from_preset(&spec.name, core, &preset, msgs, engine);
    Ok(Armed { job, build })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_specs_parse_with_optional_msgs_and_tag() {
        let c = parse_core("A=img.bin,org,m.txt,TAG").unwrap();
        assert_eq!(
            (c.name.as_str(), c.image.as_str(), c.preset.as_str()),
            ("A", "img.bin", "org")
        );
        assert_eq!(
            (c.msgs.as_deref(), c.tag.as_deref()),
            (Some("m.txt"), Some("TAG"))
        );
        let c = parse_core("B=img.bin,pno").unwrap();
        assert!(c.msgs.is_none() && c.tag.is_none());
        let c = parse_core("C=img.bin,org,,TAG").unwrap();
        assert!(c.msgs.is_none() && c.tag.as_deref() == Some("TAG"));
        assert!(parse_core("nope").is_err() && parse_core("D=only").is_err());
    }

    /// A synthetic image whose ORG entry (`0x125C88`) is `JUMP 0x125C88`, so the 100,000-step boot
    /// of the preset spins in place: no firmware, enough to test the arming of a job.
    fn spin_image(tag: &str) -> String {
        let mut image = vec![0u8; 0x12_5C88 * 2 + 6];
        for (k, p) in [0x063e_u16, 0x0012, 0x5C88].iter().enumerate() {
            let o = (0x12_5C88 + k) * 2;
            image[o..o + 2].copy_from_slice(&p.to_le_bytes());
        }
        let path = std::env::temp_dir().join(format!("uop_bench_{tag}_{}.bin", std::process::id()));
        std::fs::write(&path, image).unwrap();
        path.to_string_lossy().into_owned()
    }

    fn spec(image: &str) -> CoreSpec {
        parse_core(&format!("T={image},org")).unwrap()
    }

    /// Arming with the extent scan: what the engine arms with unless told otherwise.
    const EXTENT: Arming = Arming {
        families: 0,
        ranges: RangeMode::Extent,
        probe_passes: 0,
    };

    #[test]
    fn a_uop_engine_arms_the_core_and_the_others_do_not() {
        let image = spin_image("arm");
        for engine in [Engine::Uop, Engine::UopChecked] {
            let a = job(&spec(&image), engine, EXTENT).unwrap();
            assert_eq!(a.job.engine, engine);
            assert!(a.build.is_some() && a.job.core.uop_enabled(), "{engine:?}");
            assert_eq!(
                a.job.cfg.idle_pc, 0x12_5DDF,
                "the poll loop of the org preset"
            );
        }
        let a = job(&spec(&image), Engine::Interp, EXTENT).unwrap();
        assert!(a.build.is_none() && !a.job.core.uop_enabled());
        // aot without a tag stays on the interpreter, as before
        let a = job(&spec(&image), Engine::Aot, EXTENT).unwrap();
        assert_eq!((a.job.engine, a.build.is_none()), (Engine::Interp, true));
        std::fs::remove_file(&image).unwrap();
    }

    #[test]
    fn a_probe_arms_the_core_from_the_pcs_of_its_passes_and_only_for_the_uop_engines() {
        let image = spin_image("probe");
        let probe = Arming {
            ranges: RangeMode::Probe,
            probe_passes: 1,
            ..EXTENT
        };
        let a = job(&spec(&image), Engine::Uop, probe).unwrap();
        assert!(a.build.is_some() && a.job.core.uop_enabled());
        // the probe ran on a second boot: the armed core did not take a step of it
        let plain = job(&spec(&image), Engine::Uop, EXTENT).unwrap();
        assert_eq!(a.job.core.steps, plain.job.core.steps);
        // the interpreter never probes: a probe request costs it nothing
        let a = job(&spec(&image), Engine::Interp, probe).unwrap();
        assert!(a.build.is_none() && !a.job.core.uop_enabled());
        std::fs::remove_file(&image).unwrap();
    }

    #[test]
    fn a_native_request_is_armed_or_refused_with_the_feature_hint() {
        let image = spin_image("native");
        match job(&spec(&image), Engine::UopNative, EXTENT) {
            Ok(a) => assert!(a.job.core.uop_enabled()),
            Err(e) => assert!(e.contains("uop-native") && e.contains("T:"), "{e}"),
        }
        std::fs::remove_file(&image).unwrap();
    }

    #[test]
    fn a_sample_chip_job_is_interrupt_driven_and_ignores_the_uop_engine() {
        // a blank image: the sy preset boots 100,000 steps of NOPs and reaches no fault
        let image = std::env::temp_dir().join(format!("uop_bench_sy_{}.bin", std::process::id()));
        std::fs::write(&image, vec![0u8; 0x24_0000]).unwrap();
        let spec = parse_core(&format!("S={},sy", image.display())).unwrap();
        let a = job(&spec, Engine::Uop, EXTENT).unwrap();
        assert!(a.job.isr.is_some(), "an ISR job");
        assert_eq!(a.job.engine, Engine::Interp);
        assert!(a.build.is_none() && !a.job.core.uop_enabled());
        let text = isr_text(&[a.job]);
        assert!(
            text.starts_with("S | isr passes=0 frames=0 nonzero=0 ")
                && text.contains("audible=false"),
            "{text}"
        );
        std::fs::remove_file(&image).unwrap();
    }

    #[test]
    fn a_poll_job_has_no_isr_line() {
        assert_eq!(isr_text(&[]), "");
    }

    #[test]
    fn a_missing_image_is_an_error() {
        assert!(job(&spec("no/such/image.bin"), Engine::Uop, EXTENT).is_err());
    }
}
