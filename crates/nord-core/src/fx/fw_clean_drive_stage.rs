//! `FirmwareFx::clean_drive` in the layer chain: the block buffers and rate converter around
//! [`FwCleanDrive`] and the condition under which it replaces the engine's `tanh` drive.

use super::fw_clean_drive::FwCleanDrive;
use super::*;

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

    fn process_frame(&mut self, target: f32, frame: [f32; 2]) -> [f32; 2] {
        let block = &mut self.block;
        match &mut self.rate {
            Some(rm) => rm.process_frame(frame, |f| block.process_frame(target, f)),
            None => block.process_frame(target, frame),
        }
    }
}

impl LayerFxChain {
    /// Whether the firmware drive replaces the engine drive: the switch is on, the amp is off,
    /// `LP24` or `HP24` (the amp models run their own stage) and the drive is up. At drive 0 the
    /// routine is the identity, so leaving it out changes only the latency.
    pub(super) fn clean_drive_active(&self) -> bool {
        self.firmware_fx.clean_drive
            && self.drive_amount > 0.001
            && matches!(
                self.amp_cabinet,
                AmpCabinet::Off | AmpCabinet::LpFilter | AmpCabinet::HpFilter
            )
    }

    /// One host frame through the firmware drive; call only while [`Self::clean_drive_active`].
    /// It follows the Amp EQ, as in the firmware's module order.
    pub(super) fn process_clean_drive(&mut self, x: [f32; 2]) -> [f32; 2] {
        let frames = self.mod1_unit_frames;
        let matched = self.fw_rate_match.is_some();
        if self
            .fw_clean_drive
            .as_ref()
            .is_some_and(|st| st.block.frames != frames || st.rate.is_some() != matched)
        {
            self.fw_clean_drive = None;
        }
        let stage = self.fw_clean_drive.get_or_insert_with(|| {
            // a fresh converter on the same shared kernel tables: no allocation or lock
            FwCleanDriveStage::new(frames, self.fw_rate_match.as_ref().map(|rm| rm.fresh()))
        });
        let target = fw_map::unit_to_ui(self.drive_amount.clamp(0.0, 1.0)) / 127.0;
        stage.process_frame(target, x)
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
            bare.process_block(fw_map::unit_to_ui(0.5) / 127.0, block);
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
    fn lp24_keeps_its_filter_and_gets_the_firmware_drive() {
        let (mut on, mut off) = (
            chain(true, AmpCabinet::LpFilter, 0.8),
            chain(false, AmpCabinet::LpFilter, 0.8),
        );
        assert_ne!(run(&mut on, 512), run(&mut off, 512));
        assert!(on.fw_clean_drive.is_some() && off.fw_clean_drive.is_none());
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
}
