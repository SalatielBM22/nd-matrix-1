//! The audio clock of the Nord Stage 4 DSP chips: derived values and formulas only (D20, D128).
//!
//! Every real-time budget in this crate and in `nord-tools` reads these numbers: the frame rate
//! `F`, the frames per pass, the pass period, the cycles a chip has per frame and the host cycles of
//! one pass. No firmware bytes live here. The evidence and the open items are in
//! `docs/research/audio-clock.md`; `tools/audio_clock.py` recomputes the firmware-derived inputs
//! from the unpacked OS images (`arm`, `pll`, `cgu`, `chain`).
//!
//! | Quantity | Value | Tag |
//! |---|---|---|
//! | `F` | 43,402.34375 Hz = 44,444,000 / 1024 | VERIFIED as the rate the firmware was written for, ASSUMED for the oscillator |
//! | frames per pass | 2 (PNO core 1) | VERIFIED for PNO core 1, ASSUMED for the other chips |
//! | pass period | 46.0805 us exact, 46.08 us quoted | VERIFIED arithmetic, 10 ppm apart |
//! | ADSP-2148x `PLLM` | 18 | VERIFIED (boot kernel of SY1SY2 and SMP) |
//! | ADSP-2148x `PLLD`, `INDIV` | 2, 0 | VERIFIED (`def21489.h` `PMCTL` bit names) |
//! | ADSP-2148x input (`CLKIN`) | 22.222 MHz | ASSUMED (codec ratio) |
//! | ADSP-2157x `MSEL` | 20 | VERIFIED (`CGU0_CTL` store of FX, PNO, ORG) |

/// Master clock the ARM firmware was written for, in Hz.
///
/// VERIFIED: `MASTER_CLOCK_HZ / FRAME_DIVISOR` is the float32 literal `0x47298A58` that the ARM image
/// holds at three pool addresses in OS v1.66 and v1.68 (`python tools/audio_clock.py arm
/// target/fw_unpacked/bank0_CODE.bin`, `docs/research/dsp-frame-rate.md`), with `F / 2` and `2 F`
/// beside it; the FX delay words, SY fade words, Pipe bank, B3 generator and Vox rate word agree
/// to 0.0001 cent. ASSUMED: that the board oscillator runs at this value. No firmware write fixes
/// it and the service manual is not in the repository; an exact `400 / 9 MHz` would give `F` 10 ppm
/// higher (0.017 cent), see [`IDEAL_FRAME_RATE_HZ`].
pub const MASTER_CLOCK_HZ: f64 = 44_444_000.0;

/// Master clock cycles per audio frame, `MASTER_CLOCK_HZ / F`.
///
/// VERIFIED: same literal as [`MASTER_CLOCK_HZ`] (the ARM writes `44.444 MHz / 1024`).
pub const FRAME_DIVISOR: f64 = 1024.0;

/// Audio frame rate of the DSP images in Hz (`MASTER_CLOCK_HZ / FRAME_DIVISOR`).
///
/// VERIFIED to the ARM literal, tag as [`MASTER_CLOCK_HZ`]. Equal to
/// `nord_core::organ::FIRMWARE_FRAME_RATE_HZ` (cross-checked in `nord-tools`).
pub const FRAME_RATE_HZ: f64 = MASTER_CLOCK_HZ / FRAME_DIVISOR;

/// Audio frames one pass of a tone chip (PNO, ORG) computes.
///
/// VERIFIED for PNO core 1: every output set holds pairs of four words `[L0 R0 L1 R1]` and the
/// pass starts from the P4I interrupt (`docs/research/pno-full-pass.md` section 1, `sharc-pass
/// --lane`). ASSUMED for ORG Core2 (it produces no audio in any run) and for the SY and SMP
/// interrupts; the FX cores run 4 frames per pass (`runner::fx_run::FRAMES_PER_PASS`). What would
/// confirm it: a DMA model that raises P4I from the SPORT descriptor of a running chip.
pub const FRAMES_PER_PASS: u32 = 2;

/// Audio time of one pass at the firmware frame rate, in seconds: 46.0805 us (`2 / F`).
pub const PASS_PERIOD_S: f64 = FRAMES_PER_PASS as f64 / FRAME_RATE_HZ;

/// The pass period the docs, benches and gates quote, in seconds: 46.08 us.
///
/// VERIFIED arithmetic: `2 frames * 9,216 cycles / 400 MHz`, the 2148x pass at its grade limit
/// ([`PLL2148X_CCLK_MAX_HZ`]); it is [`PASS_PERIOD_S`] rounded, 10 ppm (0.017 cent) shorter. The
/// host budgets ([`pass_budget_host_cycles`]) keep reading it so that the figures every earlier
/// note quotes (207,360 host cycles at 4.5 GHz) stay the same numbers.
pub const PASS_PERIOD_NOMINAL_S: f64 = FRAMES_PER_PASS as f64 * 9216.0 / PLL2148X_CCLK_MAX_HZ;

/// Audio time of one pass at `frame_rate_hz`, in seconds.
pub const fn pass_period_s(frame_rate_hz: f64) -> f64 {
    FRAMES_PER_PASS as f64 / frame_rate_hz
}

/// Audio time of `frames` frames at the firmware frame rate, in milliseconds.
pub const fn frames_period_ms(frames: u32) -> f64 {
    frames as f64 / FRAME_RATE_HZ * 1e3
}

/// Host cycles of one nominal pass period ([`PASS_PERIOD_NOMINAL_S`]) on a host that runs at
/// `host_hz`, rounded to a cycle. The exact period would add 0.001 %: 2 cycles at 4.5 GHz.
pub const fn pass_budget_host_cycles(host_hz: f64) -> u64 {
    (PASS_PERIOD_NOMINAL_S * host_hz + 0.5) as u64
}

/// ADSP-2148x (SY1SY2, SMP) PLL multiplier the boot kernel programs.
///
/// VERIFIED: the last PMCTL write of the PLL block, `BIT CLR 0x13F; BIT SET 0x8012` in the 4,096
/// cycle lock window, then `0x40212` with the field `PMCTL[5:0] = 18`; the kernel is byte identical
/// in the SY1SY2 and SMP images of OS v1.66 and v1.68 (`python tools/audio_clock.py pll`, six writes
/// listed in `docs/research/audio-clock.md` section 3). The field position is the ADI layout
/// (EE-290: "multiplier value 0 to 64").
pub const PLL2148X_PLLM: u32 = 18;

/// ADSP-2148x PLL divider (2, 4, 8 or 16; 2 at reset).
///
/// VERIFIED: the final PMCTL word `0x40212` has bits 7:6 clear (`PLLD2 = 0`, `PLLD4 = bit 6`,
/// `PLLD8 = bit 7`), bit 8 `INDIV` clear and bit 9 `DIVEN` set (names and values of `def21489.h`
/// in CCES 2.12.1, `docs/research/audio-clock.md` section 3, 2026-11-29). 2 is also the only
/// divider that keeps `fVCO <= 800 MHz` and `fCCLK` at the 400 MHz grade for `PLLM = 18`.
pub const PLL2148X_PLLD: u32 = 2;

/// Highest `fVCO` of the ADSP-21489 400 MHz grade, in Hz.
///
/// VERIFIED against the public datasheet (ADSP-21483/6/7/8/9 Rev. B, March 2013, Table 20 "Clock
/// Input": `fVCO` 200 to 800 MHz for the 400 MHz grade; the 450 MHz grade allows 900 MHz). ASSUMED:
/// the 400 MHz grade for the Stage 4 chips (the Nord Piano 4 board photo reads `ADSP-21489KSWZ-4B`).
pub const PLL2148X_VCO_MAX_HZ: f64 = 800e6;

/// Highest `fCCLK` of the ADSP-21489 `-4` (400 MHz) grade, in Hz (datasheet Table 20, `tCCLK` 2.5 ns).
pub const PLL2148X_CCLK_MAX_HZ: f64 = 400e6;

/// `fVCO = 2 * PLLM * fINPUT` (datasheet Figure 4, EE-290 equation 1).
pub const fn pll2148x_vco_hz(finput_hz: f64, pllm: u32) -> f64 {
    2.0 * pllm as f64 * finput_hz
}

/// `fCCLK = 2 * PLLM * fINPUT / PLLD` (datasheet Figure 4, EE-290 equation 3). Panics unless
/// `plld` is 2, 4, 8 or 16.
pub const fn pll2148x_cclk_hz(finput_hz: f64, pllm: u32, plld: u32) -> f64 {
    assert!(
        plld == 2 || plld == 4 || plld == 8 || plld == 16,
        "ADSP-2148x PLLD is 2, 4, 8 or 16"
    );
    pll2148x_vco_hz(finput_hz, pllm) / plld as f64
}

/// Highest PLL input frequency that keeps `fVCO` inside [`PLL2148X_VCO_MAX_HZ`] for `pllm`.
pub const fn pll2148x_max_finput_hz(pllm: u32) -> f64 {
    PLL2148X_VCO_MAX_HZ / (2.0 * pllm as f64)
}

/// PLL input of the ADSP-2148x chips: `512 F`, the half master clock.
///
/// ASSUMED: `CLKIN = 22.222 MHz`, since `INDIV = 0` is VERIFIED (see [`PLL2148X_PLLD`]) and so
/// `fINPUT = CLKIN`; the 44.444 MHz with `INDIV = 1` alternative is excluded. It is within 10 ppm of the largest input `PLLM = 18` allows
/// (`pll2148x_max_finput_hz(18)` = 22.2222 MHz) and puts the 2148x CCLK on the 400 MHz grade, a
/// natural reason to program a multiplier of 18; a codec clocked at 512 fs would take the same
/// oscillator. No firmware write confirms either statement.
pub const MASTER_HALF_HZ: f64 = FRAME_RATE_HZ * 512.0;

/// ADSP-2148x core clock under the [`MASTER_HALF_HZ`] assumption (399.996 MHz); `PLLM` and `PLLD`
/// are VERIFIED.
pub const CCLK_2148X_HZ: f64 = pll2148x_cclk_hz(MASTER_HALF_HZ, PLL2148X_PLLM, PLL2148X_PLLD);

/// `CGU0_CTL.MSEL` of the ADSP-2157x chips (FX, PNO, ORG; both cores).
///
/// VERIFIED: the `BIT SET USTAT1 0x1400; DM(0x3108D000) = USTAT1` pair in all six core images of
/// OS v1.66 and v1.68 (`python tools/audio_clock.py cgu`); field `CTL[14:8]` with `DF = 0` is
/// VERIFIED against `BITP_CGU_CTL_MSEL` and `BITM_CGU_CTL_MSEL` (`0x7F00`) of CCES 2.12.1
/// `ADSP_21571.h` by `python tools/check_cces_blocks.py` (`docs/research/cces-block-header-check.md`).
/// `CSEL = 1` (so `CCLK = VCO`) is from `docs/research/audio-clock.md`, not re-derived.
pub const CGU_MSEL_2157X: u32 = 20;

/// ADSP-2157x core clock if its `CLKIN` is [`MASTER_HALF_HZ`] (444.44 MHz, 10,240 cycles per frame).
///
/// ASSUMED: the shared 22.222 MHz input. The chip's own `CLKIN` is not read anywhere in the
/// firmware; any `CLKIN` would scale this and the cycles per frame with it.
pub const CCLK_2157X_HZ: f64 = CGU_MSEL_2157X as f64 * MASTER_HALF_HZ;

/// Frame rate that an exact 400 MHz ADSP-2148x core clock gives at 9,216 cycles per frame.
///
/// 400 MHz / 9,216 = 43,402.7778 Hz, 10.0 ppm (0.017 cent) above [`FRAME_RATE_HZ`]. Not used by any
/// consumer: it is the size of the unresolved master clock tolerance, far below crystal tolerance.
pub const IDEAL_FRAME_RATE_HZ: f64 = PLL2148X_CCLK_MAX_HZ / 9216.0;

/// Core timer count the PNO, ORG and FX Core1 images load into `TCOUNT` in every pass
/// (`TCOUNT = 0x2400`, `TPERIOD = 0xFFFFFFFF`, `MODE2.TIMEN` set).
///
/// VERIFIED as a firmware value (`sharc-disasm` listing, `docs/research/audio-clock.md` section 5);
/// its role is ASSUMED (nothing reads `TCOUNT`). It equals the 2148x CCLK cycles of one frame
/// ([`cycles_per_frame`] of [`CCLK_2148X_HZ`] = 9,216), not the 2157x ones (10,240).
pub const PASS_TIMER_TCOUNT: u32 = 0x2400;

/// CCLK cycles of one audio frame at `cclk_hz`.
pub const fn cycles_per_frame(cclk_hz: f64) -> f64 {
    cclk_hz / FRAME_RATE_HZ
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_rate_is_the_arm_literal() {
        assert_eq!(FRAME_RATE_HZ, 43_402.343_75);
        assert_eq!(FRAME_RATE_HZ * FRAME_DIVISOR, MASTER_CLOCK_HZ);
        // the ARM holds the float32 `0x47298A58`; the rate is exact in f32
        assert_eq!((FRAME_RATE_HZ as f32).to_bits(), 0x4729_8A58);
        assert_eq!(f64::from(FRAME_RATE_HZ as f32), FRAME_RATE_HZ);
    }

    #[test]
    fn a_pass_is_two_frames_of_46_0805_us_and_the_quoted_46_08_is_the_rounded_value() {
        assert_eq!(FRAMES_PER_PASS, 2);
        assert!(
            (PASS_PERIOD_S * 1e6 - 46.080_46).abs() < 1e-5,
            "{PASS_PERIOD_S}"
        );
        assert!((PASS_PERIOD_NOMINAL_S * 1e6 - 46.08).abs() < 1e-9);
        let ppm = (PASS_PERIOD_S / PASS_PERIOD_NOMINAL_S - 1.0) * 1e6;
        assert!((ppm - 10.0).abs() < 0.01, "{ppm}");
        assert_eq!(pass_period_s(FRAME_RATE_HZ), PASS_PERIOD_S);
        // a different rate rescales the pass, as `sharc-sys --frame-rate` does
        assert!((pass_period_s(48_000.0) * 1e6 - 41.666_667).abs() < 1e-5);
    }

    #[test]
    fn frames_period_is_the_old_hand_written_budget_at_the_right_rate() {
        // 128 frames: 2.949 ms at F, not the 2.667 ms of the 48 kHz constant the benches had
        assert!((frames_period_ms(128) - 2.949_1).abs() < 1e-3);
        assert!((frames_period_ms(2) - PASS_PERIOD_S * 1e3).abs() < 1e-12);
    }

    #[test]
    fn the_host_budget_is_207_360_cycles_at_4_5_ghz() {
        assert_eq!(pass_budget_host_cycles(4.5e9), 207_360);
        assert_eq!(pass_budget_host_cycles(0.0), 0);
        // the literal the uop cost model carried before it read this module
        assert_eq!((4.608e-5_f64 * 4.5e9).round() as u64, 207_360);
        // the exact period would be two cycles longer
        assert_eq!((PASS_PERIOD_S * 4.5e9).round() as u64, 207_362);
    }

    #[test]
    fn plld_two_and_pllm_eighteen_reach_the_400_mhz_grade_at_the_half_master() {
        let vco = pll2148x_vco_hz(MASTER_HALF_HZ, PLL2148X_PLLM);
        assert!((vco - 799.992e6).abs() < 1.0, "{vco}");
        assert!(vco <= PLL2148X_VCO_MAX_HZ);
        assert!((CCLK_2148X_HZ - 399.996e6).abs() < 1.0, "{CCLK_2148X_HZ}");
        const { assert!(CCLK_2148X_HZ <= PLL2148X_CCLK_MAX_HZ) };
        assert_eq!(cycles_per_frame(CCLK_2148X_HZ), 9216.0);
        // the half master is within 10 ppm of the largest input PLLM = 18 allows
        let limit = pll2148x_max_finput_hz(PLL2148X_PLLM);
        assert!((limit - 22.222_222e6).abs() < 1.0);
        assert!((limit / MASTER_HALF_HZ - 1.0 - 1.0e-5).abs() < 1e-8);
    }

    #[test]
    fn other_dividers_or_a_full_master_break_a_limit() {
        // 44.444 MHz straight into the PLL (INDIV = 0) is twice the VCO limit
        assert!(pll2148x_vco_hz(MASTER_CLOCK_HZ, PLL2148X_PLLM) > 2.0 * PLL2148X_VCO_MAX_HZ - 1e6);
        // a divider of 4 or more gives at most half the CCLK the 400 MHz grade offers
        for plld in [4, 8, 16] {
            let c = pll2148x_cclk_hz(MASTER_HALF_HZ, PLL2148X_PLLM, plld);
            assert!(c <= 200e6, "plld {plld}: {c}");
        }
    }

    #[test]
    #[should_panic(expected = "PLLD is 2, 4, 8 or 16")]
    fn an_invalid_divider_panics() {
        let _ = pll2148x_cclk_hz(1e6, 1, 3);
    }

    #[test]
    fn the_2157x_core_has_10240_cycles_per_frame_at_the_half_master() {
        assert_eq!(CGU_MSEL_2157X, 20);
        assert_eq!(cycles_per_frame(CCLK_2157X_HZ), 10_240.0);
        assert!((CCLK_2157X_HZ - 444.44e6).abs() < 1e3);
    }

    #[test]
    fn the_exact_400_mhz_rate_is_ten_ppm_away() {
        let ppm = (IDEAL_FRAME_RATE_HZ / FRAME_RATE_HZ - 1.0) * 1e6;
        assert!((ppm - 10.0).abs() < 0.01, "{ppm}");
        let cent = 1200.0 * (IDEAL_FRAME_RATE_HZ / FRAME_RATE_HZ).log2();
        assert!((cent - 0.0173).abs() < 1e-3, "{cent}");
    }

    #[test]
    fn the_pass_timer_count_is_one_frame_of_the_2148x_core() {
        assert_eq!(
            f64::from(PASS_TIMER_TCOUNT),
            cycles_per_frame(CCLK_2148X_HZ)
        );
        assert_eq!(PASS_TIMER_TCOUNT, 9_216);
    }
}
