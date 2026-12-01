//! The tier-equivalence matrix: one scenario, every execution combination this build can run,
//! one answer. The reference is the baseline engine run (interpreter on both sides, `AudioBus`).
//! Every other row must reproduce its per-chip digests, host digest and engine state digest bit
//! for bit; a row that cannot run is listed with the reason, never dropped.
//!
//! | Row | What changes against the reference |
//! |---|---|
//! | `engine arm=.. sharc=..` | ARM0 tier (baseline, sb, sb-native) and SHARC tier (interp, uop, uop-native) |
//! | `replay bus=audio-bus` | the recorded ARM message stream on a plain `AudioBus` |
//! | `replay bus=threaded threads=n` | the same stream on `ThreadedBus`, 1..=N threads |

use super::pin::{diff, ScenarioPin};
use super::run::{replay, run_engine, BusKind, Outcome};
use super::scenario::Scenario;
use super::world::World;
use crate::tiers::{ArmTier, EngineTiers, SharcTier};

/// One combination and what came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub result: RowResult,
    /// What the tier really did (`uop steps 97%, sb entries 12`), empty for the replays.
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RowResult {
    /// Digests equal the reference.
    Equal,
    /// Not run, and why (a feature or a node type the build or world lacks).
    Skipped(String),
    /// Ran and differed; one line per difference.
    Differs(Vec<String>),
    /// Ran and failed (an engine fault).
    Failed(String),
}

/// Every row for one scenario, plus the reference outcome.
#[derive(Clone, Debug)]
pub struct Report {
    pub scenario: &'static str,
    pub ticks: u64,
    pub reference: Option<Outcome>,
    pub rows: Vec<Row>,
}

impl Report {
    /// `true` when every row that ran was equal (a skipped row is not a failure).
    pub fn ok(&self) -> bool {
        self.reference.is_some()
            && self
                .rows
                .iter()
                .all(|r| matches!(r.result, RowResult::Equal | RowResult::Skipped(_)))
    }

    pub fn ran(&self) -> Vec<&str> {
        let ran = |r: &&Row| !matches!(r.result, RowResult::Skipped(_));
        self.rows
            .iter()
            .filter(ran)
            .map(|r| r.label.as_str())
            .collect()
    }

    pub fn skipped(&self) -> Vec<(&str, &str)> {
        self.rows
            .iter()
            .filter_map(|r| match &r.result {
                RowResult::Skipped(why) => Some((r.label.as_str(), why.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Text for the console: the combinations run, the ones skipped, then any difference.
    pub fn render(&self) -> String {
        let mut s = format!("{} @ {} ticks\n", self.scenario, self.ticks);
        if let Some(o) = &self.reference {
            for (name, d) in &o.pin.streams {
                let kind = if d.silent() { "silent" } else { "driven" };
                s += &format!("  {name:<5} {kind} {}\n", d.text());
            }
        }
        if let Some(o) = &self.reference {
            let posts: Vec<String> = o
                .names
                .iter()
                .zip(&o.posts)
                .map(|(n, p)| format!("{n}={}", p.len()))
                .collect();
            s += &format!("  ARM messages accepted: {}\n", posts.join(" "));
        }
        for r in &self.rows {
            let verdict = match &r.result {
                RowResult::Equal => "equal".to_string(),
                RowResult::Skipped(why) => format!("SKIPPED ({why})"),
                RowResult::Differs(d) => format!("DIFFERS\n      {}", d.join("\n      ")),
                RowResult::Failed(e) => format!("FAILED: {e}"),
            };
            let note = if r.note.is_empty() {
                String::new()
            } else {
                format!(" [{}]", r.note)
            };
            s += &format!("  {:<34} {verdict}{note}\n", r.label);
        }
        s
    }
}

fn engine_label(t: EngineTiers) -> String {
    format!("engine {t}")
}

/// Runs the matrix for `sc`. `max_threads` bounds the `ThreadedBus` rows (1..=max).
pub fn run_matrix(world: &dyn World, sc: &Scenario, ticks: u64, max_threads: usize) -> Report {
    run_matrix_rows(world, sc, ticks, max_threads, true)
}

/// [`run_matrix`] with the engine tier rows optional (`engine_rows`): the bus replay rows always
/// run. The firmware test turns the tier rows off for all but one scenario, because they cost a
/// full engine run each.
pub fn run_matrix_rows(
    world: &dyn World,
    sc: &Scenario,
    ticks: u64,
    max_threads: usize,
    engine_rows: bool,
) -> Report {
    let mut rep = Report {
        scenario: sc.name,
        ticks,
        reference: None,
        rows: Vec::new(),
    };
    let reference = match run_engine(world, sc, ticks, EngineTiers::BASELINE) {
        Ok(o) => o,
        Err(e) => {
            rep.rows.push(Row {
                label: engine_label(EngineTiers::BASELINE),
                result: RowResult::Failed(e),
                note: String::new(),
            });
            return rep;
        }
    };
    let mut rows = Vec::new();
    // every combination of the grid, so a tier this build lacks is listed as skipped with the
    // feature it needs, never dropped; `check` says which ones this build can run
    let grid = if engine_rows {
        EngineTiers::all()
    } else {
        Vec::new()
    };
    for t in grid.into_iter().skip(1) {
        let mut note = String::new();
        let result = match t.check() {
            Err(why) => RowResult::Skipped(why),
            Ok(()) if t.sharc != SharcTier::Interp && uop_free(&reference.names) => {
                RowResult::Skipped(format!(
                    "{t}: every loaded chip is SY or SMP, which run `SyModel::pass` and have no uop path"
                ))
            }
            Ok(()) => match run_engine(world, sc, ticks, t) {
                Err(e) => RowResult::Failed(e),
                Ok(o) => {
                    note = format!(
                        "uop steps {:.0}%, sb entries {}",
                        o.uop_share * 100.0,
                        o.sb_enters.map_or("n/a".into(), |n| n.to_string())
                    );
                    if t.arm != ArmTier::Baseline && o.sb_enters.is_none() {
                        note += ", ARM tier not exercised: this host has no tiers";
                    }
                    if t.arm == ArmTier::Native {
                        let on = o
                            .native_active
                            .map_or("n/a", |a| if a { "yes" } else { "no" });
                        note += &format!(", native code active {on}");
                    }
                    match unexercised(t, &o) {
                        Some(why) => RowResult::Failed(why),
                        None => verdict(&reference.pin, &o.pin),
                    }
                }
            },
        };
        rows.push(Row {
            label: engine_label(t),
            result,
            note,
        });
    }
    let n_nodes = reference.names.len().max(1);
    let mut kinds = vec![BusKind::Single];
    kinds.extend((1..=max_threads.clamp(1, n_nodes)).map(BusKind::Threads));
    for kind in kinds {
        let result = match replay(world, sc, &reference, kind) {
            Err(why) if why.starts_with(super::NO_SEND_NODES) => RowResult::Skipped(why),
            Err(e) => RowResult::Failed(e),
            Ok(streams) => {
                let got = ScenarioPin {
                    streams,
                    ..reference.pin.clone()
                };
                verdict(&reference.pin, &got)
            }
        };
        rows.push(Row {
            label: format!("replay {}", kind.label()),
            result,
            note: String::new(),
        });
    }
    rep.reference = Some(reference);
    rep.rows = rows;
    rep
}

fn verdict(want: &ScenarioPin, got: &ScenarioPin) -> RowResult {
    let d = diff(want, got);
    if d.is_empty() {
        RowResult::Equal
    } else {
        RowResult::Differs(d)
    }
}

/// Chips that run `SyModel::pass` (`SyNode`): the uop engine never steps them.
const NO_UOP_NODES: [&str; 2] = ["sy", "smp"];

/// `true` when every node of the run is a chip without a uop path, so a uop tier row could only
/// ever be vacuous. A scenario that also loads FX or a tone chip keeps its uop rows.
fn uop_free(names: &[String]) -> bool {
    !names.is_empty()
        && names
            .iter()
            .all(|n| NO_UOP_NODES.contains(&n.as_str()) || n == "host")
}

/// A SHARC tier that was asked for but ran no uop step proves nothing by being equal.
///
/// The same holds for ARM0: a host that has tiers (`sb_enters` is `Some`) and never entered a
/// superblock ran the interpreter. A host without tiers (`None`, the scripted ARMs of the
/// synthetic world) cannot show ARM-tier equality at all; the row says so in its note.
fn unexercised(t: EngineTiers, o: &Outcome) -> Option<String> {
    if t.sharc != SharcTier::Interp && o.uop_share <= 0.0 {
        return Some(format!(
            "{t}: no SHARC step ran on the uop engine, equality would be vacuous"
        ));
    }
    (t.arm != ArmTier::Baseline && o.sb_enters == Some(0))
        .then(|| format!("{t}: ARM0 never entered a superblock, equality would be vacuous"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::scenario::find;
    use crate::golden::synth::SynthWorld;

    #[test]
    fn a_run_of_only_sy_and_smp_has_no_uop_rows_to_fail() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(uop_free(&v(&["sy", "host"])));
        assert!(uop_free(&v(&["smp", "host"])));
        assert!(uop_free(&v(&["sy", "smp"])));
        assert!(
            !uop_free(&v(&["sy", "fx1", "fx2", "host"])),
            "FX has a uop path"
        );
        assert!(!uop_free(&v(&["pno1", "host"])));
        assert!(!uop_free(&[]), "an empty run is not a skip");
    }

    #[test]
    fn a_tier_that_never_ran_is_not_counted_as_equal() {
        let o = run_engine(
            &SynthWorld,
            find("pno-key").unwrap(),
            80,
            EngineTiers::BASELINE,
        )
        .unwrap();
        let uop = EngineTiers {
            sharc: SharcTier::Uop,
            ..EngineTiers::BASELINE
        };
        // the baseline run took every step on the interpreter: asking for uop proves nothing
        assert!(unexercised(uop, &o).unwrap().contains("vacuous"));
        assert_eq!(unexercised(EngineTiers::BASELINE, &o), None);
        let ran = run_engine(&SynthWorld, find("pno-key").unwrap(), 80, uop).unwrap();
        assert_eq!(unexercised(uop, &ran), None);
    }

    #[test]
    fn an_arm_tier_that_never_entered_a_superblock_is_not_counted_as_equal() {
        let sb = EngineTiers {
            arm: ArmTier::Superblock,
            ..EngineTiers::BASELINE
        };
        let mut o = run_engine(
            &SynthWorld,
            find("idle").unwrap(),
            20,
            EngineTiers::BASELINE,
        )
        .unwrap();
        assert_eq!(o.sb_enters, None, "the scripted ARM has no tiers");
        assert_eq!(
            unexercised(sb, &o),
            None,
            "nothing to check on a host without tiers"
        );
        o.sb_enters = Some(0);
        assert!(unexercised(sb, &o)
            .unwrap()
            .contains("never entered a superblock"));
        o.sb_enters = Some(7);
        assert_eq!(unexercised(sb, &o), None);
        assert_eq!(unexercised(EngineTiers::BASELINE, &o), None);
        // and the synthetic report says that its ARM rows prove nothing about ARM0
        let rep = run_matrix(&SynthWorld, find("idle").unwrap(), 40, 1);
        let row = rep
            .rows
            .iter()
            .find(|r| r.label == "engine arm=sb sharc=interp")
            .unwrap();
        assert!(row.note.contains("ARM tier not exercised"), "{}", row.note);
    }

    #[test]
    fn replay_only_runs_list_no_engine_rows() {
        let rep = run_matrix_rows(&SynthWorld, find("pno-key").unwrap(), 40, 2, false);
        assert!(rep.ok());
        assert!(
            rep.rows.iter().all(|r| r.label.starts_with("replay")),
            "{:?}",
            rep.ran()
        );
        assert!(!rep.rows.is_empty());
    }

    #[test]
    fn the_grid_agrees_with_what_the_build_can_run() {
        let rep = run_matrix(&SynthWorld, find("idle").unwrap(), 30, 1);
        let ran: Vec<_> = rep
            .ran()
            .into_iter()
            .filter(|l| l.starts_with("engine"))
            .collect();
        let want: Vec<String> = EngineTiers::all_available()
            .iter()
            .filter(|t| **t != EngineTiers::BASELINE)
            .map(|t| format!("engine {t}"))
            .collect();
        assert_eq!(ran, want);
    }

    #[test]
    fn a_report_says_what_ran_what_was_skipped_and_when_it_is_not_ok() {
        let mut rep = run_matrix(&SynthWorld, find("org-key").unwrap(), 80, 2);
        assert!(rep.ok());
        let (ran, skipped) = (rep.ran().len(), rep.skipped().len());
        assert_eq!(ran + skipped, rep.rows.len());
        let text = rep.render();
        assert!(
            text.starts_with("org-key @ 80 ticks\n") && text.contains("driven"),
            "{text}"
        );
        rep.rows[0].result = RowResult::Differs(vec!["host: pinned x".into()]);
        assert!(!rep.ok() && rep.render().contains("DIFFERS\n      host: pinned x"));
        rep.rows[0].result = RowResult::Failed("boom".into());
        assert!(!rep.ok() && rep.render().contains("FAILED: boom"));
        rep.reference = None;
        assert!(!rep.ok());
    }

    #[test]
    fn thread_rows_stop_at_the_number_of_chips() {
        let rep = run_matrix(&SynthWorld, find("org-key").unwrap(), 60, 16);
        let threaded = rep
            .rows
            .iter()
            .filter(|r| r.label.contains("threaded"))
            .count();
        assert_eq!(threaded, 2, "org2 and fx1 are two nodes");
    }
}
