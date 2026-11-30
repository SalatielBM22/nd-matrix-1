//! Start-up presets of the chips `sharc-live` can serve (D138, D144, D153): the constants of `sharc-sys`
//! (`--pno`, default ORG) as data, so one binary serves PNO core 1, and the organ program that runs
//! on ORG core 1, ORG core 2 and PNO core 2 (loader entry `0x125C88`, `dsp-image-hunt.md` s5.17).
use super::fx_run::{FxCore, FX1, FX2};
use super::pass::{fault_text, run_steps};
use super::periph_run::PeriphOpts;
use super::system::PNO_PING_PONG;
use crate::core::Core;

/// Start-up of one core program: entry, poll loop, mailbox, board gates.
#[derive(Clone, Debug)]
pub struct Preset {
    pub entry: u32,
    pub idle_pc: u32,
    pub trigger: u32,
    pub boot: u64,
    pub irq: Option<(u8, u32)>,
    pub ping_pong: Option<(u32, u32, u32)>,
    pub devs: Vec<(u32, u32)>,
    pub flag1: bool,
    /// The SY1SY2 sample chip: FLAG12 high and the interrupt-driven pass of `live_sy` (D153).
    pub sy: bool,
    /// The SMP piano chip (`live_smp`, OQ41): the SY model with its own FIFO and ring tap.
    pub smp: bool,
    /// An FX chip core: [`FxDrive`] runs before every pass (peer counter, ping selector).
    pub fx: Option<FxCore>,
}

/// VERIFIED: the `--pno` preset of `sharc-sys` (`pno-full-pass.md`): entry `0x121007`, poll loop
/// `0x121091`, mailbox `0xB00E1`, board gates. Gate words named against CCES 2.12.1
/// `ADSP_21571.h` in `docs/research/dsp-boot-gate-registers.md`: `0x3108D008` = `CGU0_STAT` 5
/// (`PLLEN | PLOCK`, the value the firmware compares with), `0x3108C06C` = `RCU0_MSG` `0x400`
/// (`C2IDLE`), `0x3108C00C` = `RCU0_CRSTAT` 4 (`CR2`); `0x28AC0380` is Core 2's `DM(0xB00E0)` seen
/// through the SHARC1 L1 window `0x28800000` (CCES `address_translation.h`; VERIFIED alias, the
/// value 1 stands in for the peer's store, ASSUMED).
pub fn pno_preset() -> Preset {
    Preset {
        entry: 0x12_1007,
        idle_pc: 0x12_1091,
        trigger: 0xB_00E1,
        boot: 3_000_000,
        irq: Some((15, 1)),
        ping_pong: Some(PNO_PING_PONG),
        devs: vec![
            (0x28ac_0380, 1),
            (0x3108_d008, 5),
            (0x3108_c06c, 0x400),
            (0x3108_c00c, 4),
        ],
        flag1: true,
        sy: false,
        smp: false,
        fx: None,
    }
}

/// The organ-program start-up, shared with `sharc-sys` (its defaults are built from this value, so
/// the two cannot drift). VERIFIED: ORG core 2 runs 16,575 idle passes under it (`org-system-run.md`,
/// `synth-e2e-oracle-vs-native.md`): entry `0x125C88`, poll loop `0x125DDF`, mailbox `0xB00E2`,
/// boot 100,000 instructions, gates `0x282C0380 = 1` and `0x3108D008 = 5`. EMPIRICAL: PNO core 2
/// has the same loader entry `0x125C88` and idles every pass under it (`pno-jit-arm-profile.md`
/// s5, `arm-dsp-live-link-synth.md`: 2,441 of 2,441 passes); that it is the same program is
/// inferred from the entry and the block sizes (`dsp-image-hunt.md` s5.17).
pub fn org_preset() -> Preset {
    Preset {
        entry: 0x12_5C88,
        idle_pc: 0x12_5DDF,
        trigger: 0xB_00E2,
        boot: 100_000,
        irq: None,
        ping_pong: None,
        devs: vec![(0x282c_0380, 1), (0x3108_d008, 5)],
        flag1: false,
        sy: false,
        smp: false,
        fx: None,
    }
}

/// ORG core 1: the organ program of [`org_preset`] under the Core1 board gates (those of
/// [`pno_preset`]), with its own mailbox and poll loop. VERIFIED: `docs/research/org-dsp-map.md`
/// s2 (`sharc-org core1_sram.bin --flag 1=1 --boot 3000000 --trigger 0xB00E1 --idle-pc 0x125DF3`,
/// 4,264 to 4,265 steps per pass, back in the poll loop) and the firmware-gated test
/// `org1_preset_returns_to_its_poll_loop_on_a_real_image` (20 of 20 passes idle, 4,265 steps,
/// recorded in `docs/research/lle4-live-audio.md`).
/// Under [`org_preset`] this core never returns to a poll loop: it spins on the Core1 gate word
/// `DM(0x3108C06C)` (732,904 reads in 2,000,000 steps) because that gate is missing there. VERIFIED
/// (`docs/research/dsp-boot-gate-registers.md`): that word is `RCU0_MSG` and the tested bit is 10,
/// `C2IDLE`, which Core 2 raises on the real chip when its start-up is done.
/// EMPIRICAL: a pass is started through the mailbox like Core2; `--irq 15:1` (the P4I receive
/// interrupt of Core1) runs 4,276 steps and is also idle, the difference is the interrupt
/// service, not a different pass.
pub fn org1_preset() -> Preset {
    Preset {
        entry: 0x12_5C88,
        idle_pc: 0x12_5DF3,
        trigger: 0xB_00E1,
        boot: 3_000_000,
        irq: None,
        ping_pong: None,
        devs: vec![
            (0x28ac_0380, 1),
            (0x3108_d008, 5),
            (0x3108_c06c, 0x400),
            (0x3108_c00c, 4),
        ],
        flag1: true,
        sy: false,
        smp: false,
        fx: None,
    }
}

/// The SY1SY2 start-up of the `sharc-ref` scenarios (`sy_isr_refill.scn`): `warmup 0x1c0b2d
/// 100000 flag12=1`. VERIFIED: the image reaches its idle loop and runs 400 audio interrupts
/// under it (`sy-smp-audio.md` s2); it has no poll loop, so `idle_pc` and `trigger` are unused.
pub fn sy_preset() -> Preset {
    Preset {
        entry: 0x1C_0B2D,
        idle_pc: 0,
        trigger: 0,
        boot: 100_000,
        irq: None,
        ping_pong: None,
        devs: vec![],
        flag1: false,
        sy: true,
        smp: false,
        fx: None,
    }
}

/// The SMP start-up of the `smp_voice_ref` scenarios (`warmup 0x1c11e0 100000 flag12=1`,
/// `poke 0x5201 0x40`, `fifo 0x92196`), VERIFIED against the oracle runs of `smp-voice.md` s5.
/// ASSUMED: the ARM-driven image needs nothing more than the scenarios gave it.
pub fn smp_preset() -> Preset {
    Preset {
        entry: super::live_smp::ENTRY,
        sy: true,
        smp: true,
        ..sy_preset()
    }
}

/// Preset of one FX core from its descriptor (entry, poll loop, mailbox, gates, FLAG1, receive
/// interrupt), the values `sharc-fxlive` boots with (`fx-oracle-live.md` s2, VERIFIED from the
/// listings). The boot length is the `sharc-fxlive` default; ASSUMED enough for both cores.
fn fx_preset(fx: FxCore) -> Preset {
    Preset {
        entry: fx.entry,
        idle_pc: fx.idle_pc,
        trigger: fx.trigger,
        boot: 3_000_000,
        irq: fx.irq,
        ping_pong: None,
        devs: fx.devs.to_vec(),
        flag1: fx.flag1,
        sy: false,
        smp: false,
        fx: Some(fx),
    }
}

/// FX Core1 start-up (`--irq P4I:0x41`, FLAG1, `FX1.devs`).
pub fn fx1_preset() -> Preset {
    fx_preset(FX1)
}

/// FX Core2 start-up (mailbox `0xC02C2`, Core1 hand-over counter played by the drive).
pub fn fx2_preset() -> Preset {
    fx_preset(FX2)
}

/// Preset by its `sharc-live` flag name (`pno`, `org`).
pub fn preset_named(name: &str) -> Option<Preset> {
    match name {
        "pno" => Some(pno_preset()),
        "org" => Some(org_preset()),
        "org1" => Some(org1_preset()),
        "sy" => Some(sy_preset()),
        "smp" => Some(smp_preset()),
        "fx1" => Some(fx1_preset()),
        "fx2" => Some(fx2_preset()),
        _ => None,
    }
}

/// Boots `data` with `preset` (peripheral models attached first, as `sharc-sys` does).
pub fn boot_core(data: &[u8], preset: &Preset, periph: &PeriphOpts) -> Result<Core, String> {
    let mut core = Core::new(data);
    // ADSP-2148x: the SRU registers start at their hardware reset routing (VERIFIED: `docs/research/sharc-sru-model.md` s4).
    // Seeded before `attach`, so a census does not count it as firmware writes.
    if preset.sy {
        core.seed_sru_reset();
    }
    periph.attach(&mut core);
    core.pc = preset.entry;
    if preset.flag1 {
        core.set_flag_input(1, true);
    }
    if preset.sy {
        core.set_flag_input(12, true);
    }
    if preset.smp {
        // IOP register, plain memory in the model (`sharc-ref` `poke 0x5201 0x40`).
        let _ = core.dm_write(super::live_smp::STATUS_ADDR, super::live_smp::STATUS_VALUE);
    }
    for &(a, v) in &preset.devs {
        core.preset_device(a, v);
    }
    match run_steps(&mut core, preset.boot) {
        Some(f) => Err(format!("boot faulted: {}", fault_text(&f))),
        None => Ok(core),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pno_preset_matches_the_sharc_sys_constants() {
        let p = pno_preset();
        assert_eq!(
            (p.entry, p.idle_pc, p.trigger),
            (0x12_1007, 0x12_1091, 0xB_00E1)
        );
        assert_eq!(p.irq, Some((15, 1)));
        assert_eq!(p.devs.len(), 4);
    }

    #[test]
    fn org_preset_matches_the_sharc_sys_defaults() {
        let p = org_preset();
        assert_eq!(
            (p.entry, p.idle_pc, p.trigger, p.boot),
            (0x12_5C88, 0x12_5DDF, 0xB_00E2, 100_000)
        );
        assert!(p.irq.is_none() && p.ping_pong.is_none() && !p.flag1);
        assert_eq!(p.devs, vec![(0x282c_0380, 1), (0x3108_d008, 5)]);
    }

    #[test]
    fn org1_preset_has_its_own_mailbox_and_the_core1_gates() {
        let (p, c2) = (org1_preset(), org_preset());
        assert_eq!(
            (p.entry, p.idle_pc, p.trigger),
            (0x12_5C88, 0x12_5DF3, 0xB_00E1)
        );
        assert_eq!(p.entry, c2.entry, "same program as Core2");
        assert_ne!((p.idle_pc, p.trigger), (c2.idle_pc, c2.trigger));
        assert!(p.flag1 && p.irq.is_none() && p.boot == 3_000_000);
        assert!(
            p.devs.contains(&(0x3108_c06c, 0x400)),
            "the gate Core2 does not need"
        );
        assert_eq!(preset_named("org1").unwrap().trigger, 0xB_00E1);
    }

    /// Needs the local ORG core 1 image: `NS4_LLE_DIR/ORG/core1_sram.bin` (never committed).
    #[test]
    fn org1_preset_returns_to_its_poll_loop_on_a_real_image() {
        use super::super::pass::{run_pass, PassConfig, PassEnd};
        let Ok(dir) = std::env::var("NS4_LLE_DIR") else {
            eprintln!("SKIPPED: NS4_LLE_DIR not set (ORG core 1 image)");
            return;
        };
        let Ok(data) = std::fs::read(std::path::Path::new(&dir).join("ORG/core1_sram.bin")) else {
            eprintln!("SKIPPED: {dir}/ORG/core1_sram.bin missing");
            return;
        };
        let p = org1_preset();
        let periph = PeriphOpts {
            epdma: true,
            ..PeriphOpts::default()
        };
        let mut core = boot_core(&data, &p, &periph).unwrap();
        let cfg = PassConfig {
            trigger: p.trigger,
            idle_pc: p.idle_pc,
            max_steps: 200_000,
            irq: p.irq,
        };
        for n in 0..20 {
            let r = run_pass(&mut core, &cfg);
            assert_eq!(r.end, PassEnd::Idle, "pass {n}");
            assert!(
                (4_200..4_400).contains(&r.steps),
                "pass {n}: {} steps",
                r.steps
            );
        }
        // the same image under the `org` preset never gets there: the Core1 gate is missing
        let o = org_preset();
        let mut c = boot_core(&data, &o, &periph).unwrap();
        let cfg = PassConfig {
            trigger: o.trigger,
            idle_pc: o.idle_pc,
            max_steps: 20_000,
            irq: None,
        };
        assert_ne!(run_pass(&mut c, &cfg).end, PassEnd::Idle);
    }

    #[test]
    fn the_sy_and_smp_presets_boot_with_the_sru_reset_routing_and_the_census_does_not_count_it() {
        let image = vec![0u8; 0x24_0000 + 16];
        let census = PeriphOpts {
            census: true,
            ..PeriphOpts::default()
        };
        let mut sy_core = boot_core(&image, &sy_preset(), &census).unwrap();
        assert_eq!(
            sy_core.dm_read(0x2430),
            Ok(0x2526_30C2),
            "SRU_CLK0 reset value"
        );
        assert_eq!(
            sy_core.dm_read(0x1C00),
            Ok(0x0002_1462),
            "SRU2_INPUT0 reset value"
        );
        assert!(sy_core.access_log().unwrap().sru_writes().is_empty());
        let mut smp_core = boot_core(&image, &smp_preset(), &PeriphOpts::default()).unwrap();
        assert_eq!(
            smp_core.dm_read(0x2478),
            Ok(0x0E24_82CA),
            "SRU_PBEN0 reset value"
        );
        // the ORG and PNO chips are ADSP-2157x: the same addresses are not SRU registers there
        let mut org = boot_core(&image, &org_preset(), &PeriphOpts::default()).unwrap();
        assert_eq!(org.dm_read(0x2430), Ok(0));
    }

    #[test]
    fn presets_are_selected_by_name() {
        assert_eq!(preset_named("org").unwrap().entry, 0x12_5C88);
        assert_eq!(preset_named("pno").unwrap().entry, 0x12_1007);
        assert!(preset_named("sy").unwrap().sy && !preset_named("org").unwrap().sy);
        let smp = preset_named("smp").unwrap();
        assert!(smp.sy && smp.smp && smp.entry == 0x1C_11E0);
        assert!(!preset_named("sy").unwrap().smp);
        assert!(preset_named("nope").is_none());
        let (f1, f2) = (preset_named("fx1").unwrap(), preset_named("fx2").unwrap());
        assert_eq!(
            (f1.entry, f1.idle_pc, f1.trigger),
            (0x12_11E3, 0x12_128B, 0xC_02C1)
        );
        assert_eq!(
            (f2.idle_pc, f2.trigger, f2.irq),
            (0x12_125B, 0xC_02C2, None)
        );
        assert!(f1.flag1 && f1.irq == Some((15, 0x41)) && !f2.flag1);
        assert!(f2.fx.unwrap().peer && !f1.fx.unwrap().peer);
        assert!(preset_named("org").unwrap().fx.is_none());
    }
}
