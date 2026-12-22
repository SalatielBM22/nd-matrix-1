//! `FirmwareFx::clean_drive` in the layer chain: the block buffers and rate converter around
//! [`FwCleanDrive`] and the condition under which it replaces the engine's `tanh` drive.

use super::fw_clean_drive::FwCleanDrive;
use super::*;

/// Engine samples to the samples the routine gets, and back out by the inverse (it clips, so the
/// scale sets its level). **EMPIRICAL** (D1198, `docs/research/fx-same-input.md`): the oracle's
/// effects-off audio through the native racks of factory programs; with 1.0 the drive left three
/// heavy programs 4.5 to 6.8 dB low, with 0.5 they are within 1.7 dB. Fitted on 18 programs and
/// tied to the census level offset, not read from the firmware.
const INPUT_SCALE: f32 = 0.5;

/// The routine with its frame-by-frame buffers. The block is the unit's frames per call, so the
/// stage adds that many DSP frames of latency, plus the converter's when the rate match is on.
#[derive(Debug, Clone)]
struct Block {
    drive: FwCleanDrive,
    frames: usize,
    input: [[f32; 2]; 4],
    output: [[f32; 2]; 4],
    pos: usize,
}

impl Block {
    fn process_frame(&mut self, target: f32, frame: [f32; 2]) -> [f32; 2] {
        let out = self.output[self.pos];
        self.input[self.pos] = frame;
        self.pos += 1;
        if self.pos == self.frames {
            self.pos = 0;
            self.output = self.input;
            self.drive
                .process_block(target, &mut self.output[..self.frames]);
        }
        out
    }
}

/// One layer's stage. Held inline, so building it on the audio thread does not allocate.
#[derive(Debug, Clone)]
pub(super) struct FwCleanDriveStage {
    block: Block,
    rate: Option<RateMatch>,
}

impl FwCleanDriveStage {
    fn new(frames: usize, rate: Option<RateMatch>) -> Self {
        Self {
            block: Block {
                drive: FwCleanDrive::default(),
                frames: frames.clamp(1, 4),
                input: [[0.0; 2]; 4],
                output: [[0.0; 2]; 4],
                pos: 0,
            },
            rate,
        }
    }

    /// One frame at the caller's rate through the routine.
    pub(super) fn process_frame(&mut self, target: f32, frame: [f32; 2]) -> [f32; 2] {
        let frame = frame.map(|x| x * INPUT_SCALE);
        let block = &mut self.block;
        let out = match &mut self.rate {
            Some(rm) => rm.process_frame(frame, |f| block.process_frame(target, f)),
            None => block.process_frame(target, frame),
        };
        out.map(|x| x / INPUT_SCALE)
    }
}

impl LayerFxChain {
    /// Whether the firmware drive replaces the engine drive: the switch is on, the amp is off,
    /// `LP24` or `HP24` (the amp models run their own stage) and the drive is up. At drive 0 the
    /// routine is the identity, so leaving it out changes only the latency.
    ///
    /// VERIFIED: an organ unit also runs the routine under amp type 7, `To Rotary` (`0x125371`,
    /// ARM harness, `docs/research/fx-clean-drive.md` s1); synth and piano units install the no
    /// drive `0x125142` there.
    pub(super) fn clean_drive_active(&self) -> bool {
        self.firmware_fx.clean_drive
            && self.drive_amount > 0.001
            && match self.amp_cabinet {
                AmpCabinet::Off | AmpCabinet::LpFilter | AmpCabinet::HpFilter => true,
                AmpCabinet::ToRotary => self.organ_unit,
                _ => false,
            }
    }

    /// Builds or updates the stage and returns its target word, or drops it while the drive is not
    /// [`Self::clean_drive_active`]. With `own_rate` it keeps a converter of its own; without, the
    /// caller already runs it once per DSP frame.
    pub(super) fn prepare_clean_drive(&mut self, own_rate: bool) -> Option<f32> {
        if !self.clean_drive_active() {
            self.fw_clean_drive = None;
            return None;
        }
        let frames = self.mod1_unit_frames;
        let own = own_rate && self.fw_rate_match.is_some();
        if self
            .fw_clean_drive
            .as_ref()
            .is_some_and(|st| st.block.frames != frames || st.rate.is_some() != own)
        {
            self.fw_clean_drive = None;
        }
        if self.fw_clean_drive.is_none() {
            // a fresh converter on the same shared kernel tables: no allocation or lock
            let rate = self
                .fw_rate_match
                .as_ref()
                .filter(|_| own)
                .map(|rm| rm.fresh());
            self.fw_clean_drive = Some(FwCleanDriveStage::new(frames, rate));
        }
        Some(fw_map::unit_to_ui(self.drive_amount.clamp(0.0, 1.0)) / 127.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(on: bool, cab: AmpCabinet, drive: f32) -> LayerFxChain {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.reverb_model = ReverbModel::Off;
        fx.amp_cabinet = cab;
        fx.drive_amount = drive;
        fx.firmware_fx = FirmwareFx {
            clean_drive: on,
            ..FirmwareFx::OFF
        };
        fx
    }

    fn run(fx: &mut LayerFxChain, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|k| {
                let x = 0.3 * (k as f32 * 0.13).sin();
                fx.process_amp_eq_comp(x, -x, 1.0 / 48_000.0)
            })
            .collect()
    }

    #[test]
    fn the_chain_runs_the_routine_in_place_of_the_tanh_drive() {
        let mut fx = chain(true, AmpCabinet::Off, 0.5);
        fx.set_fx_rate_match(false);
        fx.mod1_unit_frames = 4;
        let got = run(&mut fx, 64);
        let mut bare = FwCleanDrive::default();
        let mut want: Vec<[f32; 2]> = (0..60)
            .map(|k| {
                let x = 0.3 * (k as f32 * 0.13).sin();
                [x, -x]
            })
            .collect();
        for block in want.chunks_mut(4) {
            let mut scaled: Vec<[f32; 2]> =
                block.iter().map(|f| f.map(|x| x * INPUT_SCALE)).collect();
            bare.process_block(fw_map::unit_to_ui(0.5) / 127.0, &mut scaled);
            for (out, x) in block.iter_mut().zip(scaled) {
                *out = x.map(|x| x / INPUT_SCALE);
            }
        }
        assert!(got[..4].iter().all(|f| *f == [0.0; 2]));
        assert_eq!(got[4..], want[..]);
    }

    #[test]
    fn it_is_off_by_default_at_drive_zero_and_under_an_amp_model() {
        for (cab, drive) in [
            (AmpCabinet::Off, 0.0),
            (AmpCabinet::Twin, 0.7),
            (AmpCabinet::ToRotary, 0.7),
        ] {
            let (mut on, mut off) = (chain(true, cab, drive), chain(false, cab, drive));
            assert_eq!(run(&mut on, 256), run(&mut off, 256), "{cab:?} {drive}");
        }
        assert!(!LayerFxChain::new(48_000.0).firmware_fx.clean_drive);
    }

    #[test]
    fn only_an_organ_unit_drives_under_to_rotary() {
        let organ = |on: bool, bypass: bool| {
            let mut fx = chain(on, AmpCabinet::ToRotary, 0.8);
            fx.organ_unit = true;
            fx.firmware_fx.to_rotary_no_drive = bypass;
            fx
        };
        // the flag gives the organ chain the samples of the same chain with the amp off
        let mut off_amp = chain(true, AmpCabinet::Off, 0.8);
        let got = run(&mut organ(true, false), 512);
        assert_eq!(got, run(&mut off_amp, 512));
        assert_ne!(got, run(&mut organ(false, false), 512));
        // the firmware drive wins over the synth and piano drive bypass
        assert_eq!(got, run(&mut organ(true, true), 512));
    }

    #[test]
    fn lp24_keeps_its_filter_and_gets_the_firmware_drive() {
        let (mut on, mut off) = (
            chain(true, AmpCabinet::LpFilter, 0.8),
            chain(false, AmpCabinet::LpFilter, 0.8),
        );
        assert_ne!(run(&mut on, 512), run(&mut off, 512));
        assert!(on.fw_clean_drive.is_some() && off.fw_clean_drive.is_none());
    }

    #[test]
    fn the_drive_runs_after_the_firmware_eq() {
        // (FX rate match, `eq_comp_rate`): host rate, the drive's own converter, the EQ's.
        for (rate, shared) in [(false, false), (true, false), (true, true)] {
            let with_eq = |drive: bool| {
                let mut fx = chain(drive, AmpCabinet::Off, 0.8);
                fx.set_fx_rate_match(rate);
                fx.firmware_fx.eq = true;
                fx.firmware_fx.eq_comp_rate = shared;
                fx.eq_mid_db = 15.0;
                fx.eq_mid_freq_hz = 1000.0;
                fx.drive_amount = if drive { 0.8 } else { 0.0 };
                fx
            };
            let got = run(&mut with_eq(true), 512);
            // the same EQ with the bare stage behind it, in the converter the mode calls for
            let mut eq_only = with_eq(false);
            let target = fw_map::unit_to_ui(0.8) / 127.0;
            let frames = eq_only.mod1_unit_frames;
            let want: Vec<[f32; 2]> = if shared {
                assert!(eq_only.prepare_fw_eq());
                let mut eq = eq_only.fw_eq.take().unwrap();
                let mut rm = eq_only.fw_rate_match_tone.as_ref().unwrap().fresh();
                let mut drive = FwCleanDriveStage::new(frames, None);
                (0..512)
                    .map(|k| {
                        let x = 0.3 * (k as f32 * 0.13).sin();
                        rm.process_frame([x, -x], |f| {
                            drive.process_frame(target, eq.process_frame(f))
                        })
                    })
                    .collect()
            } else {
                let own = eq_only.fw_rate_match.as_ref().map(|rm| rm.fresh());
                let mut drive = FwCleanDriveStage::new(frames, own);
                run(&mut eq_only, 512)
                    .into_iter()
                    .map(|f| drive.process_frame(target, f))
                    .collect()
            };
            assert_eq!(got, want, "rate {rate}, shared {shared}");
        }
    }

    #[test]
    fn the_stage_follows_the_rate_match_switch_and_the_unit_block() {
        let mut fx = chain(true, AmpCabinet::Off, 0.5);
        run(&mut fx, 8);
        assert!(fx.fw_clean_drive.as_ref().is_some_and(|s| s.rate.is_some()));
        fx.set_fx_rate_match(false);
        fx.mod1_unit_frames = 4;
        run(&mut fx, 8);
        let st = fx.fw_clean_drive.as_ref().unwrap();
        assert!(st.rate.is_none() && st.block.frames == 4);
    }

    #[test]
    fn the_stage_hands_the_routine_half_the_engine_level() {
        let mut stage = FwCleanDriveStage::new(2, None);
        let mut drive = FwCleanDrive::default();
        let mut want = Vec::new();
        let input: Vec<[f32; 2]> = (0..64).map(|i| [(i as f32 * 0.3).sin() * 0.4; 2]).collect();
        for pair in input.chunks(2) {
            let mut block = [pair[0].map(|x| x * 0.5), pair[1].map(|x| x * 0.5)];
            drive.process_block(0.8, &mut block);
            want.extend(block.map(|f| f.map(|x| x * 2.0)));
        }
        let got: Vec<[f32; 2]> = input.iter().map(|&x| stage.process_frame(0.8, x)).collect();
        // one block of latency
        assert_eq!(got[2..], want[..want.len() - 2]);
    }
}
