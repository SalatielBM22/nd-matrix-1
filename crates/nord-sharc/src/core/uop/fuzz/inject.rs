//! Events injected at a step boundary, the same on both cores: a latched interrupt, an `IRPTL` or
//! `IMASK` write, a timer started or restarted, an interrupt scheduled a few cycles ahead.
//!
//! OWNER: W3-FUZZ. The interrupts of `events.rs` are scheduled before the run (`schedule_interrupt`
//! at a drawn cycle) or raised by the compute itself. A host that latches an interrupt, writes the
//! interrupt registers or restarts the timer between two slices hits the engine at a step boundary
//! it did not choose: the block that ends there, the room it computed, the deadline `irq.due` that
//! the event poked. A plan built by [`random_plan`] cuts the run into short slices and puts such
//! events between them.
use super::scenario::Step;
use crate::core::uop::verify::gen::Rng;
use crate::core::Core;

/// Universal register codes of the system registers written here. VERIFIED: PRM register codes as
/// the timer tests of `core/timer.rs` use them (`0x6F` TCOUNT, `0x6E` TPERIOD, `0x74` MODE2) and the
/// vector tests (`0x7A` IRPTL, `0x7B` IMASK).
const TPERIOD: u8 = 0x6E;
const TCOUNT: u8 = 0x6F;
const MODE2: u8 = 0x74;
const IRPTL: u8 = 0x7A;
const IMASK: u8 = 0x7B;
/// MODE2 bit 5: core timer enable (`core/timer.rs::TIMEN`).
const TIMEN: u32 = 1 << 5;

/// One event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inject {
    /// Latch interrupt `vector` (`Core::raise_interrupt`: the latch of IRPTL or LIRPTL).
    Raise(u8),
    /// Write the `IRPTL` register.
    Irptl(u32),
    /// Write the `IMASK` register.
    Imask(u32),
    /// Load `TPERIOD` and `TCOUNT` and set `MODE2.TIMEN`: the timer expires `count` cycles after
    /// the two-cycle start latency and every `period + 1` cycles after that, latching `TMZHI`.
    Timer { period: u32, count: u32 },
    /// Schedule `vector` this many cycles ahead of the core clock.
    Ahead { cycles: u64, vector: u8 },
}

impl Inject {
    /// Applies the event to `c`.
    pub(super) fn apply(&self, c: &mut Core) {
        match *self {
            Inject::Raise(v) => {
                c.raise_interrupt(v);
            }
            Inject::Irptl(v) => c.write_ureg(IRPTL, v),
            Inject::Imask(v) => c.write_ureg(IMASK, v),
            Inject::Timer { period, count } => {
                c.write_ureg(TPERIOD, period);
                c.write_ureg(TCOUNT, count);
                let mode2 = c.read_ureg(MODE2);
                c.write_ureg(MODE2, mode2 | TIMEN);
            }
            Inject::Ahead { cycles, vector } => c.schedule_interrupt(c.cycles() + cycles, vector),
        }
    }

    /// A random event. `IMASK` keeps the four arithmetic-exception vectors masked (bits 23 to 26),
    /// as the other event cases do: unmasked, a random state raises one every few steps and no case
    /// would get past the interpreter. ASSUMED: the mix is a plain one; the per-kind counts of the
    /// tests below show every event is injected.
    pub(super) fn random(rng: &mut Rng, vectors: &[u8]) -> Inject {
        match rng.below(6) {
            0 | 1 => Inject::Raise(rng.pick(vectors)),
            2 => Inject::Irptl(rng.next_u32() & 0x0001_FFF0),
            3 => Inject::Imask(rng.next_u32() & !(0xF << 23)),
            4 => Inject::Timer {
                period: 2 + rng.below(30),
                count: 1 + rng.below(20),
            },
            _ => Inject::Ahead {
                cycles: 1 + u64::from(rng.below(12)),
                vector: rng.pick(vectors),
            },
        }
    }
}

/// A plan of `total` steps cut into slices of 1 to `longest` steps (a slice of 1 step is the
/// narrowest cut: every block that crosses the boundary exits at the next uop), with an event
/// between two slices with probability `events` in 256.
pub(super) fn random_plan(
    rng: &mut Rng,
    total: u64,
    longest: u32,
    events: u32,
    vectors: &[u8],
) -> Vec<Step> {
    let (mut plan, mut left) = (Vec::new(), total);
    while left > 0 {
        let n = (1 + u64::from(rng.below(longest))).min(left);
        plan.push(Step::Run(n));
        left -= n;
        if left > 0 && rng.below(256) < events {
            plan.push(Step::Inject(Inject::random(rng, vectors)));
        }
    }
    plan
}

/// The steps a plan runs.
pub(super) fn steps_of(plan: &[Step]) -> u64 {
    plan.iter()
        .map(|s| if let Step::Run(n) = s { *n } else { 0 })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_runs_exactly_the_steps_asked_in_slices_no_longer_than_the_bound() {
        let mut rng = Rng::new(3);
        for total in [1, 2, 17, 90] {
            let plan = random_plan(&mut rng, total, 5, 128, &[4, 9]);
            assert_eq!(steps_of(&plan), total);
            assert!(plan
                .iter()
                .all(|s| !matches!(s, Step::Run(n) if *n == 0 || *n > 5)));
            // an event never ends the plan and never follows another event
            assert!(!matches!(plan.last(), Some(Step::Inject(_))));
            assert!(plan
                .windows(2)
                .all(|w| !(matches!(w[0], Step::Inject(_)) && matches!(w[1], Step::Inject(_)))));
        }
        let all: Vec<_> = (0..400)
            .flat_map(|_| random_plan(&mut rng, 30, 3, 200, &[4, 9]))
            .filter_map(|s| {
                if let Step::Inject(e) = s {
                    Some(e)
                } else {
                    None
                }
            })
            .collect();
        for want in [
            |e: &Inject| matches!(e, Inject::Raise(_)),
            |e: &Inject| matches!(e, Inject::Irptl(_)),
            |e: &Inject| matches!(e, Inject::Imask(_)),
            |e: &Inject| matches!(e, Inject::Timer { .. }),
            |e: &Inject| matches!(e, Inject::Ahead { .. }),
        ] {
            assert!(all.iter().any(want), "an event kind was never drawn");
        }
        assert!(all
            .iter()
            .all(|e| !matches!(e, Inject::Imask(m) if m >> 23 & 0xF != 0)));
    }

    #[test]
    fn each_event_reaches_the_state_the_comparator_reads() {
        use crate::core::uop::verify::compare::exact_diff;
        let fresh = || Core::new(&[]);
        let base = fresh();
        for e in [
            Inject::Raise(9),
            Inject::Irptl(0x1230),
            Inject::Imask(0x00AA_0000),
            Inject::Timer {
                period: 7,
                count: 3,
            },
            Inject::Ahead {
                cycles: 5,
                vector: 11,
            },
        ] {
            let mut c = fresh();
            e.apply(&mut c);
            assert!(
                exact_diff(&base, &c).is_some(),
                "{e:?} changed nothing the comparator reads"
            );
            let mut twin = fresh();
            e.apply(&mut twin);
            assert_eq!(exact_diff(&twin, &c), None, "{e:?} is deterministic");
        }
    }
}
