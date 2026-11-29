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
//!
//! The ARM rows prove ARM-tier equality only where the host ARM reports tier statistics (`Arm0`).
//! The scripted `EchoArm` of the synthetic world has none: the row then exercises the SHARC tier
//! only, and its note says "host ARM has no tiers" (see `docs/research/golden-audio.md` s. 5).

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
    for t in EngineTiers::all().into_iter().skip(1) {
        let mut note = String::new();
        let result = match t.check() {
            Err(why) => RowResult::Skipped(why),
            Ok(()) => match run_engine(world, sc, ticks, t) {
                Err(e) => RowResult::Failed(e),
                Ok(o) => {
                    note = format!(
                        "uop steps {:.0}%, sb entries {}",
                        o.uop_share * 100.0,
                        o.sb_enters.map_or("n/a".into(), |n| n.to_string())
                    );
                    if t.arm != ArmTier::Baseline && o.sb_enters.is_none() {
                        note += " (host ARM has no tiers: only the SHARC side is exercised)";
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

/// A tier that was asked for but did nothing proves nothing by being equal: no uop step on the
/// SHARC side, or a host ARM that reports tier statistics (`sb_enters` is `Some`) and entered no
/// superblock. A host ARM without tiers (`None`, the scripted `EchoArm`) cannot be checked this
/// way; the row note says so, and ARM-tier equality then needs a real `Arm0`.
fn unexercised(t: EngineTiers, o: &Outcome) -> Option<String> {
    if t.sharc != SharcTier::Interp && o.uop_share <= 0.0 {
        return Some(format!(
            "{t}: no SHARC step ran on the uop engine, equality would be vacuous"
        ));
    }
    (t.arm != ArmTier::Baseline && o.sb_enters == Some(0))
        .then(|| format!("{t}: ARM0 entered no superblock, equality would be vacuous"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::scenario::find;
    use crate::golden::synth::SynthWorld;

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
    fn an_arm_tier_that_entered_no_superblock_is_not_counted_as_equal() {
        let base = run_engine(
            &SynthWorld,
            find("pno-key").unwrap(),
            40,
            EngineTiers::BASELINE,
        )
        .unwrap();
        let sb = EngineTiers {
            arm: ArmTier::Superblock,
            ..EngineTiers::BASELINE
        };
        let with = |sb_enters| Outcome {
            sb_enters,
            ..base.clone()
        };
        assert!(unexercised(sb, &with(Some(0)))
            .unwrap()
            .contains("no superblock"));
        assert_eq!(unexercised(sb, &with(Some(3))), None, "it ran");
        assert_eq!(
            unexercised(sb, &with(None)),
            None,
            "no tiers to count (EchoArm)"
        );
        // the baseline ARM is not asked to enter anything
        assert_eq!(unexercised(EngineTiers::BASELINE, &with(Some(0))), None);
    }

    #[test]
    fn the_report_says_when_the_arm_tier_could_not_be_exercised() {
        let rep = run_matrix(&SynthWorld, find("pno-key").unwrap(), 60, 1);
        let sb = rep
            .rows
            .iter()
            .find(|r| r.label == "engine arm=sb sharc=interp")
            .unwrap();
        assert_eq!(sb.result, RowResult::Equal);
        assert!(sb.note.contains("host ARM has no tiers"), "{}", sb.note);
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
