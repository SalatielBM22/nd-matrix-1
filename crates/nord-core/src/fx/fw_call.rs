//! Frame collection of one firmware routine call, shared by the Mod 1 (A-Pan, Tremolo) and Mod 2
//! stages.
//!
//! A routine processes `2 x block count` frames in place, so a stage collects the frames of one
//! call, runs it and releases them one call later (latency = one call). Allocation free and `Copy`.

/// Frames of the default call: two blocks of two stereo frames. ASSUMED: the layout these stages
/// were wired with; it is the synth unit's block count at the piano unit's frame rate, which runs
/// half as many calls a second as the firmware does (`docs/research/fx-mod-call-rate.md`).
const LONG: usize = 4;
/// Frames of the short call (`FirmwareFx::mod_call_rate`). VERIFIED: one stage call is made per
/// pass (D197) and it covers 2 frames of the 43,402.34 Hz piano and organ stream (block count 1,
/// `tools/fx_mod1_call_count.py counts`) or 4 frames of the synth stream at twice that rate.
const SHORT: usize = 2;

/// Input and output frames of one call.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct CallFrames {
    input: [[f32; 2]; LONG],
    output: [[f32; 2]; LONG],
    pos: usize,
    short: bool,
}

impl CallFrames {
    /// Frames of one call, which is also the latency of the stage.
    pub(super) fn len(&self) -> usize {
        if self.short {
            SHORT
        } else {
            LONG
        }
    }

    /// Selects the call length; a change drops the collected frames.
    pub(super) fn set_short(&mut self, short: bool) {
        if short != self.short {
            *self = Self {
                short,
                ..Self::default()
            };
        }
    }

    /// Pushes one frame and returns the processed frame of the previous call at the same position.
    /// `run` gets the interleaved `l, r` words of a full call and processes them in place.
    #[inline]
    pub(super) fn push(&mut self, frame: [f32; 2], run: impl FnOnce(&mut [f32])) -> [f32; 2] {
        let n = self.len();
        let out = self.output[self.pos];
        self.input[self.pos] = frame;
        self.pos += 1;
        if self.pos == n {
            self.pos = 0;
            let mut block: [f32; 2 * LONG] = std::array::from_fn(|i| self.input[i / 2][i % 2]);
            run(&mut block[..2 * n]);
            for (i, o) in self.output.iter_mut().take(n).enumerate() {
                *o = [block[2 * i], block[2 * i + 1]];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(short: bool, n: usize) -> (Vec<[f32; 2]>, Vec<usize>) {
        let mut calls = CallFrames::default();
        calls.set_short(short);
        let mut lengths = Vec::new();
        let out = (0..n)
            .map(|k| {
                calls.push([k as f32 + 1.0, -(k as f32 + 1.0)], |block| {
                    lengths.push(block.len());
                    block.iter_mut().for_each(|x| *x *= 10.0);
                })
            })
            .collect();
        (out, lengths)
    }

    #[test]
    fn the_output_is_the_processed_input_one_call_later() {
        for (short, call) in [(false, 4), (true, 2)] {
            let (out, lengths) = run(short, 12);
            assert_eq!(lengths, vec![2 * call; 12 / call]);
            for (k, frame) in out.iter().enumerate() {
                let want = if k < call {
                    0.0
                } else {
                    10.0 * (k - call + 1) as f32
                };
                assert_eq!(*frame, [want, -want], "short {short} frame {k}");
            }
        }
    }

    #[test]
    fn a_change_of_length_drops_the_frames_and_the_same_length_keeps_them() {
        let mut calls = CallFrames::default();
        assert_eq!(calls.len(), 4);
        calls.push([1.0, 1.0], |_| {});
        calls.set_short(false);
        assert_eq!(calls.pos, 1);
        calls.set_short(true);
        assert_eq!((calls.len(), calls.pos), (2, 0));
        assert_eq!(calls.input, [[0.0; 2]; 4]);
    }
}
