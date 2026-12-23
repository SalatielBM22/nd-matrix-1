//! Tests of `live_sy.rs` (the SY / SMP interrupt-driven pass model), split out to keep it under the
//! module size rule.
use super::live_bus::BusTap;
use super::live_smp;
use super::live_sy::STAGING_FIELD;
use super::live_sy::*;
use crate::core::Core;

/// A core whose vectors are all `RTI` at once (IVT at short word `0x120000`, 12 parcels
/// per vector), so a vector run only counts the interrupt.
pub(crate) fn core_with_rti_vectors() -> Core {
    let mut image = vec![0u8; 0x24_0000 + 2 * 12 * 20];
    for v in 0..20usize {
        let at = 0x24_0000 + 2 * 12 * v;
        for (k, p) in [0x0bbeu16, 1, 1].iter().enumerate() {
            image[at + 2 * k..at + 2 * k + 2].copy_from_slice(&p.to_le_bytes());
        }
    }
    let mut c = Core::new(&image);
    c.pc = 0x12_0000 + 3 * 100;
    c.mode1 |= 1 << 12; // MODE1.IRPTEN
    c.write_ureg(0x7D, 1 << 10); // LIRPTL mask bit of vector 17 (P6I), as the firmware sets it
    c
}

#[test]
fn state_messages_switch_the_refill_per_voice() {
    let mut m = SyModel::new(2);
    m.send(STATE_WORD + 3 * REC_STRIDE, STATE_PREPARE);
    assert_eq!(m.staged_voices(), 1);
    m.send(STATE_WORD + 3 * REC_STRIDE, STATE_GO);
    assert_eq!(m.staged_voices(), 1);
    m.send(STATE_WORD + 3 * REC_STRIDE, STATE_RESET);
    assert_eq!(m.staged_voices(), 0);
    m.send(STATE_WORD + 1, STATE_PREPARE); // not a state word
    m.send(STATE_WORD + VOICES * REC_STRIDE, STATE_PREPARE); // voice 56 does not exist
    assert_eq!((m.staged_voices(), m.queued()), (0, 5));
}

#[test]
fn a_batch_is_capped_by_the_isr_pair_limit_and_resets_the_fifo() {
    let mut c = core_with_rti_vectors();
    c.dm_write(FIFO_CAP, 2).unwrap();
    let mut m = SyModel::new(1);
    m.pace = 0; // the unpaced opt-out: the whole backlog up to the ISR cap
    for k in 0..5 {
        m.send(0x9_5000 + k, 0x100 + k);
    }
    m.feed_fifo(&mut c).unwrap();
    // two pairs behind the base, the index after them, three still queued, one reset
    let w: Vec<u32> = (0..5).map(|k| c.dm_read(FIFO_BASE + k).unwrap()).collect();
    assert_eq!(&w[..4], &[0x9_5000, 0x100, 0x9_5001, 0x101]);
    assert_eq!(
        c.dm_read(FIFO_INDEX),
        Ok(FIFO_BASE + 4 - live_smp::INDEX_BIAS),
        "the ISR adds R3 = 0x80000: the index word holds the write address minus it"
    );
    assert_eq!((m.queued(), m.stats.resets, m.stats.pairs), (3, 1, 2));
    assert_eq!(c.interrupts_taken(), 1);
    m.feed_fifo(&mut c).unwrap();
    assert_eq!((m.queued(), m.stats.pairs), (1, 4));
}

#[test]
fn both_chips_pace_one_pair_per_interrupt_by_default_and_zero_opts_out() {
    // D275: SY and SMP default to pace 1 (the whole backlog only with an explicit 0).
    assert_eq!(DEFAULT_PACE, 1);
    assert_eq!(SyModel::new(2).pace, DEFAULT_PACE);
    assert_eq!(SyModel::smp(2).pace, DEFAULT_PACE);
    let mut c = core_with_rti_vectors();
    c.dm_write(FIFO_CAP, 8).unwrap();
    let mut m = SyModel::new(1);
    for k in 0..3 {
        m.send(0x9_5000 + k, 0x100 + k);
    }
    m.feed_fifo(&mut c).unwrap();
    assert_eq!((m.queued(), m.stats.pairs), (2, 1), "default: one pair");
    let mut open = SyModel::new(1);
    open.pace = 0;
    for k in 0..3 {
        open.send(0x9_5000 + k, 0x100 + k);
    }
    open.feed_fifo(&mut c).unwrap();
    assert_eq!(
        (open.queued(), open.stats.pairs),
        (0, 3),
        "pace 0: the whole backlog"
    );
}

#[test]
fn the_unpaced_builder_is_the_opt_out_the_boot_log_nodes_use() {
    assert_eq!(SyModel::new(1).unpaced().pace, 0);
    assert_eq!(SyModel::smp(1).unpaced().pace, 0);
    assert_eq!(SyModel::new(1).with_pace(3).pace, 3);
}

#[test]
fn pace_limits_the_pairs_per_interrupt_below_the_isr_cap() {
    let mut c = core_with_rti_vectors();
    c.dm_write(FIFO_CAP, 8).unwrap();
    let mut m = SyModel::new(1);
    m.pace = 1;
    for k in 0..3 {
        m.send(0x9_5000 + k, 0x100 + k);
    }
    m.feed_fifo(&mut c).unwrap();
    assert_eq!((m.queued(), m.stats.pairs), (2, 1));
    m.feed_fifo(&mut c).unwrap();
    assert_eq!((m.queued(), m.stats.pairs), (1, 2));
}

#[test]
fn no_cap_or_no_message_means_no_fifo_interrupt() {
    let mut c = core_with_rti_vectors();
    let mut m = SyModel::new(1);
    m.send(0x9_5000, 1);
    assert_eq!(m.feed_fifo(&mut c), Ok(0), "cap 0: nothing is consumed");
    c.dm_write(FIFO_CAP, 4).unwrap();
    let mut empty = SyModel::new(1);
    assert_eq!(empty.feed_fifo(&mut c), Ok(0));
    assert_eq!(c.interrupts_taken(), 0);
}

#[test]
fn refill_fills_only_prepared_voices_with_a_buffer() {
    let mut c = core_with_rti_vectors();
    let mut m = SyModel::new(1);
    m.send(STATE_WORD, STATE_PREPARE);
    m.send(STATE_WORD + REC_STRIDE, STATE_PREPARE);
    c.dm_write(REC_BASE + STAGING_FIELD, 0x9_3FF7).unwrap();
    // voice 1 has no staging base yet: skipped
    m.refill(&mut c).unwrap();
    assert_eq!(c.dm_read(0x9_3FF7), Ok(STAGING_FILL));
    assert_eq!(c.dm_read(0x9_3FF7 + 0x7F), Ok(STAGING_FILL));
    assert_eq!(c.dm_read(0x9_3FF7 + 0x80), Ok(0));
    assert_eq!(m.stats.refills, 1);
}

#[test]
fn a_pass_runs_isrs_per_pass_audio_interrupts_and_reads_the_frame() {
    let mut c = core_with_rti_vectors();
    c.dm_write(FRAME_POINTER, 0x9_4000).unwrap();
    c.dm_write(0x9_4000, 0.5f32.to_bits()).unwrap();
    c.dm_write(0x9_4001, (-0.25f32).to_bits()).unwrap();
    let mut m = SyModel::new(2);
    let (steps, ok) = m.pass(&mut c);
    assert!(ok && steps > 0, "{:?}", m.take_error());
    assert_eq!((m.stats.isrs, c.interrupts_taken()), (2, 2));
    assert_eq!(m.level_words().len(), 4);
    assert_eq!(f32::from_bits(m.level_words()[0]), 0.5);
    assert!(m
        .report()
        .starts_with("sy=isrs:2,resets:0,pairs:0,queued:0,"));
}

#[test]
fn one_interrupt_per_pass_taps_the_plain_frame_and_then_the_packed_one() {
    let mut c = core_with_rti_vectors();
    c.dm_write(FRAME_POINTER, 0x9_4000).unwrap();
    // layer A L R at word 0, layer B at word 2; the packed slice is 40 words behind
    let plain = [0.5f32, -0.25, 0.125, -0.0625];
    let next = [0.375f32, -0.4375, 0.25, -0.125];
    for (k, (a, b)) in plain.iter().zip(next).enumerate() {
        c.dm_write(0x9_4000 + k as u32, a.to_bits()).unwrap();
        c.dm_write(0x9_4028 + k as u32, 0x8000_0000 | (b.to_bits() >> 1))
            .unwrap();
    }
    let frame = |l: f32, r: f32| [l.to_bits(), r.to_bits()];
    let mut one = SyModel::new(1);
    one.tap_layers = true;
    assert!(one.pass(&mut c).1, "{:?}", one.take_error());
    assert_eq!(one.frames(), [frame(0.5, -0.25), frame(0.375, -0.4375)]);
    assert_eq!(
        one.layer_frames(0),
        [frame(0.125, -0.0625), frame(0.25, -0.125)]
    );
    // two interrupts per pass keep the old tap: the plain frame of each
    let mut two = SyModel::new(2);
    assert!(two.pass(&mut c).1, "{:?}", two.take_error());
    assert_eq!(two.frames(), [frame(0.5, -0.25), frame(0.5, -0.25)]);
}

#[test]
fn a_stuck_interrupt_is_reported_not_hung() {
    let mut c = core_with_rti_vectors();
    // vector 17 at a pc that never returns: overwrite its RTI with NOPs is not needed, ask
    // for a step budget of zero instead
    assert!(run_irq(&mut c, AUDIO_VECTOR, 0).is_err());
    assert!(run_irq(&mut c, 99, 10).is_err(), "invalid vector");
}

#[test]
fn the_live_protocol_queues_messages_and_reports_frames_and_counters() {
    use super::live::Live;
    use super::pass::PassConfig;
    let mut c = core_with_rti_vectors();
    c.dm_write(FIFO_CAP, 4).unwrap();
    c.dm_write(FRAME_POINTER, 0x9_4000).unwrap();
    c.dm_write(0x9_4000, 0.5f32.to_bits()).unwrap();
    c.dm_write(0x9_4001, (-0.75f32).to_bits()).unwrap();
    let cfg = PassConfig {
        trigger: 0,
        idle_pc: 0,
        max_steps: 10,
        irq: None,
    };
    let mut l = Live::new(c, cfg, None, (2, 0), vec![]).with_sy(SyModel::new(2));
    assert_eq!(l.exec("M 0x95000 0x1234").unwrap(), None);
    // the message waits in the queue: the data word is untouched until a pass moved it
    // into the FIFO (the stub ISR here is an RTI, so it is never stored)
    assert_eq!(l.exec("D 0x95000 1").unwrap().unwrap(), "D 95000 0");
    let r = l.exec("P 1").unwrap().unwrap();
    assert!(r.starts_with("P req=1 idle=1 "), "{r}");
    assert!(
        r.contains("cnt=4") && r.contains("peak=7.500000000e-1"),
        "{r}"
    );
    assert!(r.contains("sy=isrs:2,resets:1,pairs:1,queued:0,"), "{r}");
    assert!(!r.contains("error="), "{r}");
    assert_eq!(
        l.exec("D 0x93046 2").unwrap().unwrap(),
        "D 93046 95000 1234"
    );
}

#[test]
fn the_smp_model_uses_its_own_fifo_never_stages_and_taps_the_ring() {
    let mut c = core_with_rti_vectors();
    c.dm_write(live_smp::FIFO_CAP, 4).unwrap();
    c.dm_write(live_smp::RING_POINTER, live_smp::RING_HALVES[1])
        .unwrap();
    c.dm_write(live_smp::RING_HALVES[1], 0.5f32.to_bits())
        .unwrap();
    c.dm_write(live_smp::RING_HALVES[1] + 1, (-1.0f32).to_bits())
        .unwrap();
    // the second slot of the half is not tapped (D205): a value there must not appear
    c.dm_write(live_smp::RING_HALVES[1] + 11, 0.25f32.to_bits())
        .unwrap();
    let mut m = SyModel::smp(1);
    m.pace = 0; // both messages in one interrupt (the default pace 1 would take one)
    m.send(STATE_WORD, STATE_PREPARE); // an SY state word is a plain store on the SMP
    m.send(0x9_3936, 0x3F80_0000);
    assert_eq!(m.staged_voices(), 0);
    let (steps, ok) = m.pass(&mut c);
    assert!(ok && steps > 0, "{:?}", m.take_error());
    assert_eq!(c.dm_read(live_smp::FIFO_BASE + 2), Ok(0x9_3936));
    assert_eq!(c.dm_read(FIFO_BASE), Ok(0), "the SY FIFO is untouched");
    // the ISR adds R3 = 0x80000 to the index word: it holds `write address - bias` (OQ41)
    assert_eq!(
        c.dm_read(FIFO_INDEX),
        Ok(live_smp::FIFO_BASE + 4 - live_smp::INDEX_BIAS)
    );
    let w = m.level_words();
    assert_eq!(w.len(), 2, "one stereo frame per interrupt");
    assert_eq!(f32::from_bits(w[0]), 0.5);
    assert_eq!(f32::from_bits(w[1]), -1.0);
}

#[test]
fn the_bus_tap_replaces_the_ring_and_is_off_by_default() {
    let mut c = core_with_rti_vectors();
    c.dm_write(live_smp::FIFO_CAP, 4).unwrap();
    c.dm_write(live_smp::RING_HALVES[0], 0.5f32.to_bits())
        .unwrap();
    c.dm_write(0x9_405A, 1 << 29).unwrap(); // 1.0 at 2^-29
    c.dm_write(0x9_405B, (-(1i32 << 28)) as u32).unwrap(); // -0.5
    let mut m = SyModel::smp(2);
    assert_eq!(m.bus_tap, None, "off by default");
    assert!(m.pass(&mut c).1);
    assert_eq!(f32::from_bits(m.level_words()[0]), 0.5, "the ring is read");
    m.bus_tap = BusTap::parse(0x9_405A, None).unwrap();
    assert!(m.pass(&mut c).1);
    let w: Vec<f32> = m.level_words().into_iter().map(f32::from_bits).collect();
    assert_eq!(w, vec![1.0, -0.5, 1.0, -0.5], "two frames of the bus pair");
    m.bus_tap = None;
    assert!(m.pass(&mut c).1);
    assert_eq!(f32::from_bits(m.level_words()[0]), 0.5, "back to the ring");
}

#[test]
fn a_bus_side_file_gets_the_bus_frames_while_the_ring_tap_goes_on() {
    let mut c = core_with_rti_vectors();
    c.dm_write(live_smp::FIFO_CAP, 4).unwrap();
    c.dm_write(live_smp::RING_HALVES[0], 0.5f32.to_bits())
        .unwrap();
    c.dm_write(0x9_405A, 1 << 29).unwrap();
    let path = std::env::temp_dir().join(format!("bus_side_{}.f32", std::process::id()));
    let mut m = SyModel::smp(2);
    m.bus_tap = BusTap::parse(0x9_405A, None).unwrap();
    m.bus_file = Some(std::fs::File::create(&path).unwrap());
    assert!(m.pass(&mut c).1);
    let side = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        side.len(),
        16,
        "two interrupts, one L R frame of 8 bytes each"
    );
    assert_eq!(f32::from_le_bytes(side[0..4].try_into().unwrap()), 1.0);
    let ring: Vec<f32> = m.level_words().into_iter().map(f32::from_bits).collect();
    assert_eq!(ring[0], 0.5, "the ring tap is unchanged");
}

#[test]
fn the_smp_batch_is_capped_by_its_own_word_not_the_sy_one() {
    let mut c = core_with_rti_vectors();
    c.dm_write(FIFO_CAP, 1).unwrap(); // the SY1SY2 cap word must not limit the SMP
    c.dm_write(live_smp::FIFO_CAP, 3).unwrap();
    let mut m = SyModel::smp(1);
    m.pace = 0; // the cap word alone limits the batch
    for k in 0..5 {
        m.send(0x9_5000 + k, k);
    }
    let (_, ok) = m.pass(&mut c);
    assert!(ok);
    assert_eq!(m.stats.pairs, 3);
    assert_eq!(m.queued(), 2);
}

#[test]
fn probes_count_executions_and_snapshots_record_registers() {
    // vector 17 = NOP (3 parcels), RTI: the RTI is the probe
    let mut image = vec![0u8; 0x24_0000 + 2 * 12 * 20];
    for v in 0..20usize {
        let at = 0x24_0000 + 2 * 12 * v;
        let parcels: &[u16] = if v == 17 {
            &[0, 0, 0, 0x0bbe, 1, 1]
        } else {
            &[0x0bbe, 1, 1]
        };
        for (k, p) in parcels.iter().enumerate() {
            image[at + 2 * k..at + 2 * k + 2].copy_from_slice(&p.to_le_bytes());
        }
    }
    let mut c = Core::new(&image);
    c.pc = 0x12_0000 + 3 * 100;
    c.mode1 |= 1 << 12;
    c.write_ureg(0x7D, 1 << 10);
    let mut m = SyModel::new(2);
    m.probes = vec![0x12_0000 + 12 * 17 + 3, 0x12_0000]; // the RTI of vector 17, a pc never run
    m.probe_hits = vec![0, 0];
    let (_, ok) = m.pass(&mut c);
    assert!(ok, "{:?}", m.take_error());
    assert_eq!(m.probe_hits, vec![2, 0], "two audio interrupts per pass");
    assert_eq!(m.snaps.len(), 2, "one snapshot per hit of the first probe");
    assert!(
        m.report().ends_with("ihits=1200cf:2,120000:0"),
        "{}",
        m.report()
    );
}

#[test]
fn the_sy_frame_tap_reads_layer_a_only_unless_slots_are_asked_for() {
    let mut c = core_with_rti_vectors();
    // a voice of synth layer B adds its output at frame words 2 and 3 (ARM word `0x92433` = 2)
    c.dm_write(FRAME_DEFAULT + 2, 0.5f32.to_bits()).unwrap();
    c.dm_write(FRAME_DEFAULT + 3, 0.25f32.to_bits()).unwrap();
    let mut m = SyModel::new(1);
    assert!(m.pass(&mut c).1);
    assert_eq!(m.frames()[0], [0, 0], "default tap: words 0 and 1 only");
    m.sy_slots = 3;
    assert!(m.pass(&mut c).1);
    assert_eq!(m.frames()[0], [0.5f32.to_bits(), 0.25f32.to_bits()]);
}

#[test]
fn tap_layers_records_words_2_to_5_only_when_enabled() {
    let mut c = core_with_rti_vectors();
    c.dm_write(FRAME_DEFAULT + 2, 0.25f32.to_bits()).unwrap();
    c.dm_write(FRAME_DEFAULT + 3, (-0.25f32).to_bits()).unwrap();
    c.dm_write(FRAME_DEFAULT + 4, 0.75f32.to_bits()).unwrap();
    c.dm_write(FRAME_DEFAULT + 5, (-0.75f32).to_bits()).unwrap();
    let mut m = SyModel::new(2);
    assert!(m.pass(&mut c).1);
    assert!(m.layer_frames(0).is_empty() && m.layer_frames(1).is_empty());
    m.tap_layers = true;
    assert!(m.pass(&mut c).1);
    assert_eq!(
        m.layer_frames(0),
        &[
            [0.25f32.to_bits(), (-0.25f32).to_bits()],
            [0.25f32.to_bits(), (-0.25f32).to_bits()]
        ]
    );
    assert_eq!(
        m.layer_frames(1),
        &[
            [0.75f32.to_bits(), (-0.75f32).to_bits()],
            [0.75f32.to_bits(), (-0.75f32).to_bits()]
        ]
    );
    assert!(m.layer_frames(2).is_empty());
}

#[test]
fn a_live_model_paces_the_same_per_pass_whatever_its_interrupt_count() {
    for (isrs, switch_at, pace) in [(1, BOOT_LOG_FEEDS / 2, 2), (2, BOOT_LOG_FEEDS, 1)] {
        let mut m = SyModel::new(isrs).live_with(false);
        m.feeds = switch_at - 1;
        assert_eq!(m.effective_pace(), 0, "isrs={isrs}: still the boot burst");
        m.feeds = switch_at;
        assert_eq!(m.effective_pace(), pace, "isrs={isrs}");
    }
    assert_eq!(SyModel::new(1).live_with(true).effective_pace(), 0);
}
