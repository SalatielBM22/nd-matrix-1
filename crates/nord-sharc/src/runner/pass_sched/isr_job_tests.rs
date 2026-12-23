//! Tests of the interrupt-driven job type under the scheduler (no firmware): an SY/SMP-style job
//! runs next to a poll-loop job on its own thread, takes its ARM messages into the FIFO queue,
//! counts its frames, repeats bit for bit, and reports a stuck interrupt as a failed pass.
use super::support::{bounded, isr_job, poll_job, rti_core};
use super::{run_ticks, Engine, PassJob};
use crate::runner::live_presets::{org_preset, smp_preset, sy_preset, Preset};
use crate::runner::msg::Msg;

fn msg(pass: u32, word1: u32, word2: u32) -> Msg {
    Msg { pass, word1, word2 }
}

#[test]
fn an_isr_job_runs_next_to_a_poll_job_and_counts_two_frames_per_pass() {
    let jobs = vec![
        poll_job("poll", Engine::Interp),
        isr_job("sy", [0.5, -0.25], false),
    ];
    let r = run_ticks(jobs, 2, 5).unwrap();
    let sy = r.jobs.iter().find(|j| j.name == "sy").unwrap();
    let stats = sy.isr.as_ref().unwrap().stats;
    assert_eq!((stats.passes, stats.frames), (7, 14), "2 warm-up + 5");
    assert_eq!((stats.nonzero_frames, stats.non_finite), (14, 0));
    assert!(stats.is_audible() && stats.peak == 0.5);
    for c in &r.cores {
        assert_eq!(c.steps.len(), 7, "{}", c.name);
        assert!(c.steps.iter().all(|&s| s > 0), "{}", c.name);
    }
    let isr = r.cores.iter().find(|c| c.name == "sy").unwrap();
    assert!(isr.all_idle, "every audio interrupt ran to its RTI");
}

#[test]
fn the_messages_of_an_isr_job_are_queued_for_the_fifo_not_stored_as_dm_words() {
    let mut job = isr_job("sy", [0.0, 0.0], false);
    // the RTI core has no FIFO cap word, so nothing is consumed: the queue shows what arrived
    job.msgs = vec![
        msg(0, 0x9_5000, 1),
        msg(3, 0x9_5001, 2),
        msg(9, 0x9_5002, 3),
    ];
    let r = run_ticks(vec![job], 0, 5).unwrap();
    let mut j = r.jobs.into_iter().next().unwrap();
    assert_eq!(
        j.isr.as_ref().unwrap().model.queued(),
        2,
        "the pass 0 and pass 3 messages, not the pass 9 one"
    );
    assert_eq!(j.core.dm_read(0x9_5000), Ok(0), "never stored as a DM word");
}

#[test]
fn two_runs_give_the_same_digest_and_a_different_frame_another_one() {
    let digest = |frame: [f32; 2]| {
        let r = run_ticks(vec![isr_job("sy", frame, false)], 1, 4).unwrap();
        r.jobs[0].isr.as_ref().unwrap().stats.digest
    };
    assert_eq!(digest([0.5, 0.25]), digest([0.5, 0.25]));
    assert_ne!(digest([0.5, 0.25]), digest([0.5, 0.125]));
}

#[test]
fn a_silent_chip_is_not_audible_and_still_runs() {
    let r = run_ticks(vec![isr_job("sy", [0.0, 0.0], false)], 0, 3).unwrap();
    let s = r.jobs[0].isr.as_ref().unwrap().stats;
    assert_eq!((s.frames, s.nonzero_frames), (6, 0));
    assert!(!s.is_audible());
    assert!(r.cores[0].all_idle);
}

#[test]
fn a_stuck_interrupt_fails_the_pass_and_names_itself() {
    let r = bounded(vec![isr_job("sy", [0.0, 0.0], true)], 0, 2, |job, _| {
        job.run_pass()
    })
    .unwrap();
    assert!(!r.cores[0].all_idle, "the failed pass is not an idle pass");
    let mut j = r.jobs.into_iter().next().unwrap();
    let e = j.isr.as_mut().unwrap().take_error().unwrap();
    assert!(e.contains("not finished"), "{e}");
}

#[test]
fn a_sample_chip_preset_makes_an_isr_job_on_the_interpreter_and_the_others_do_not() {
    let job = |preset: &Preset, engine| {
        PassJob::from_preset("n", rti_core(false), preset, Vec::new(), engine)
    };
    for preset in [sy_preset(), smp_preset()] {
        let j = job(&preset, Engine::Uop);
        assert_eq!(
            j.engine,
            Engine::Interp,
            "an ISR job never uses a uop engine"
        );
        let isr = j.isr.expect("sy and smp are interrupt driven");
        let isrs = if preset.smp { 2 } else { 1 };
        assert_eq!(isr.model.isrs_per_pass, isrs);
        assert!(isr.model.report().starts_with("sy=isrs:0,"));
    }
    let j = job(&org_preset(), Engine::Uop);
    assert!(j.isr.is_none() && j.engine == Engine::Uop);
}
