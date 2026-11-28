//! Lockstep of the interpreter and the uop engine from one state, compared every chunk.
//!
//! OWNER: W3-FUZZ. Modeled on `runner/jit_diff.rs`. [`lockstep_cores`] works on any two cores in
//! the same state (synthetic or real); [`lockstep_pass`] runs one firmware-style pass on them (the
//! interpreter decides where the pass ends, the engine follows it step for step). The real
//! entry [`firmware_lockstep`] (in `lockstep_fw.rs`) boots the user's own ORG Core2 and PNO Core2
//! images, so it needs [`FIRMWARE_ENV`] and reports `Skipped` with the missing file instead of
//! failing (D128: no firmware in git; never `#[ignore]`).
use super::compare::{exact_diff, ExactDiff};
use crate::core::{Core, Fault};
use crate::runner::pass::PassConfig;
use crate::runner::system::start;

pub use super::lockstep_fw::firmware_lockstep;

/// Environment variable naming the local firmware directory for real-trace lockstep. The layout
/// is the one of `nord-lle` (`DIR/ORG/core2_sram.bin`, `DIR/PNO/core2_sram.bin`, flat SRAM images
/// from `tools/ns4_dsp_ldr.py IMG --sram DIR/<chip>`).
pub const FIRMWARE_ENV: &str = "NORD_UOP_FW";

/// Why a firmware lockstep failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The engine differs from the interpreter: where (slot, pass, steps so far) and the field.
    Diff { at: String, diff: ExactDiff },
    /// The setup is broken (a boot that faults, a pass that never returns to the poll loop): the
    /// run compared nothing it can vouch for.
    Setup(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Diff { at, diff } => write!(f, "{at}: {diff}"),
            Failure::Setup(e) => f.write_str(e),
        }
    }
}

/// Result of a lockstep run that did not find a difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing ran, and why (names the variable or the file that is missing).
    Skipped(String),
    /// The cores were compared in chunks.
    Done(Compared),
}

/// What a lockstep that found no difference covered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    /// Interpreter steps run (the engine ran the same number).
    pub steps: u64,
    /// Full-state comparisons made (one per chunk).
    pub compares: u64,
    /// Passes started.
    pub passes: u32,
    /// Steps the engine ran as fast uops (`steps_uop - steps_interp_uop`): a lockstep in which this
    /// is 0 compared the interpreter with itself.
    pub fast_steps: u64,
}

impl Compared {
    /// The sum of two runs.
    pub fn add(&mut self, o: &Compared) {
        self.steps += o.steps;
        self.compares += o.compares;
        self.passes += o.passes;
        self.fast_steps += o.fast_steps;
    }
}

/// A fault difference as the comparator reports it.
fn fault_diff(fa: &Option<Fault>, fb: &Option<Fault>) -> ExactDiff {
    ExactDiff {
        field: "fault",
        a: format!("{fa:?}"),
        b: format!("{fb:?}"),
    }
}

/// Runs `a` with `Core::run` and `b` with `Core::run_uop` for `n` steps and compares the faults
/// and the full state. `Ok(true)` when they faulted alike (the run ended there).
fn chunk(a: &mut Core, b: &mut Core, n: u64) -> Result<bool, ExactDiff> {
    let (fa, fb) = (a.run(n), b.run_uop(n));
    if fa != fb {
        return Err(fault_diff(&fa, &fb));
    }
    match exact_diff(a, b) {
        Some(d) => Err(d),
        None => Ok(fa.is_some()),
    }
}

/// Runs `a` with `Core::run` and `b` with `Core::run_uop` for `total` steps in chunks of `chunk`
/// (at least 1) and compares after every chunk; stops after a chunk in which they faulted.
/// Returns the steps compared, or the first difference (a differing fault is reported as the
/// field `fault`).
pub fn lockstep_cores(
    a: &mut Core,
    b: &mut Core,
    total: u64,
    chunk_len: u64,
) -> Result<u64, ExactDiff> {
    let chunk_len = chunk_len.max(1);
    let mut done = 0;
    while done < total {
        let n = chunk_len.min(total - done);
        let faulted = chunk(a, b, n)?;
        done += n;
        if faulted {
            break;
        }
    }
    Ok(done)
}

/// How one pass of a core ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassEnd {
    /// Steps of the pass.
    pub steps: u64,
    /// Comparisons made.
    pub compares: u64,
    /// The pass came back to its poll loop with the mailbox cleared (else it hit `max_steps` or
    /// faulted).
    pub idle: bool,
}

/// One pass on two cores in the same state, `a` on the interpreter and `b` on the uop engine
/// (armed, with the pass begun by the caller: `uop_begin_pass`). The pass is started on both with
/// `system::start`; `a` is stepped one instruction at a time to the end of the pass (back at the
/// idle pc with the mailbox cleared, the rule of `lean_pass`), and every `chunk_len` steps (and at
/// the end) `b` runs the same number of steps with `Core::run_uop` and the full state is compared.
/// The chunk ends are the exits the engine takes inside a pass: a block cut by the limit
/// materializes the interpreter state at a uop boundary and the next entry resumes in its middle.
pub fn lockstep_pass(
    a: &mut Core,
    b: &mut Core,
    cfg: &PassConfig,
    chunk_len: u64,
) -> Result<PassEnd, ExactDiff> {
    let chunk_len = chunk_len.max(1);
    start(a, cfg);
    start(b, cfg);
    let (mut steps, mut compares) = (0, 0);
    while steps < cfg.max_steps {
        let (mut n, mut idle, mut fault, mut polls) = (0, false, None, 0);
        while n < chunk_len && steps + n < cfg.max_steps {
            if let Err(f) = a.step() {
                fault = Some(f);
                break;
            }
            n += 1;
            if a.pc == cfg.idle_pc {
                polls += 1;
                if a.dm_read(cfg.trigger) == Ok(0) {
                    idle = true;
                    break;
                }
            }
        }
        let faulted = fault.is_some();
        let fb = b.run_uop(n + u64::from(faulted));
        // the mailbox reads the end-of-pass test made on `a`, made on `b` too: a mailbox in a
        // device word is counted by the access census, which the comparator reads
        for _ in 0..polls {
            let _ = b.dm_read(cfg.trigger);
        }
        if fault != fb {
            return Err(fault_diff(&fault, &fb));
        }
        if let Some(d) = exact_diff(a, b) {
            return Err(d);
        }
        steps += n;
        compares += 1;
        if idle || faulted {
            return Ok(PassEnd {
                steps,
                compares,
                idle,
            });
        }
    }
    Ok(PassEnd {
        steps,
        compares,
        idle: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::config::UopConfig;
    use crate::core::uop::verify::gen::{core_with_code, fill_state, random_program, Rng, CODE_PC};
    use crate::runner::uop_pass::support::{poll_cfg, poll_core};

    #[test]
    fn two_cores_in_one_state_stay_equal_chunk_after_chunk() {
        let mut rng = Rng::new(5);
        let program = random_program(&mut rng, 30);
        let (mut a, mut b) = (core_with_code(&program), core_with_code(&program));
        fill_state(&mut a, &mut Rng::new(8), true);
        fill_state(&mut b, &mut Rng::new(8), true);
        b.enable_uop(
            UopConfig::default(),
            &[(CODE_PC, CODE_PC + program.len() as u32)],
        )
        .unwrap();
        assert_eq!(lockstep_cores(&mut a, &mut b, 30, 7), Ok(30));
    }

    #[test]
    fn a_perturbed_core_is_caught_at_the_first_chunk() {
        let (mut a, mut b) = (core_with_code(&[0x0001; 8]), core_with_code(&[0x0001; 8]));
        b.r[2] ^= 1;
        assert_eq!(lockstep_cores(&mut a, &mut b, 8, 4).unwrap_err().field, "r");
    }

    #[test]
    fn a_pass_ends_where_the_interpreter_ends_it_and_is_compared_chunk_after_chunk() {
        let (mut a, mut b) = (poll_core(), poll_core());
        b.enable_uop(UopConfig::default(), &[(0x12_0000, 0x12_000d)])
            .unwrap();
        b.uop_begin_pass(poll_cfg().idle_pc);
        let end = lockstep_pass(&mut a, &mut b, &poll_cfg(), 4).unwrap();
        // the poll program: a pass is the jump and ten NOPs, 11 steps, in chunks of 4, 4 and 3
        assert_eq!(
            end,
            PassEnd {
                steps: 11,
                compares: 3,
                idle: true
            }
        );
        assert_eq!(a.steps, b.steps);
    }

    #[test]
    fn a_pass_that_never_ends_stops_at_the_step_limit_and_is_not_idle() {
        let (mut a, mut b) = (poll_core(), poll_core());
        let cfg = PassConfig {
            idle_pc: 0x12_7777, // never reached
            max_steps: 25,
            ..poll_cfg()
        };
        let end = lockstep_pass(&mut a, &mut b, &cfg, 10).unwrap();
        assert_eq!(
            end,
            PassEnd {
                steps: 25,
                compares: 3,
                idle: false
            }
        );
    }

    #[test]
    fn a_pass_on_cores_that_differ_names_the_field() {
        let (mut a, mut b) = (poll_core(), poll_core());
        b.r[5] ^= 8;
        let d = lockstep_pass(&mut a, &mut b, &poll_cfg(), 100).unwrap_err();
        assert_eq!(d.field, "r");
    }

    #[test]
    fn the_firmware_entry_skips_cleanly_when_the_directory_is_not_there() {
        // the real run is in `fuzz::firmware`; here only the skip message is pinned
        let Ok(Outcome::Skipped(why)) = super::super::lockstep_fw::run_in(None, 64) else {
            panic!("ran without a firmware directory");
        };
        assert!(why.contains(FIRMWARE_ENV), "{why}");
    }
}
