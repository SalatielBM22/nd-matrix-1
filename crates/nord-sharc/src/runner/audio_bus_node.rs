//! A SHARC core as a node of the [`AudioBus`](super::audio_bus::AudioBus): the pass runs through
//! [`PassJob`] (messages, ping-pong, FX hand-over, engine), the input frames of the bus are written
//! into the core's input block before the pass and the output frames are read after it.
//!
//! Sources need no input slot (the ORG/PNO lane, the SY/SMP ring half or any DM block is read with
//! an [`OutTap`]); the FX cores take their frames at `FxCore::input_base` and put the master
//! words out at `FxCore::out`. Provenance: the FX addresses are VERIFIED from the listings
//! (`fx_run.rs`); that a tone chip's frames land in exactly that block is ASSUMED (the audio DMA
//! destination was never captured), so the wiring is data of the caller, not hard-coded here.
use super::audio_bus::{BusNode, Frame};
use super::audio_bus_voice::VoiceTap;
use super::fx_run::{FxCore, OutLoc};
use super::msg::Msg;
use super::pass_sched::PassJob;
use super::periph_run::OUT_POINTERS;
use crate::core::Core;

/// Bus port that feeds the SMP serial receive frames of FX Core1.
pub const SMP_FX_PORT: u32 = 1;
/// Bus port that feeds synth/layer B frames into FX Core1 (`base + 0x08`, summed into `DM(0xC0460)`,
/// VERIFIED in `FX/core1_sram.bin` `0x121394..0x121694`).
pub const LAYER_B_FX_PORT: u32 = 2;
/// Bus port that feeds synth/layer C frames into FX Core1 (`base + 0x10`, summed into `DM(0xC0468)`,
/// VERIFIED in `FX/core1_sram.bin` `0x121394..0x121694`).
pub const LAYER_C_FX_PORT: u32 = 3;

/// First word of the FX1 SPORT receive block that `SMP_FX_PORT` frames are written to.
///
/// ASSUMED: `DM(0xC0234)` is taken from `piano-receiver-scale.md` s1; no test reads the firmware
/// listing, so it is a document cross-reference. It would become VERIFIED with a test that reads
/// the receive-block address from the local image; a wrong value leaves the SMP input silent.
pub const FX1_SMP_RECEIVE_BASE: u32 = 0xC_0234;

/// Where the frames a pass produced are read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutTap {
    /// `frames` stereo frames `[L0 R0 L1 R1 ..]` at `base`, each word times `sign`.
    Block { base: u32, frames: u32, sign: f32 },
    /// The same behind the pointer held in data word `cell` (FX Core2 `DM(0xC03D7)`).
    Pointer { cell: u32, frames: u32, sign: f32 },
    /// Output pointer set `set` (0..5) pair `pair` (0..2) of the pass buffers `DM(0xB0159 + set)`:
    /// 2 frames per pass (VERIFIED, `pno-full-pass.md` s1).
    Lane { set: u32, pair: u32 },
}

impl OutTap {
    /// The tap of an FX core's master words (4 frames).
    pub fn of_fx(fx: &FxCore) -> Self {
        match fx.out {
            OutLoc::Fixed(base) => Self::Block {
                base,
                frames: 4,
                sign: fx.out_sign,
            },
            OutLoc::Pointer(cell) => Self::Pointer {
                cell,
                frames: 4,
                sign: fx.out_sign,
            },
        }
    }

    /// Reads the frames from `core` (a word that cannot be read is silence).
    pub fn read(&self, core: &mut Core) -> Vec<Frame> {
        let (base, frames, sign) = match *self {
            Self::Block { base, frames, sign } => (base, frames, sign),
            Self::Pointer { cell, frames, sign } => (core.dm_read(cell).unwrap_or(0), frames, sign),
            Self::Lane { set, pair } => (
                core.dm_read(OUT_POINTERS + set)
                    .unwrap_or(0)
                    .wrapping_add(4 * pair),
                2,
                1.0,
            ),
        };
        (0..frames)
            .map(|k| {
                let mut w = |o: u32| {
                    sign * f32::from_bits(core.dm_read(base.wrapping_add(2 * k + o)).unwrap_or(0))
                };
                [w(0), w(1)]
            })
            .collect()
    }
}

/// Writes `frames` as `[L0 R0 L1 R1 ..]` at `base`.
pub fn write_frames(core: &mut Core, base: u32, frames: &[Frame]) {
    for (k, f) in frames.iter().enumerate() {
        let _ = core.dm_write(base + 2 * k as u32, f[0].to_bits());
        let _ = core.dm_write(base + 2 * k as u32 + 1, f[1].to_bits());
    }
}

/// Extra block offsets the FX input frames are copied to (`NS4_LLE_FX_DUP=0x28,0x50`, hex word
/// offsets from the input base; unset or malformed items give none).
///
/// An experiment aid, default off: the harness writes the summed lane to the first of the three
/// FX1 input blocks only (`DM 0xC01BC`, `0xC01E4` = +0x28, `0xC020C` = +0x50); this copies the same
/// frames to the others to see which input a program's gain units pass
/// (`docs/research/lle-fx-stage-install.md`, round 39).
pub fn dup_offsets(spec: Option<&str>) -> Vec<u32> {
    spec.map(|s| {
        s.split(',')
            .filter_map(|i| u32::from_str_radix(i.trim().trim_start_matches("0x"), 16).ok())
            .collect()
    })
    .unwrap_or_default()
}

fn env_dup_offsets() -> &'static [u32] {
    static DUP: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
    DUP.get_or_init(|| dup_offsets(std::env::var("NS4_LLE_FX_DUP").ok().as_deref()))
}

/// Writes four stereo bus frames into the two 10-word FX SPORT receive blocks.
///
/// ASSUMED: the FX1 receive block addresses `DM(0xC0234)` / `DM(0xC023E)` and the 10-word block
/// width are taken from `piano-receiver-scale.md` s1; no test here reads the firmware listing, so
/// this is a document cross-reference, not a verification (it would become VERIFIED with a test
/// that reads them from the local image). ASSUMED as well: chronological bus frames occupy the
/// first four sample slots; the hardware DMA slot order has not been captured. Confirm with a
/// hardware trace.
pub fn write_smp_tdm_frames(core: &mut Core, base: u32, frames: &[Frame]) {
    for (frame, samples) in frames.iter().take(4).enumerate() {
        let block = (frame / 2) as u32 * 10;
        let offset = (frame % 2) as u32 * 2;
        let address = base + block + offset;
        let _ = core.dm_write(address, samples[0].to_bits());
        let _ = core.dm_write(address + 1, samples[1].to_bits());
    }
}

/// One core on the bus.
pub struct CoreNode {
    pub job: PassJob,
    /// `(input block address, frames per pass)`, none for a source.
    pub input: Option<(u32, usize)>,
    pub out: OutTap,
    /// A pass runs on every `every`-th tick.
    pub every: u32,
    /// Passes run so far.
    pub pass: u32,
    next_msg: usize,
    /// The synth voice tap (`audio_bus_voice`), off by default.
    voice: Option<VoiceTap>,
    /// The main input block is left to someone else (`BusNode::detach_input`).
    detached: bool,
}

impl CoreNode {
    pub fn new(mut job: PassJob, input: Option<(u32, usize)>, out: OutTap, every: u32) -> Self {
        job.msgs.sort_by_key(|m| m.pass);
        Self {
            job,
            input,
            out,
            every,
            pass: 0,
            next_msg: 0,
            voice: None,
            detached: false,
        }
    }
}

impl BusNode for CoreNode {
    fn in_frames(&self) -> usize {
        if self.detached {
            0
        } else {
            self.port_frames()
        }
    }

    fn port_frames(&self) -> usize {
        self.input.map_or(0, |(_, n)| n)
    }

    fn every(&self) -> u32 {
        self.every
    }

    fn core_mut(&mut self) -> Option<&mut Core> {
        Some(&mut self.job.core)
    }

    fn detach_input(&mut self) -> bool {
        self.detached = true;
        true
    }

    fn set_voice_tap(&mut self, on: bool) -> bool {
        self.voice = on.then(VoiceTap::default);
        true
    }

    fn run_pass(&mut self, input: &[Frame]) -> Result<Vec<Frame>, String> {
        self.run_pass_with_ports(input, &[])
    }

    fn run_pass_with_ports(
        &mut self,
        input: &[Frame],
        ports: &[(u32, &[Frame])],
    ) -> Result<Vec<Frame>, String> {
        let p = self.pass;
        self.job
            .before_pass(p, &mut self.next_msg)
            .map_err(|e| format!("{}: {e}", self.job.name))?;
        if let Some((base, _)) = self.input.filter(|_| !self.detached) {
            write_frames(&mut self.job.core, base, input);
            for off in env_dup_offsets() {
                write_frames(&mut self.job.core, base + off, input);
            }
        }
        // the layer ports write into the main input block too, so a detached input takes none
        let block = self.input.filter(|_| !self.detached);
        for (port, frames) in ports {
            match *port {
                SMP_FX_PORT => {
                    write_smp_tdm_frames(&mut self.job.core, FX1_SMP_RECEIVE_BASE, frames);
                }
                LAYER_B_FX_PORT => {
                    if let Some((base, _)) = block {
                        write_frames(&mut self.job.core, base + 0x08, frames);
                    }
                }
                LAYER_C_FX_PORT => {
                    if let Some((base, _)) = block {
                        write_frames(&mut self.job.core, base + 0x10, frames);
                    }
                }
                _ => {}
            }
        }
        let (steps, idle) = self.job.run_pass();
        if !idle {
            return Err(format!(
                "{}: pass {p} did not return to the poll loop ({steps} steps)",
                self.job.name
            ));
        }
        self.pass += 1;
        let mut frames = self.out.read(&mut self.job.core);
        if let Some(t) = &mut self.voice {
            for (f, v) in frames.iter_mut().zip(t.read(&mut self.job.core)) {
                f[0] += v[0];
                f[1] += v[1];
            }
        }
        Ok(frames)
    }

    fn post(&mut self, word1: u32, word2: u32) -> bool {
        if self.next_msg == self.job.msgs.len() {
            self.job.msgs.clear();
            self.next_msg = 0;
        }
        let pass = self.pass;
        self.job.msgs.push(Msg { pass, word1, word2 });
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dup_offsets_parse_hex_items_and_skip_bad_ones() {
        assert_eq!(super::dup_offsets(Some("0x28,50")), vec![0x28, 0x50]);
        assert_eq!(super::dup_offsets(Some("x,0x28,")), vec![0x28]);
        assert!(super::dup_offsets(None).is_empty());
    }

    use super::super::audio_bus::{AudioBus, Dest, Route};
    use super::super::fx_run::{FxDrive, FX2, PING_VALUE};
    use super::super::pass::tests::clearing_core;
    use super::super::pass::PassConfig;
    use super::super::pass_sched::Engine;
    use super::*;
    use crate::core::sdram::Sdram;
    use crate::core::support::core_with;

    /// A core whose pass is `DM(I0,M0) = 0` then `JUMP 0x120000`, `I0` = the mailbox `trigger`:
    /// the pass returns to its idle pc (the jump) as soon as the store cleared the word the start
    /// wrote, on every pass.
    fn job(name: &str, trigger: u32) -> PassJob {
        let mut core = core_with(&[0x9004, 0x0000, 0x06be, 0x0012, 0x0000]);
        core.i[0] = trigger;
        PassJob {
            name: name.into(),
            core,
            cfg: PassConfig {
                trigger,
                idle_pc: 0x12_0002,
                max_steps: 100,
                irq: None,
            },
            msgs: Vec::new(),
            msg_base: 0,
            ping_pong: None,
            fx: None,
            isr: None,
            engine: Engine::Interp,
        }
    }

    #[test]
    fn a_posted_message_is_delivered_before_the_next_pass_and_the_queue_is_recycled() {
        let mut n = CoreNode::new(
            job("n", 0xB_00E1),
            None,
            OutTap::Lane { set: 0, pair: 0 },
            1,
        );
        assert!(n.post(0x100, 7));
        n.run_pass(&[]).unwrap();
        assert_eq!(n.core_mut().unwrap().dm_read(0x100), Ok(7));
        assert!(n.post(0x101, 8));
        assert_eq!(n.job.msgs.len(), 1, "the delivered message was dropped");
        n.run_pass(&[]).unwrap();
        assert_eq!(n.core_mut().unwrap().dm_read(0x101), Ok(8));
    }

    #[test]
    fn the_voice_tap_is_off_by_default_and_adds_the_moved_channel_when_on() {
        use super::super::audio_bus_voice::{VOICE_BASE, VOICE_STRIDE};
        let mut n = CoreNode::new(
            job("n", 0xB_00E1),
            None,
            OutTap::Block {
                base: 0xB_0300,
                frames: 2,
                sign: 1.0,
            },
            1,
        );
        for k in 0..8 {
            let c = n.core_mut().unwrap();
            c.dm_write(VOICE_BASE + VOICE_STRIDE + k, 2.0f32.to_bits())
                .unwrap();
        }
        assert_eq!(n.run_pass(&[]).unwrap(), vec![[0.0, 0.0], [0.0, 0.0]]);
        assert!(n.set_voice_tap(true));
        for k in 0..8 {
            let c = n.core_mut().unwrap();
            c.dm_write(VOICE_BASE + VOICE_STRIDE + k, 3.0f32.to_bits())
                .unwrap();
        }
        assert_eq!(n.run_pass(&[]).unwrap(), vec![[3.0, 3.0], [3.0, 3.0]]);
        assert_eq!(
            n.run_pass(&[]).unwrap(),
            vec![[0.0, 0.0], [0.0, 0.0]],
            "unmoved: idle"
        );
        assert!(n.set_voice_tap(false));
    }

    #[test]
    fn out_taps_read_blocks_pointers_and_lanes() {
        let mut c = clearing_core();
        write_frames(&mut c, 0xB_0300, &[[1.0, 2.0], [3.0, 4.0]]);
        let blk = OutTap::Block {
            base: 0xB_0300,
            frames: 2,
            sign: -1.0,
        };
        assert_eq!(blk.read(&mut c), vec![[-1.0, -2.0], [-3.0, -4.0]]);
        c.dm_write(0xC_03D7, 0xB_0300).unwrap();
        assert_eq!(OutTap::of_fx(&FX2).read(&mut c)[1], [3.0, 4.0]);
        // lane: pointer set 1, pair 1 = words base + 4..
        c.dm_write(OUT_POINTERS + 1, 0xB_02FE).unwrap();
        write_frames(&mut c, 0xB_0302, &[[7.0, 8.0], [9.0, 10.0]]);
        let lane = OutTap::Lane { set: 1, pair: 1 };
        assert_eq!(lane.read(&mut c), vec![[7.0, 8.0], [9.0, 10.0]]);
    }

    #[test]
    fn smp_frames_are_packed_into_two_ten_word_sport_frames() {
        let mut c = clearing_core();
        let frames = [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0], [7.0, 8.0]];
        write_smp_tdm_frames(&mut c, 0xC_0234, &frames);
        let mut at = |word| c.dm_read(word).unwrap();
        assert_eq!(
            (0..20).map(|i| at(0xC_0234 + i)).collect::<Vec<_>>(),
            vec![
                1.0f32.to_bits(),
                2.0f32.to_bits(),
                3.0f32.to_bits(),
                4.0f32.to_bits(),
                0,
                0,
                0,
                0,
                0,
                0,
                5.0f32.to_bits(),
                6.0f32.to_bits(),
                7.0f32.to_bits(),
                8.0f32.to_bits(),
                0,
                0,
                0,
                0,
                0,
                0,
            ]
        );
    }

    #[test]
    fn a_detached_input_keeps_its_port_frames_but_takes_no_main_frames() {
        let mut n = CoreNode::new(
            job("fx", 0xB_00E1),
            Some((0xB_0300, 4)),
            OutTap::Lane { set: 0, pair: 0 },
            1,
        );
        assert_eq!((n.in_frames(), n.port_frames()), (4, 4));
        assert!(n.detach_input());
        assert_eq!((n.in_frames(), n.port_frames()), (0, 4));
        n.core_mut().unwrap().dm_write(0xB_0300, 7).unwrap();
        let frames = [[0.1, -0.1]; 4];
        n.core_mut().unwrap().dm_write(0xB_0308, 8).unwrap();
        n.core_mut().unwrap().dm_write(0xB_0310, 9).unwrap();
        let ports = [SMP_FX_PORT, LAYER_B_FX_PORT, LAYER_C_FX_PORT].map(|p| (p, &frames[..]));
        n.run_pass_with_ports(&frames, &ports).unwrap();
        let core = n.core_mut().unwrap();
        assert_eq!(core.dm_read(0xB_0300), Ok(7), "main input not written");
        assert_eq!(core.dm_read(0xB_0308), Ok(8), "layer B port not written");
        assert_eq!(core.dm_read(0xB_0310), Ok(9), "layer C port not written");
        assert_eq!(core.dm_read(0xC_0234), Ok(0.1f32.to_bits()));
    }

    #[test]
    fn core_node_writes_the_smp_port_before_its_dsp_pass() {
        let mut n = CoreNode::new(
            job("fx", 0xB_00E1),
            None,
            OutTap::Lane { set: 0, pair: 0 },
            1,
        );
        let frames = [[0.1, -0.1], [0.2, -0.2], [0.3, -0.3], [0.4, -0.4]];
        n.run_pass_with_ports(&[], &[(SMP_FX_PORT, &frames)])
            .unwrap();
        let core = n.core_mut().unwrap();
        assert_eq!(core.dm_read(0xC_0234), Ok(0.1f32.to_bits()));
        assert_eq!(core.dm_read(0xC_0237), Ok((-0.2f32).to_bits()));
        assert_eq!(core.dm_read(0xC_023E), Ok(0.3f32.to_bits()));
        assert_eq!(core.dm_read(0xC_0241), Ok((-0.4f32).to_bits()));
    }

    /// Source core (frames pre-written in its pass buffer) -> FX-like sink core with an input
    /// block and an FX hand-over drive -> host, through the bus and one pass of latency; the
    /// sink's delay "line" is the SDRAM window: its mailbox is an SDRAM word, so the pass itself
    /// reads and writes the window (`DM(I0,M0) = 0` on `0x0802_0000`).
    #[test]
    fn two_cores_pass_frames_through_the_bus_to_the_host_and_use_the_sdram_window() {
        let mut src = job("src", 0xB_00E2);
        write_frames(&mut src.core, 0xB_0300, &[[0.25, -0.25], [0.5, -0.5]]);
        let source = CoreNode::new(
            src,
            None,
            OutTap::Block {
                base: 0xB_0300,
                frames: 2,
                sign: 1.0,
            },
            1,
        );
        let mut snk = job("fx", 0x0802_0000);
        assert!(Sdram::contains(snk.cfg.trigger));
        snk.fx = Some(FxDrive::new(FX2));
        let sink = CoreNode::new(
            snk,
            Some((0xB_0400, 2)),
            OutTap::Block {
                base: 0xB_0400,
                frames: 2,
                sign: 1.0,
            },
            1,
        );
        let routes = vec![
            Route {
                from: 0,
                to: Dest::Node(1),
                gain: 1.0,
            },
            Route {
                from: 1,
                to: Dest::Host,
                gain: 1.0,
            },
        ];
        let mut bus = AudioBus::new(vec![Box::new(source), Box::new(sink)], routes).unwrap();
        bus.run(3).unwrap();
        // tick 0 the sink sees silence (underrun), ticks 1 and 2 the source frames
        assert_eq!(bus.underruns, vec![0, 2]);
        assert_eq!(bus.host.left, vec![0.0, 0.0, 0.25, 0.5, 0.25, 0.5]);
        assert_eq!(bus.host.right, vec![0.0, 0.0, -0.25, -0.5, -0.25, -0.5]);
        // the sink's pass went through the window and the FX drive ran before each pass
        let core = bus.nodes_mut()[1].core_mut().unwrap();
        assert_eq!(
            core.sdram_writes, 6,
            "3 passes x (start write + clearing store)"
        );
        assert!(core.sdram_reads >= 3, "the idle check reads the window");
        assert_eq!(core.device_writes, 0);
        assert_eq!(core.dm_read(FX2.ping_select), Ok(PING_VALUE));
        assert_eq!(
            core.dm_read(0xB_0400),
            Ok(0.25f32.to_bits()),
            "last input block"
        );
    }

    #[test]
    fn a_core_that_loses_its_poll_loop_ends_the_run_with_a_named_error() {
        let mut j = job("stuck", 0xB_00E2);
        j.cfg.idle_pc = 0x12_0100; // never reached in 100 steps
        let n = CoreNode::new(
            j,
            None,
            OutTap::Block {
                base: 0xB_0300,
                frames: 1,
                sign: 1.0,
            },
            1,
        );
        let mut bus = AudioBus::new(vec![Box::new(n)], vec![]).unwrap();
        let e = bus.run_tick().unwrap_err();
        assert!(e.contains("stuck: pass 0 did not return"), "{e}");
    }

    #[test]
    fn layer_b_and_c_fx_ports_write_strip_offsets_8_and_16() {
        let mut n = CoreNode::new(
            job("fx1", 0xC_02C1),
            Some((0xC_01BC, 2)),
            OutTap::Block {
                base: 0xB_0300,
                frames: 2,
                sign: 1.0,
            },
            1,
        );
        let b = [[0.25, -0.25], [0.5, -0.5]];
        let c = [[0.75, -0.75], [0.125, -0.125]];
        n.run_pass_with_ports(
            &[[0.0, 0.0]; 2],
            &[(LAYER_B_FX_PORT, &b), (LAYER_C_FX_PORT, &c)],
        )
        .unwrap();
        let core = n.core_mut().unwrap();
        assert_eq!(core.dm_read(0xC_01BC + 0x08), Ok(0.25f32.to_bits()));
        assert_eq!(core.dm_read(0xC_01BC + 0x09), Ok((-0.25f32).to_bits()));
        assert_eq!(core.dm_read(0xC_01BC + 0x10), Ok(0.75f32.to_bits()));
        assert_eq!(core.dm_read(0xC_01BC + 0x11), Ok((-0.75f32).to_bits()));
    }
}
