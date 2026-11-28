//! Alternation of the contenders of `lle-gates`: round by round every engine runs once, so slow
//! drift of the host (thermal state, other processes) hits all of them alike. Round 0 is the
//! warm-up and is discarded. The background load is sampled before the whole measurement, before
//! every run (this process idle), DURING every run (system CPU counters minus this process's own
//! CPU time) and after it. A run that panics is a failed row, never a lost report.

use crate::load::{During, LoadLog, Mark};
use nord_sharc::runner::uop_report::UopReport;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// What one run of one contender observed.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    /// Wall microseconds of every measured pass or tick of the run.
    pub us: Vec<f64>,
    /// Thread CPU microseconds of the same (wall where the platform has no thread counter).
    pub cpu_us: Vec<f64>,
    /// Steps of every measured pass (SHARC); empty where the loop does not count them.
    pub steps: Vec<u64>,
    /// Counters of the measured passes of a uop engine.
    pub counters: Option<UopReport>,
    /// Every pass returned to its poll loop (SHARC) or stopped on its budget (ARM).
    pub steady: bool,
    /// Hash of the end state (and, for ARM, the message digest): equal engines must agree.
    pub fingerprint: Option<u64>,
    /// ARM: the ticks in which no trace was built (the tier's steady state), when it has traces.
    pub steady_us: Option<Vec<f64>>,
}

/// Why a contender has no run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunError {
    /// The engine cannot run in this build or with these inputs (no AOT tag, feature off): not a
    /// failure of exactness.
    Unavailable(String),
    /// It was asked to run and failed (boot or arming error, panic, a stop that is not the budget).
    Broken(String),
}

impl From<String> for RunError {
    fn from(s: String) -> Self {
        RunError::Broken(s)
    }
}

/// One engine or tier under test.
pub struct Contender {
    pub label: String,
    /// `false` for an engine whose run is not a timing (the checked engine allocates).
    pub timed: bool,
    pub run: Box<dyn FnMut() -> Result<Sample, RunError>>,
}

/// The measured runs of one contender.
#[derive(Clone, Debug, Default)]
pub struct Series {
    pub label: String,
    pub timed: bool,
    pub runs: Vec<Sample>,
    /// Background load of each measured run: the higher of the idle window before it and the
    /// load observed during it (`None` when either is unknown).
    pub load: Vec<Option<f64>>,
    /// Why there are no (more) runs.
    pub failure: Option<RunError>,
}

impl Series {
    /// The failure text, whichever kind.
    pub fn error(&self) -> Option<&str> {
        match self.failure.as_ref()? {
            RunError::Unavailable(s) | RunError::Broken(s) => Some(s),
        }
    }

    /// Whether the series failed for a reason other than being unavailable.
    pub fn broken(&self) -> bool {
        matches!(self.failure, Some(RunError::Broken(_)))
    }
}

/// All series and the load log of one measurement.
#[derive(Clone, Debug, Default)]
pub struct Measured {
    pub series: Vec<Series>,
    pub load: LoadLog,
}

/// How the background load is observed.
pub struct Meter<'a> {
    /// Load over an idle window (nothing of ours runs); percent.
    pub idle: &'a dyn Fn() -> Option<f64>,
    /// Starts watching the system counters around a run.
    pub begin: &'a dyn Fn() -> Mark,
    /// Load by other processes since `begin`.
    pub end: &'a dyn Fn(Mark) -> During,
}

fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    let s = p
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()));
    format!("panicked: {}", s.unwrap_or_else(|| "unknown".into()))
}

/// `rounds` measured rounds after one discarded warm-up round.
pub fn alternate(contenders: &mut [Contender], rounds: usize, meter: &Meter) -> Measured {
    let mut m = Measured {
        series: contenders
            .iter()
            .map(|c| Series {
                label: c.label.clone(),
                timed: c.timed,
                ..Series::default()
            })
            .collect(),
        load: LoadLog {
            before: (meter.idle)(),
            ..LoadLog::default()
        },
    };
    for round in 0..=rounds {
        for (c, s) in contenders.iter_mut().zip(m.series.iter_mut()) {
            if s.failure.is_some() {
                continue;
            }
            let idle = (meter.idle)();
            let mark = (meter.begin)();
            let outcome = catch_unwind(AssertUnwindSafe(|| (c.run)()))
                .unwrap_or_else(|p| Err(RunError::Broken(panic_text(p))));
            let during = (meter.end)(mark);
            // an interval the counters cannot resolve is covered by the idle windows around it
            let load = match during {
                During::Pct(p) => idle.map(|i| i.max(p)),
                During::TooShort => idle,
                During::Unavailable => None,
            };
            match outcome {
                Err(e) => s.failure = Some(e),
                Ok(_) if round == 0 => {}
                Ok(sample) => {
                    s.runs.push(sample);
                    s.load.push(load);
                    m.load.runs.push(load);
                }
            }
        }
    }
    m.load.after = (meter.idle)();
    m
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A meter that reports the same idle and during-run load every time.
    pub fn flat(idle: Option<f64>, during: During) -> impl Fn() -> Option<f64> {
        let _ = during;
        move || idle
    }

    /// Runs `alternate` with fixed loads.
    pub fn alternate_flat(
        cs: &mut [Contender],
        rounds: usize,
        idle: Option<f64>,
        during: During,
    ) -> Measured {
        let idle_fn = flat(idle, during);
        let end = move |_m: Mark| during;
        let begin = Mark::default;
        alternate(
            cs,
            rounds,
            &Meter {
                idle: &idle_fn,
                begin: &begin,
                end: &end,
            },
        )
    }

    /// A contender that logs its label and returns the next of `us` as a one-sample run.
    pub fn scripted(label: &str, us: Vec<f64>, log: Rc<RefCell<Vec<String>>>) -> Contender {
        let (name, mut it) = (label.to_string(), us.into_iter());
        Contender {
            label: label.into(),
            timed: true,
            run: Box::new(move || {
                log.borrow_mut().push(name.clone());
                let v = it.next().ok_or("script exhausted".to_string())?;
                Ok(Sample {
                    us: vec![v],
                    cpu_us: vec![v],
                    steady: true,
                    ..Sample::default()
                })
            }),
        }
    }

    #[test]
    fn engines_alternate_round_by_round_and_the_first_round_is_discarded() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut cs = vec![
            scripted("a", vec![1.0, 2.0, 3.0], log.clone()),
            scripted("b", vec![10.0, 20.0, 30.0], log.clone()),
        ];
        let m = alternate_flat(&mut cs, 2, Some(1.0), During::Pct(2.0));
        assert_eq!(*log.borrow(), ["a", "b", "a", "b", "a", "b"]);
        let a: Vec<f64> = m.series[0].runs.iter().map(|r| r.us[0]).collect();
        assert_eq!(a, [2.0, 3.0], "the warm-up value 1.0 is dropped");
        assert_eq!(
            m.series[1].load,
            vec![Some(2.0); 2],
            "the higher of idle and during"
        );
        assert_eq!(m.load.runs.len(), 4);
        assert_eq!((m.load.before, m.load.after), (Some(1.0), Some(1.0)));
    }

    #[test]
    fn a_failing_contender_stops_running_and_keeps_its_reason_while_the_others_go_on() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut cs = vec![
            scripted("a", vec![1.0], log.clone()), // exhausted in round 1
            scripted("b", vec![1.0, 2.0, 3.0], log.clone()),
        ];
        let m = alternate_flat(&mut cs, 2, None, During::Unavailable);
        assert_eq!(m.series[0].error(), Some("script exhausted"));
        assert!(m.series[0].broken() && m.series[0].runs.is_empty());
        assert_eq!(m.series[1].runs.len(), 2);
        assert_eq!(log.borrow().iter().filter(|l| *l == "a").count(), 2);
        assert!(
            !m.load.valid(25.0),
            "an unknown load invalidates the timings"
        );
    }

    #[test]
    fn a_panic_is_a_broken_row_and_an_unavailable_engine_is_not() {
        let mut cs = vec![
            Contender {
                label: "boom".into(),
                timed: true,
                run: Box::new(|| panic!("stop was Fault, not the budget")),
            },
            Contender {
                label: "native".into(),
                timed: true,
                run: Box::new(|| Err(RunError::Unavailable("feature off".into()))),
            },
        ];
        let m = alternate_flat(&mut cs, 1, Some(1.0), During::Pct(1.0));
        assert!(m.series[0].broken());
        assert!(m.series[0]
            .error()
            .unwrap()
            .contains("panicked: stop was Fault"));
        assert!(!m.series[1].broken() && m.series[1].error() == Some("feature off"));
    }

    #[test]
    fn the_load_of_a_run_combines_the_idle_window_and_what_the_counters_saw() {
        let run = |idle, during| {
            let log = Rc::new(RefCell::new(Vec::new()));
            let mut cs = vec![scripted("a", vec![1.0, 2.0], log)];
            alternate_flat(&mut cs, 1, idle, during).series[0]
                .load
                .clone()
        };
        assert_eq!(
            run(Some(1.0), During::Unavailable),
            vec![None],
            "no counters: unknown"
        );
        assert_eq!(
            run(None, During::Pct(5.0)),
            vec![None],
            "no idle sample: unknown"
        );
        assert_eq!(
            run(Some(3.0), During::Pct(1.0)),
            vec![Some(3.0)],
            "the higher one"
        );
        assert_eq!(
            run(Some(3.0), During::TooShort),
            vec![Some(3.0)],
            "too short: the idle windows speak"
        );
    }
}
