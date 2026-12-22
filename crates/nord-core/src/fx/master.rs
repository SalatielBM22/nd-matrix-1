//! Master bus: optional firmware IIR and compressor, then the DAC reconstruction stage.

use super::fw_params::{compressor_for_amount, set_compressor_amount};
use super::{fw_stage, master_iir, FwCompressor};

/// VERIFIED: the clip constant of the firmware DAC loop, 0.999 (`0x3F7FBE77`), in DAC fraction
/// (`master-stage-clamp.md` s1). ASSUMED: the engine unit is the DAC fraction (D338).
pub const FIRMWARE_CLIP: f32 = f32::from_bits(0x3F7F_BE77);

/// Global Master Compressor and Burr-Brown `PCM1791A` + JRC `NJM4580M` output reconstruction stage.
#[derive(Debug, Clone, Copy)]
pub struct MasterBus {
    pub compressor_amount: f32,
    /// Run the summed bus through the firmware 2x interpolation filter (`master_iir`) after the
    /// compressor. Default `false`.
    pub master_iir_enabled: bool,
    /// The firmware's end of the output path (D1081, `--firmware-master-stage`): the interpolation
    /// filter, no engine compressor, no DAC one-pole, hard clip at [`FIRMWARE_CLIP`]. Default
    /// `false`. VERIFIED that the decoded firmware has no gain computer between the bus sum and the
    /// DAC (`docs/research/master-stage-clamp.md` s6).
    pub firmware_output: bool,
    /// `--firmware-master-compressor` (D1081): `compressor_amount` drives the firmware gain
    /// computer with the row words, following later changes. Default `false`. The routine and its
    /// words are VERIFIED; a compressor on the master bus is the engine's own control (ASSUMED).
    firmware_amount: Option<f32>,
    iir: master_iir::MasterIir,
    /// Opt-in firmware compressor gain computer (`fw_compressor`), 4-frame latency; replaces the
    /// peak-envelope compressor while set. Default `None`.
    fw_compressor: Option<fw_stage::FwCompressorStage>,
    env: f32,
    recon_lp_l: f32,
    recon_lp_r: f32,
    /// Frames whose summed bus exceeded plus or minus 1.0 before the hard clamp below (a counter
    /// only: the output is unchanged). The GUI meter reports it, because the clamp sits before
    /// the output meter and its over-0-dBFS count cannot see it.
    pub clamped_frames: u64,
}

impl Default for MasterBus {
    fn default() -> Self {
        Self {
            compressor_amount: 0.25,
            master_iir_enabled: false,
            firmware_output: false,
            firmware_amount: None,
            iir: master_iir::MasterIir::new(),
            fw_compressor: None,
            env: 0.0,
            recon_lp_l: 0.0,
            recon_lp_r: 0.0,
            clamped_frames: 0,
        }
    }
}

impl MasterBus {
    /// Replaces the peak-envelope compressor by the firmware gain computer (`None` restores it).
    ///
    /// Adds a latency of 4 frames and restarts the stage. The compressor context is ASSUMED apart
    /// from the algorithm (VERIFIED, see `fw_compressor`); `compressor_amount` is not used.
    pub fn set_fw_compressor(&mut self, comp: Option<FwCompressor>) {
        self.fw_compressor = comp.map(fw_stage::FwCompressorStage::new);
    }

    /// Switches to the firmware compressor with the `kCmpAmt` words for `compressor_amount`
    /// (`0..=1`, the preset field `raw7 / 127`): threshold `-36 v / 127`, makeup
    /// `1 + 5.72 (v / 127)^2`, captured attack and release pairs (`fw_map`, `fw_params`).
    /// Restarts the stage, latency 4 frames. Roles EMPIRICAL, slope ASSUMED.
    pub fn use_fw_compressor_amount(&mut self) {
        let ui = super::fw_map::unit_to_ui(self.compressor_amount);
        self.set_fw_compressor(Some(compressor_for_amount(ui)));
    }

    /// [`Self::use_fw_compressor_amount`] with the firmware row's gain-law words
    /// ([`super::fw_params::compressor_for_amount_row`], D187, default).
    pub fn use_fw_compressor_amount_row(&mut self) {
        let ui = super::fw_map::unit_to_ui(self.compressor_amount);
        self.set_fw_compressor(Some(super::fw_params::compressor_for_amount_row(ui)));
    }

    /// Turns the firmware master compressor on or off (`--firmware-master-compressor`).
    pub fn set_firmware_compressor_follow(&mut self, on: bool) {
        if !on {
            if self.firmware_amount.take().is_some() {
                self.fw_compressor = None;
            }
            return;
        }
        self.use_fw_compressor_amount_row();
        self.firmware_amount = Some(self.compressor_amount);
    }

    /// Processes the summed 7-layer stereo signal through the Master Compressor and DAC stage.
    pub fn process_frame(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let [l, r] = self.compress(frame);
        let [l, r] = if self.master_iir_enabled || self.firmware_output {
            self.iir.process_frame([l, r])
        } else {
            [l, r]
        };
        if self.firmware_output {
            self.clamped_frames += u64::from(l.abs() > FIRMWARE_CLIP || r.abs() > FIRMWARE_CLIP);
            return [l, r].map(|x| Self::hard_clip(x).clamp(-FIRMWARE_CLIP, FIRMWARE_CLIP));
        }
        self.clamp_and_reconstruct(l, r)
    }

    /// The compressor stage: the firmware gain computer when set, else the engine's peak
    /// compressor, which the firmware output path does not have.
    #[inline]
    fn compress(&mut self, [l, r]: [f32; 2]) -> [f32; 2] {
        if let Some(stage) = &mut self.fw_compressor {
            // a knob move glides through the stage's own smoother, as on the DSP
            if self
                .firmware_amount
                .is_some_and(|a| a != self.compressor_amount)
            {
                self.firmware_amount = Some(self.compressor_amount);
                let ui = super::fw_map::unit_to_ui(self.compressor_amount);
                set_compressor_amount(stage.compressor_mut(), ui, false);
            }
            return stage.process_frame([l, r]);
        }
        if self.firmware_output {
            return [l, r];
        }
        let peak = l.abs().max(r.abs());
        self.env = 0.99 * self.env + 0.01 * peak;

        let amt = self.compressor_amount.clamp(0.0, 1.0);
        let gain = if self.env > 0.5 {
            1.0 / (1.0 + amt * (self.env - 0.5) * 2.0)
        } else {
            1.0 + 0.15 * amt
        };
        [l * gain, r * gain]
    }

    /// The master bus hard clamp at plus or minus 1.0 (counted), then the DAC stage.
    #[inline]
    fn clamp_and_reconstruct(&mut self, l: f32, r: f32) -> [f32; 2] {
        self.clamped_frames += u64::from(l.abs() > 1.0 || r.abs() > 1.0);
        self.reconstruct([l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0)])
    }

    /// The Sub pairs' clip: [`Self::hard_clip`], at [`FIRMWARE_CLIP`] under the firmware output.
    #[inline]
    pub fn sub_clip(&self, x: f32) -> f32 {
        let limit = if self.firmware_output {
            FIRMWARE_CLIP
        } else {
            1.0
        };
        Self::hard_clip(x).clamp(-limit, limit)
    }

    /// Hard clip of the Sub pairs (outputs 3-4) at plus or minus 1.0, like the Main pair.
    ///
    /// VERIFIED: the firmware master stage (FX core 1 `0x12284C`) multiplies and `CLIP`s all eight
    /// output words `0xC04D8..0xC04E6` (four stereo pairs) and the DAC loop (`0x121321`, `LCNTR = 4`)
    /// clips all four pairs at 0.999, checked on the v1.68 image by `sharc-disasm` and
    /// `tools/fx_input_path.py dac --level 4.0` (`0x7FDF3B80`), see `docs/research/master-stage-clamp.md`.
    /// The constant 1.0 against 0.999 and the position of the trim are ASSUMED (D338).
    #[inline]
    pub fn hard_clip(x: f32) -> f32 {
        // The firmware FX input maps NaN and Inf to 0 before the master stage (D39).
        if x.is_finite() {
            x.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    }

    /// Post-DAC Burr-Brown PCM1791A + NJM4580M stage:
    /// The hardware PCM1791A features a flat passband within +/-0.002 dB up to 21.8 kHz.
    /// A gentle 0.985 alpha preserves crisp treble (<0.15 dB roll-off at 20 kHz) without in-band damping.
    #[inline]
    fn reconstruct(&mut self, [cl, cr]: [f32; 2]) -> [f32; 2] {
        self.recon_lp_l += 0.985 * (cl - self.recon_lp_l);
        self.recon_lp_r += 0.985 * (cr - self.recon_lp_r);
        [self.recon_lp_l, self.recon_lp_r]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_clip_limits_to_full_scale_and_passes_the_rest() {
        assert_eq!(MasterBus::hard_clip(3.0), 1.0);
        assert_eq!(MasterBus::hard_clip(-2.5), -1.0);
        assert_eq!(MasterBus::hard_clip(0.25), 0.25);
        assert_eq!(MasterBus::hard_clip(f32::NAN), 0.0);
        assert_eq!(MasterBus::hard_clip(f32::INFINITY), 0.0);
    }

    fn drive(bus: &mut MasterBus) -> Vec<[f32; 2]> {
        (0..64)
            .map(|n| {
                let x = (n as f32 * 0.07).sin() * 0.4;
                bus.process_frame([x, -x])
            })
            .collect()
    }

    #[test]
    fn frames_over_full_scale_are_clamped_and_counted_without_changing_the_output() {
        let mut bus = MasterBus::default();
        let quiet = bus.process_frame([0.2, -0.2]);
        assert_eq!(bus.clamped_frames, 0);
        assert!(quiet[0].abs() < 1.0);
        // A sustained +3.0 / -2.0 bus: every frame is clamped (and counted), the output stays inside.
        let mut peak = 0.0f32;
        for _ in 0..200 {
            let [l, r] = bus.process_frame([3.0, -2.0]);
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert_eq!(bus.clamped_frames, 200);
        assert!(peak <= 1.0 && peak > 0.9, "{peak}");
        // Fw compressor path counts too.
        let mut fw = MasterBus::default();
        fw.set_fw_compressor(Some(FwCompressor::new()));
        for _ in 0..64 {
            fw.process_frame([5.0, 5.0]);
        }
        assert!(fw.clamped_frames > 0);
    }

    #[test]
    fn default_master_bus_passes_finite_audio() {
        let mut bus = MasterBus::default();
        for n in 0..512 {
            let x = (n as f32 * 0.03).sin() * 0.5;
            let [l, r] = bus.process_frame([x, x]);
            assert!(l.is_finite() && r.is_finite());
        }
    }

    #[test]
    fn firmware_compressor_is_opt_in_delays_four_frames_and_none_restores_the_default() {
        let mut plain = MasterBus::default();
        let reference = drive(&mut plain);
        let mut toggled = MasterBus::default();
        toggled.set_fw_compressor(Some(FwCompressor::new()));
        toggled.set_fw_compressor(None);
        assert_eq!(
            drive(&mut toggled),
            reference,
            "None restores the default path"
        );
        let mut fw = MasterBus::default();
        fw.set_fw_compressor(Some(FwCompressor::new()));
        let out = drive(&mut fw);
        assert!(out.iter().all(|f| f[0].is_finite() && f[1].is_finite()));
        assert!(
            out[..4].iter().all(|f| f[0].abs() < 1e-3),
            "first block is silent"
        );
        assert!(
            out[20][0].abs() > 0.01,
            "audio passes after the first block"
        );
    }

    #[test]
    fn amount_wiring_is_finite_silent_for_silence_and_stable_at_full_scale() {
        for amount in [0.0, 0.25, 0.75, 1.0] {
            let mut bus = MasterBus {
                compressor_amount: amount,
                ..MasterBus::default()
            };
            bus.use_fw_compressor_amount();
            for _ in 0..2000 {
                let [l, r] = bus.process_frame([0.0, 0.0]);
                assert!(l == 0.0 && r == 0.0, "silence in, silence out");
            }
            for n in 0..48_000 {
                let x = (n as f32 * 0.05).sin() * if n % 9000 < 4500 { 1.0 } else { 0.01 };
                let [l, r] = bus.process_frame([x, -x]);
                assert!(l.is_finite() && r.is_finite() && l.abs() <= 1.0 && r.abs() <= 1.0);
                assert!(l == 0.0 || l.abs() > 1e-30, "no denormals at {n}");
            }
        }
    }

    #[test]
    fn amount_zero_is_transparent_apart_from_the_block_delay_and_dac_filter() {
        let mut bus = MasterBus {
            compressor_amount: 0.0,
            ..MasterBus::default()
        };
        bus.use_fw_compressor_amount();
        let out = drive(&mut bus);
        let mut plain = MasterBus {
            compressor_amount: 0.0,
            ..MasterBus::default()
        };
        let reference = drive(&mut plain);
        for (n, (got, want)) in out[8..60].iter().zip(&reference[4..56]).enumerate() {
            assert!(
                (got[0] - want[0]).abs() < 2e-3,
                "frame {}: {} vs {}",
                n + 8,
                got[0],
                want[0]
            );
        }
    }

    fn sine(bus: &mut MasterBus, level: f32) -> Vec<[f32; 2]> {
        (0..4000)
            .map(|n| {
                let x = (n as f32 * 0.07).sin() * level;
                bus.process_frame([x, -x])
            })
            .collect()
    }

    fn peak(out: &[[f32; 2]]) -> f32 {
        out[2000..].iter().fold(0.0, |m, f| m.max(f[0].abs()))
    }

    #[test]
    fn firmware_output_has_no_engine_compressor_and_clips_at_0999() {
        let mut fw = MasterBus {
            compressor_amount: 1.0,
            firmware_output: true,
            ..MasterBus::default()
        };
        let mut plain = MasterBus {
            compressor_amount: 1.0,
            ..MasterBus::default()
        };
        // below the knee the default lifts by 1.15, the firmware path is unity
        assert!((peak(&sine(&mut fw, 0.4)) - 0.4).abs() < 0.004);
        assert!(peak(&sine(&mut plain, 0.4)) > 0.45);
        assert_eq!(peak(&sine(&mut fw, 3.0)), FIRMWARE_CLIP);
        assert!(fw.clamped_frames > 0);
        assert_eq!(fw.sub_clip(3.0), FIRMWARE_CLIP);
        assert_eq!(MasterBus::default().sub_clip(3.0), 1.0);
        assert_eq!(fw.sub_clip(f32::NAN), 0.0);
    }

    #[test]
    fn firmware_compressor_follows_the_amount_and_off_restores_the_default() {
        let mut bus = MasterBus {
            compressor_amount: 0.0,
            ..MasterBus::default()
        };
        bus.set_firmware_compressor_follow(true);
        let open = peak(&sine(&mut bus, 0.5));
        bus.compressor_amount = 1.0;
        sine(&mut bus, 0.5);
        let shut = peak(&sine(&mut bus, 0.5));
        assert!(shut < 0.8 * open, "{shut} vs {open}");
        bus.set_firmware_compressor_follow(false);
        let mut plain = MasterBus {
            compressor_amount: 1.0,
            ..MasterBus::default()
        };
        assert!((peak(&sine(&mut bus, 0.3)) - peak(&sine(&mut plain, 0.3))).abs() < 1e-3);
    }
}
