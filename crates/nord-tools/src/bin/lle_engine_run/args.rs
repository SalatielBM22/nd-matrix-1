//! Arguments of `lle_engine_run`.

use super::{boot, sample, tiers};
use events::{parse_bend, parse_dsp_message, parse_event};
use nord_arm::machine::system::Message;
use nord_core::lle_io::LleEvent;
use nord_lle::fx_effect::FxEffect;
use nord_lle::keybed::InputMode;
use nord_lle::tick_budget::TickBudget;
use std::path::PathBuf;

#[path = "events.rs"]
mod events;

pub struct Args {
    pub dir: PathBuf,
    pub ticks: u64,
    pub runs: u32,
    pub events: Vec<(u64, LleEvent)>,
    pub dsp_messages: Vec<(u64, Message)>,
    pub npno: Option<PathBuf>,
    pub no_arm: bool,
    pub wav: Option<String>,
    pub dump_msgs: Option<PathBuf>,
    pub tier: tiers::TierOpts,
    pub boot: boot::BootOpts,
    pub sample: sample::SampleOpts,
    pub budget: Option<TickBudget>,
    pub delivery: bool,
    pub trace_smp_voice: bool,
    /// `--irq-tick-step N`: tick word counts per read inside an injected ARM interrupt
    /// (`Machine::irq_tick_step`); 0 (default) keeps the word frozen as every older run did.
    pub irq_tick_step: u64,
    /// `--boot-gpio-ready`: installs `Hook::GpioReady` before the ARM boot, so the firmware's
    /// sample manager can scan the served library (`NS4_LLE_FLASH_IMAGE`); default off.
    pub boot_gpio_ready: bool,
    /// `--sy-service-feed`: opt-in, see `nord_sharc::runner::sy_service_feed`.
    pub sy_service_feed: bool,
    /// `--boot-budget N`: instruction budget of the ARM boot (default `nord_lle::arm::BOOT_BUDGET`).
    pub boot_budget: Option<u64>,
    /// `--trace-sy-store ADDR:LEN`, repeatable: opt-in store watch of the SY core (`sy_trace.rs`).
    pub sy_stores: Vec<super::sy_trace::Window>,
    /// `--probe NODE:ADDR:COUNT`, repeatable (`dm_probe.rs`).
    pub probes: Vec<super::dm_probe::Probe>,
    /// `--rwatch` and `--wwatch NODE:ADDR:LEN`, repeatable (`rwatch.rs`).
    pub rwatches: Vec<super::rwatch::Watch>,
    /// `--master-clock`: feeds PNO core 1's Master Clock position to the ARM's SPI reads
    /// (`nord_lle::return_feed`), so a layer arpeggiator steps.
    pub master_clock: bool,
    /// `--synth-tap`: adds the synth voice channel records of `pno2` and `org2` to their output
    /// (`nord_sharc::runner::audio_bus_voice`).
    pub synth_tap: bool,
    /// `--arm-count ADDR`, repeatable: call counters at ARM function entries.
    pub arm_counts: Vec<u32>,
    /// `--return-log N`: records the first N DSP-to-ARM SPI reads (`DspReturn::log`).
    pub return_log: usize,
    /// `--arm-peek ADDR[>OFF...][:COUNT]`, repeatable (`arm_peek.rs`).
    pub arm_peeks: Vec<super::arm_peek::Peek>,
    pub input: InputMode,
    /// `--fx-reverb off|0..=11`: opt-in effect install (`nord_lle::fx_effect`, D455), default
    /// none.
    pub fx: Option<FxEffect>,
    /// `--fx-routing firmware`: opt-in wiring from the images' DMA descriptors
    /// (`nord_lle::fw_route`, D482), default the assumed `default_routes`.
    pub fw_routing: bool,
    /// `--smp-bus-tap`: reads the piano chip at its layer bus (`golden::fw::SMP_BUS_TAP`, a unity
    /// stand-in) instead of its post stage ring, which stays silent in this engine; default off.
    pub smp_bus_tap: bool,
    /// `--sy-pitch-link`: the voice cores write the SY pitch table and the SY runs one interrupt
    /// per pass (`nord_lle::fw_route::sy_pitch`); needs `--fx-routing firmware`. Default off.
    pub sy_pitch_link: bool,
}

pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        dir: PathBuf::new(),
        ticks: 2400,
        runs: 2,
        events: Vec::new(),
        dsp_messages: Vec::new(),
        npno: None,
        no_arm: false,
        wav: None,
        dump_msgs: None,
        tier: tiers::TierOpts::default(),
        boot: boot::BootOpts::default(),
        sample: sample::SampleOpts::default(),
        budget: None,
        delivery: false,
        trace_smp_voice: false,
        irq_tick_step: 0,
        boot_gpio_ready: false,
        sy_service_feed: false,
        boot_budget: None,
        sy_stores: Vec::new(),
        probes: Vec::new(),
        rwatches: Vec::new(),
        master_clock: false,
        synth_tap: false,
        arm_counts: Vec::new(),
        return_log: 0,
        arm_peeks: Vec::new(),
        input: InputMode::default(),
        fx: None,
        fw_routing: false,
        smp_bus_tap: false,
        sy_pitch_link: false,
    };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--dir" => a.dir = val()?.into(),
            "--ticks" => a.ticks = val()?.parse().map_err(|e| format!("--ticks: {e}"))?,
            "--runs" => a.runs = val()?.parse().map_err(|e| format!("--runs: {e}"))?,
            "--note-on" | "--note-off" | "--cc" | "--pc" => a.events.push(parse_event(k, &val()?)?),
            "--bend" => a.events.push(parse_bend(&val()?)?),
            "--dsp-message" => a.dsp_messages.push(parse_dsp_message(&val()?)?),
            "--npno" => a.npno = Some(val()?.into()),
            "--no-arm" => a.no_arm = true,
            "--wav" => a.wav = Some(val()?),
            "--dump-msgs" => a.dump_msgs = Some(val()?.into()),
            "--fx-reverb" => {
                a.fx = Some(FxEffect::parse(&val()?).map_err(|e| format!("--fx-reverb {e}"))?)
            }
            "--fx-routing" => match val()?.as_str() {
                "firmware" => a.fw_routing = true,
                "assumed" => a.fw_routing = false,
                v => return Err(format!("--fx-routing {v:?}: expected firmware or assumed")),
            },
            "--tick-budget" => a.budget = Some(val()?.parse()?),
            "--delivery" => a.delivery = true,
            "--trace-smp-voice" => a.trace_smp_voice = true,
            "--boot-gpio-ready" => a.boot_gpio_ready = true,
            "--sy-pitch-link" => a.sy_pitch_link = true,
            "--sy-service-feed" => a.sy_service_feed = true,
            "--smp-bus-tap" => a.smp_bus_tap = true,
            "--boot-budget" => {
                a.boot_budget = Some(val()?.parse().map_err(|e| format!("--boot-budget: {e}"))?)
            }
            "--irq-tick-step" => {
                a.irq_tick_step = val()?
                    .parse()
                    .map_err(|e| format!("--irq-tick-step: {e}"))?
            }
            "--trace-sy-store" => a.sy_stores.push(super::sy_trace::parse(&val()?)?),
            "--arm-peek" => a.arm_peeks.push(super::arm_peek::parse(&val()?)?),
            "--synth-tap" => a.synth_tap = true,
            "--master-clock" => a.master_clock = true,
            "--arm-count" => a.arm_counts.push(super::arm_peek::parse(&val()?)?.start),
            "--return-log" => {
                a.return_log = val()?.parse().map_err(|e| format!("--return-log: {e}"))?
            }
            "--probe" => a.probes.push(super::dm_probe::parse(&val()?)?),
            "--rwatch" => a.rwatches.push(super::rwatch::parse(&val()?, false)?),
            "--wwatch" => a.rwatches.push(super::rwatch::parse(&val()?, true)?),
            "--input-mode" => {
                let v = val()?;
                a.input = InputMode::parse(&v)
                    .ok_or(format!("--input-mode {v:?}: expected instant or paced"))?;
            }
            _ => {
                if !a.tier.flag(k, &mut val)?
                    && !a.boot.flag(k, &mut val)?
                    && !a.sample.flag(k, &mut val)?
                {
                    return Err(format!("unknown argument {k:?}"));
                }
            }
        }
    }
    if a.dir.as_os_str().is_empty() || a.runs == 0 {
        return Err("usage: lle_engine_run --dir DIR [--ticks N] [--runs N] [--note-on T:N:V]... [--note-off T:N]... [--npno FILE] [--no-arm] [--wav OUT]".into());
    }
    if a.no_arm && a.boot.is_set() {
        return Err("--boot-log and --volume need the ARM (drop --no-arm)".into());
    }
    if a.no_arm && a.sample.is_set() {
        return Err("--sample needs the ARM (drop --no-arm)".into());
    }
    if a.sy_pitch_link && !a.fw_routing {
        return Err("--sy-pitch-link needs --fx-routing firmware".into());
    }
    if a.no_arm && a.master_clock {
        return Err("--master-clock needs the ARM (drop --no-arm)".into());
    }
    if a.fx.is_some() && a.no_arm {
        return Err("--fx-reverb needs the ARM".into());
    }
    if a.smp_bus_tap && a.fw_routing {
        return Err("--smp-bus-tap needs --fx-routing assumed: the firmware wiring takes the SMP transmit units, not the node output".into());
    }
    a.tier.check()?;
    a.events.sort_by_key(|e| e.0);
    a.dsp_messages.sort_by_key(|e| e.0);
    Ok(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_options_conflict_with_no_arm() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(parse(&v(&["--dir", "d", "--no-arm", "--volume", "127"])).is_err());
        assert!(parse(&v(&["--dir", "d", "--volume", "127"])).is_ok());
    }

    #[test]
    fn the_smp_tap_is_opt_in_and_excludes_the_firmware_wiring() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(!parse(&v(&["--dir", "d"])).unwrap().smp_bus_tap);
        assert!(
            parse(&v(&["--dir", "d", "--smp-bus-tap"]))
                .unwrap()
                .smp_bus_tap
        );
        let both = ["--dir", "d", "--smp-bus-tap", "--fx-routing", "firmware"];
        assert!(parse(&v(&both)).is_err());
    }

    #[test]
    fn events_are_collected_from_every_flag() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let a = parse(&v(&["--dir", "d", "--bend", "9:0", "--cc", "5:7:64"])).unwrap();
        assert_eq!(a.events.iter().map(|e| e.0).collect::<Vec<_>>(), vec![5, 9]);
        let a = parse(&v(&["--dir", "d", "--dsp-message", "1:1:4:2:3"])).unwrap();
        assert_eq!((a.dsp_messages.len(), a.dsp_messages[0].1.word2), (1, 3));
    }

    #[test]
    fn the_effect_is_off_unless_asked_and_conflicts_with_no_arm() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(parse(&v(&["--dir", "d"])).unwrap().fx, None);
        let a = parse(&v(&["--dir", "d", "--fx-reverb", "3"])).unwrap();
        assert_eq!(a.fx.unwrap().reverb_type, Some(3));
        let off = parse(&v(&["--dir", "d", "--fx-reverb", "off"])).unwrap();
        assert_eq!(off.fx.unwrap().reverb_type, None);
        assert!(parse(&v(&["--dir", "d", "--fx-reverb", "99"])).is_err());
        assert!(parse(&v(&["--dir", "d", "--no-arm", "--fx-reverb", "3"])).is_err());
        let both = parse(&v(&["--dir", "d", "--sample", "s", "--fx-reverb", "3"])).unwrap();
        assert!(both.sample.file.is_some() && both.fx.is_some());
    }

    #[test]
    fn the_firmware_routing_is_off_unless_asked() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(!parse(&v(&["--dir", "d"])).unwrap().fw_routing);
        let on = parse(&v(&["--dir", "d", "--fx-routing", "firmware"])).unwrap();
        assert!(on.fw_routing);
        assert!(parse(&v(&["--dir", "d", "--fx-routing", "x"])).is_err());
    }

    #[test]
    fn the_pitch_link_is_off_by_default_and_needs_the_firmware_routing() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(!parse(&v(&["--dir", "d"])).unwrap().sy_pitch_link);
        assert!(parse(&v(&["--dir", "d", "--sy-pitch-link"])).is_err());
        let on = parse(&v(&[
            "--dir",
            "d",
            "--fx-routing",
            "firmware",
            "--sy-pitch-link",
        ]));
        assert!(on.unwrap().sy_pitch_link);
    }

    #[test]
    fn master_clock_conflicts_with_no_arm() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(parse(&v(&["--dir", "d", "--no-arm", "--master-clock"])).is_err());
        assert!(parse(&v(&["--dir", "d", "--master-clock"])).is_ok());
    }

    #[test]
    fn sample_options_are_parsed_and_conflict_with_no_arm() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let a = parse(&v(&[
            "--dir",
            "d",
            "--sample",
            "s.nsmp4",
            "--sample-bind-after",
            "300",
        ]))
        .unwrap();
        assert_eq!(a.sample.tick(), 300);
        assert!(a.sample.file.is_some());
        assert!(parse(&v(&["--dir", "d", "--no-arm", "--sample", "s.nsmp4"])).is_err());
        assert!(parse(&v(&["--dir", "d"])).unwrap().sample.file.is_none());
    }

    #[test]
    fn smp_voice_trace_flag_is_accepted() {
        let a = parse(&["--dir".into(), "images".into(), "--trace-smp-voice".into()]).unwrap();
        assert!(a.trace_smp_voice);
    }

    #[test]
    fn irq_tick_step_and_sy_store_trace_default_off_and_parse() {
        let off = parse(&["--dir".into(), "images".into()]).unwrap();
        assert_eq!((off.irq_tick_step, off.sy_stores.len()), (0, 0));
        assert!(!off.boot_gpio_ready && off.boot_budget.is_none());
        assert!(!off.sy_service_feed);
        let b = parse(&[
            "--dir".into(),
            "i".into(),
            "--boot-budget".into(),
            "7000000000".into(),
        ])
        .unwrap();
        assert_eq!(b.boot_budget, Some(7_000_000_000));
        assert!(parse(&[
            "--dir".into(),
            "i".into(),
            "--boot-budget".into(),
            "x".into()
        ])
        .is_err());
        assert!(
            parse(&["--dir".into(), "i".into(), "--boot-gpio-ready".into()])
                .unwrap()
                .boot_gpio_ready
        );
        assert!(
            parse(&["--dir".into(), "i".into(), "--sy-service-feed".into()])
                .unwrap()
                .sy_service_feed
        );
        let a = parse(&[
            "--dir".into(),
            "images".into(),
            "--irq-tick-step".into(),
            "1".into(),
            "--trace-sy-store".into(),
            "0x9354a:160".into(),
        ])
        .unwrap();
        assert_eq!((a.irq_tick_step, a.sy_stores.len()), (1, 1));
        assert!(parse(&[
            "--dir".into(),
            "i".into(),
            "--irq-tick-step".into(),
            "x".into()
        ])
        .is_err());
    }
}
