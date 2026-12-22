//! Arguments of `lle_engine_run`.

use super::{boot, sample, tiers};
use nord_arm::machine::system::Message;
use nord_core::lle_io::LleEvent;
use nord_lle::fx_effect::FxEffect;
use nord_lle::keybed::InputMode;
use nord_lle::tick_budget::TickBudget;
use std::path::PathBuf;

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
    /// `--sy-pitch-link`: the voice cores write the SY pitch table and the SY runs one interrupt
    /// per pass (`nord_lle::fw_route::sy_pitch`); needs `--fx-routing firmware`. Default off.
    pub sy_pitch_link: bool,
}

fn parse_event(kind: &str, v: &str) -> Result<(u64, LleEvent), String> {
    let f: Vec<u64> = v
        .split(':')
        .map(|x| x.parse::<u64>().map_err(|e| format!("{kind} {v:?}: {e}")))
        .collect::<Result<_, _>>()?;
    let bad = || format!("bad {kind} {v:?} (data bytes are 0..=127)");
    if f.iter().skip(1).any(|x| *x > 127) {
        return Err(bad());
    }
    match (kind, f.as_slice()) {
        ("--note-on", [t, n, vel]) => Ok((
            *t,
            LleEvent::NoteOn {
                channel: 0,
                note: u8::try_from(*n).map_err(|_| bad())?,
                velocity: u8::try_from(*vel).map_err(|_| bad())?,
            },
        )),
        ("--note-off", [t, n]) => Ok((
            *t,
            LleEvent::NoteOff {
                channel: 0,
                note: u8::try_from(*n).map_err(|_| bad())?,
                velocity: 0,
            },
        )),
        ("--cc", [t, c, v]) => Ok((
            *t,
            LleEvent::ControlChange {
                channel: 0,
                controller: u8::try_from(*c).map_err(|_| bad())?,
                value: u8::try_from(*v).map_err(|_| bad())?,
            },
        )),
        ("--pc", [t, p]) => Ok((
            *t,
            LleEvent::ProgramChange {
                channel: 0,
                program: u8::try_from(*p).map_err(|_| bad())?,
            },
        )),
        _ => Err(bad()),
    }
}

fn parse_dsp_message(v: &str) -> Result<(u64, Message), String> {
    let f: Vec<&str> = v.split(':').collect();
    let bad = || format!("bad --dsp-message {v:?} (want TICK:PATH:COMM:WORD:VALUE)");
    if f.len() != 5 {
        return Err(bad());
    }
    let number = |s: &str| -> Result<u32, String> {
        if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).map_err(|_| bad())
        } else {
            s.parse().map_err(|_| bad())
        }
    };
    let tick = f[0].parse::<u64>().map_err(|_| bad())?;
    let path = u8::try_from(number(f[1])?).map_err(|_| bad())?;
    let comm = u8::try_from(number(f[2])?).map_err(|_| bad())?;
    let word1 = number(f[3])?;
    let word2 = number(f[4])?;
    Ok((
        tick,
        Message {
            path,
            comm,
            word1,
            word2,
            pc: 0,
            age: 0,
        },
    ))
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
        master_clock: false,
        synth_tap: false,
        arm_counts: Vec::new(),
        return_log: 0,
        arm_peeks: Vec::new(),
        input: InputMode::default(),
        fx: None,
        fw_routing: false,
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
    if a.fx.is_some() && (a.no_arm || a.sample.is_set()) {
        return Err("--fx-reverb needs the ARM and cannot be combined with --sample".into());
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
    fn data_bytes_above_127_are_rejected() {
        assert!(parse_event("--note-on", "1:60:127").is_ok());
        assert!(parse_event("--note-on", "1:60:128").is_err());
        assert!(parse_event("--note-off", "1:200").is_err());
    }

    #[test]
    fn boot_options_conflict_with_no_arm() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(parse(&v(&["--dir", "d", "--no-arm", "--volume", "127"])).is_err());
        assert!(parse(&v(&["--dir", "d", "--volume", "127"])).is_ok());
    }

    #[test]
    fn the_effect_is_off_unless_asked_and_conflicts_with_no_arm_and_sample() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(parse(&v(&["--dir", "d"])).unwrap().fx, None);
        let a = parse(&v(&["--dir", "d", "--fx-reverb", "3"])).unwrap();
        assert_eq!(a.fx.unwrap().reverb_type, Some(3));
        let off = parse(&v(&["--dir", "d", "--fx-reverb", "off"])).unwrap();
        assert_eq!(off.fx.unwrap().reverb_type, None);
        assert!(parse(&v(&["--dir", "d", "--fx-reverb", "99"])).is_err());
        assert!(parse(&v(&["--dir", "d", "--no-arm", "--fx-reverb", "3"])).is_err());
        assert!(parse(&v(&["--dir", "d", "--sample", "s", "--fx-reverb", "3"])).is_err());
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
    fn a_controller_event_carries_its_values_and_rejects_big_ones() {
        assert!(matches!(
            parse_event("--cc", "5:64:127").unwrap(),
            (
                5,
                LleEvent::ControlChange {
                    channel: 0,
                    controller: 64,
                    value: 127
                }
            )
        ));
        assert!(parse_event("--cc", "5:64:128").is_err());
    }

    #[test]
    fn a_program_change_is_parsed_as_an_event() {
        assert!(matches!(
            parse_event("--pc", "6000:0").unwrap(),
            (
                6000,
                LleEvent::ProgramChange {
                    channel: 0,
                    program: 0
                }
            )
        ));
        assert!(parse_event("--pc", "6000:128").is_err());
        assert!(parse_event("--pc", "6000").is_err());
    }

    #[test]
    fn a_note_event_carries_its_tick_and_channel_zero() {
        let (t, e) = parse_event("--note-off", "9:61").unwrap();
        assert_eq!(t, 9);
        assert!(matches!(
            e,
            LleEvent::NoteOff {
                channel: 0,
                note: 61,
                velocity: 0
            }
        ));
    }

    #[test]
    fn dsp_message_parses_decimal_ticks_and_hex_words() {
        let a = parse(&[
            "--dir".into(),
            "images".into(),
            "--dsp-message".into(),
            "1000:1:4:0x9403e:0x3f800000".into(),
        ])
        .unwrap();
        assert_eq!(
            a.dsp_messages,
            vec![(
                1000,
                Message {
                    path: 1,
                    comm: 4,
                    word1: 0x9403e,
                    word2: 0x3f800000,
                    pc: 0,
                    age: 0,
                }
            )]
        );
        assert!(parse(&[
            "--dir".into(),
            "images".into(),
            "--dsp-message".into(),
            "x:1:4:0:0".into(),
        ])
        .is_err());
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
