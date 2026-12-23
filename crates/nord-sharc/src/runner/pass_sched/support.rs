//! Test fixtures of the scheduler modules: a job that needs no firmware, one whose engine is
//! wrong, and the run with a deadline.
//!
//! OWNER: W1-RUN. Hand-written parcels.
use super::{run_ticks_with, Engine, IsrDrive, PassFn, PassJob, SchedReport};
use crate::core::support::core_with;
use crate::core::Core;
use crate::runner::pass::PassConfig;
use crate::runner::sy_slots::PACKED_SLICE;
use crate::runner::uop_pass::support::mark_wrong_engine;
use std::time::Duration;

/// A synthetic "pass": four NOPs at the code start, which is also the idle pc and so ends the pass
/// when a step lands back on it. Built from raw parcels, no firmware.
pub fn poll_job(name: &str, engine: Engine) -> PassJob {
    // 0x120000: NOP; NOP (the run starts at the entry and stays in this tiny loop)
    let core = core_with(&[0x0001, 0x0001, 0x0001, 0x0001]);
    PassJob {
        name: name.into(),
        core,
        cfg: PassConfig {
            trigger: 0xB_00E2,
            idle_pc: 0x12_0000,
            max_steps: 1000,
            irq: None,
        },
        msgs: Vec::new(),
        msg_base: 0,
        ping_pong: None,
        fx: None,
        isr: None,
        engine,
    }
}

/// A core whose interrupt vectors are all `RTI` (the IVT at short word `0x120000`, 12 parcels per
/// vector) with the audio interrupt (vector 17) unmasked, so an ISR pass costs a few steps and the
/// frame it taps is whatever the test wrote to the frame buffer. Hand-written parcels, no
/// firmware. `stuck` makes vector 17 a `JUMP` to itself: its interrupt never returns.
pub fn rti_core(stuck: bool) -> Core {
    let mut image = vec![0u8; 0x24_0000 + 2 * 12 * 20];
    for v in 0..20usize {
        let at = 0x24_0000 + 2 * 12 * v;
        let own = (0x12_0000 + 12 * v) as u32;
        let parcels = if stuck && v == 17 {
            [own as u16, 0x0012, 0x063e] // JUMP to its own address, parcels least significant first
        } else {
            [0x0bbe, 1, 1] // RTI, same order
        };
        for (k, p) in parcels.iter().enumerate() {
            image[at + 2 * k..at + 2 * k + 2].copy_from_slice(&p.to_le_bytes());
        }
    }
    let mut c = Core::new(&image);
    c.pc = 0x12_0000 + 3 * 100;
    c.mode1 |= 1 << 12; // MODE1.IRPTEN
    c.write_ureg(0x7D, 1 << 10); // LIRPTL mask bit of vector 17 (P6I), as the firmware sets it
    c
}

/// An ISR job on [`rti_core`] with a tapped frame `[left, right]` in the SY frame buffer.
pub fn isr_job(name: &str, frame: [f32; 2], stuck: bool) -> PassJob {
    let mut job = poll_job(name, Engine::Interp);
    job.core = rti_core(stuck);
    job.core.dm_write(0x9_3590, 0x9_4000).unwrap(); // FRAME_POINTER
    job.core.dm_write(0x9_4000, frame[0].to_bits()).unwrap();
    job.core.dm_write(0x9_4001, frame[1].to_bits()).unwrap();
    // the second frame of an SY interrupt: the packed slice (`sy_slots::PACKED_SLICE`)
    for (w, v) in (0x9_4000 + PACKED_SLICE..).zip(frame) {
        job.core.dm_write(w, v.to_bits() >> 1).unwrap();
    }
    job.isr = Some(IsrDrive::new(false));
    job
}

/// [`poll_job`] whose uop engine is wrong (`uop_pass::support::mark_wrong_engine`): every pass
/// it runs on a uop engine ends with a register flipped, which only [`Engine::UopChecked`]
/// notices. The engine is exact against the interpreter by construction and by test, so this is
/// how a test gets an engine that differs from it.
pub fn wrong_poll_job(name: &str, engine: Engine) -> PassJob {
    let mut job = poll_job(name, engine);
    mark_wrong_engine(&mut job.core);
    job
}

/// [`run_ticks_with`] on a helper thread with a deadline: a regression that hangs the barrier
/// fails the test with a message instead of hanging the test run.
pub fn bounded(
    jobs: Vec<PassJob>,
    warmup: u32,
    ticks: u32,
    run: PassFn,
) -> Result<SchedReport, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(run_ticks_with(jobs, warmup, ticks, run));
    });
    rx.recv_timeout(Duration::from_secs(120))
        .expect("the scheduler hung after a panic in a core")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixture_job_runs_on_the_engine_it_is_given() {
        for engine in [Engine::Interp, Engine::Uop, Engine::Aot] {
            let j = poll_job("j", engine);
            assert_eq!((j.name.as_str(), j.engine), ("j", engine));
            assert_eq!(j.cfg.idle_pc, 0x12_0000);
        }
    }

    #[test]
    fn a_wrong_job_runs_the_same_pass_and_ends_in_another_state() {
        let (mut plain, mut wrong) = (poll_job("p", Engine::Uop), wrong_poll_job("w", Engine::Uop));
        assert_eq!((wrong.name.as_str(), wrong.engine), ("w", Engine::Uop));
        assert_eq!(plain.run_pass(), wrong.run_pass(), "the same pass");
        assert!(plain.core.state_mismatch(&wrong.core).is_some(), "the mark");
    }

    #[test]
    fn a_bounded_run_returns_the_report_of_the_run() {
        let r = bounded(vec![poll_job("j", Engine::Interp)], 1, 2, |job, _| {
            job.run_pass()
        })
        .unwrap();
        assert_eq!((r.cores.len(), r.tick_ns.len()), (1, 3));
    }
}
