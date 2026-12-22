//! Events and the state they fold into. A run's state is never stored: it is computed from its events.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type StepId = String;

/// Whether running a step's effect twice is the same as running it once (RFC 0312 §4.2). A load keyed by its run id
/// and a publish by rename are; an append or a notification is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Idempotent,
    NotIdempotent,
}

/// One step of a run, as the run was created. The command is what a process executor runs; other executors may
/// read it differently.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepDef {
    pub id: StepId,
    pub kind: Kind,
    #[serde(default)]
    pub needs: Vec<StepId>,
    /// Why the step is paused before the run starts (a schema change waiting for its proposal, RFC 0260).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
}

/// The key an executor de-duplicates on: one attempt of one step of one run.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key {
    pub run: String,
    pub step: StepId,
    pub attempt: u32,
}

impl Key {
    pub fn new(run: &str, step: &str, attempt: u32) -> Self {
        Key {
            run: run.into(),
            step: step.into(),
            attempt,
        }
    }
    /// The key as one path-safe word: `<run>.<step>.<attempt>`.
    pub fn text(&self) -> String {
        format!("{}.{}.{}", self.run, self.step, self.attempt)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    RunCreated {
        run: String,
        steps: Vec<StepDef>,
        max_attempts: u32,
    },
    /// Written before the executor is asked to start the attempt.
    Intent {
        key: Key,
    },
    /// The executor has the attempt.
    Started {
        key: Key,
    },
    Finished {
        key: Key,
        outcome: Outcome,
    },
    /// The executor no longer has the attempt and it left no outcome.
    Lost {
        key: Key,
    },
    Skipped {
        run: String,
        step: StepId,
        reason: String,
    },
    Paused {
        run: String,
        step: StepId,
        reason: String,
    },
    RunFinished {
        run: String,
        status: RunStatus,
    },
}

impl Event {
    /// The run an event belongs to.
    pub fn run(&self) -> &str {
        match self {
            Event::RunCreated { run, .. }
            | Event::Skipped { run, .. }
            | Event::Paused { run, .. }
            | Event::RunFinished { run, .. } => run,
            Event::Intent { key }
            | Event::Started { key }
            | Event::Finished { key, .. }
            | Event::Lost { key } => &key.run,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", content = "detail", rename_all = "snake_case")]
pub enum StepState {
    Queued,
    /// An attempt was announced; the executor may or may not have it.
    Starting(u32),
    Running(u32),
    /// The attempt before this one was lost; this one is next.
    Retrying(u32),
    Succeeded(u32),
    Failed(u32, String),
    /// Lost and not retried: a step that is not idempotent, or out of attempts.
    Interrupted(u32),
    Skipped(String),
    Paused(String),
}

impl StepState {
    pub fn terminal(&self) -> bool {
        matches!(
            self,
            StepState::Succeeded(_)
                | StepState::Failed(..)
                | StepState::Interrupted(_)
                | StepState::Skipped(_)
                | StepState::Paused(_)
        )
    }
    /// A step whose downstream cannot run.
    pub fn blocks(&self) -> bool {
        self.terminal() && !matches!(self, StepState::Succeeded(_))
    }
    /// An attempt the executor has, or may have.
    pub fn in_flight(&self) -> bool {
        matches!(self, StepState::Starting(_) | StepState::Running(_))
    }
    /// One word for messages and status output.
    pub fn word(&self) -> &'static str {
        match self {
            StepState::Queued => "queued",
            StepState::Starting(_) => "starting",
            StepState::Running(_) => "running",
            StepState::Retrying(_) => "retrying",
            StepState::Succeeded(_) => "succeeded",
            StepState::Failed(..) => "failed",
            StepState::Interrupted(_) => "interrupted",
            StepState::Skipped(_) => "skipped",
            StepState::Paused(_) => "paused",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunState {
    /// In the order the run was created with; every step comes after the steps it needs.
    pub steps: Vec<StepDef>,
    pub max_attempts: u32,
    pub state: BTreeMap<StepId, StepState>,
    pub finished: Option<RunStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub runs: BTreeMap<String, RunState>,
}

/// An event that does not fit the state it arrives in. Never appended (rule 6); a log that holds one was written by
/// something else, and folding it stops with this error.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FoldError {
    #[error("run {0} already exists")]
    RunExists(String),
    #[error("run {run} is not valid: {why}")]
    InvalidRun { run: String, why: String },
    #[error("unknown run {0}")]
    UnknownRun(String),
    #[error("unknown step {step} in run {run}")]
    UnknownStep { run: String, step: String },
    #[error("{event} not allowed for {step} of run {run} in state {from}")]
    Transition {
        run: String,
        step: String,
        event: &'static str,
        from: String,
    },
    #[error("run {0} cannot finish: it is finished, or a step is not done")]
    RunNotDone(String),
}

/// Folds a whole log. The first event that does not fit stops it.
pub fn fold(events: &[Event]) -> Result<State, FoldError> {
    let mut s = State::default();
    for e in events {
        apply(&mut s, e)?;
    }
    Ok(s)
}

/// Applies one event. On an error the state is unchanged.
pub fn apply(s: &mut State, e: &Event) -> Result<(), FoldError> {
    match e {
        Event::RunCreated {
            run,
            steps,
            max_attempts,
        } => {
            if s.runs.contains_key(run) {
                return Err(FoldError::RunExists(run.clone()));
            }
            validate(run, steps, *max_attempts)?;
            let state = steps
                .iter()
                .map(|d| (d.id.clone(), StepState::Queued))
                .collect();
            s.runs.insert(
                run.clone(),
                RunState {
                    steps: steps.clone(),
                    max_attempts: *max_attempts,
                    state,
                    finished: None,
                },
            );
            Ok(())
        }
        Event::Intent { key } => set(s, key, "intent", StepState::Starting(key.attempt), |st| {
            (matches!(st, StepState::Queued) && key.attempt == 1)
                || matches!(st, StepState::Retrying(a) if *a == key.attempt)
        }),
        Event::Started { key } => set(
            s,
            key,
            "started",
            StepState::Running(key.attempt),
            |st| matches!(st, StepState::Starting(a) if *a == key.attempt),
        ),
        Event::Finished { key, outcome } => {
            let to = match outcome {
                Outcome::Succeeded => StepState::Succeeded(key.attempt),
                Outcome::Failed(m) => StepState::Failed(key.attempt, m.clone()),
            };
            set(
                s,
                key,
                "finished",
                to,
                |st| matches!(st, StepState::Starting(a) | StepState::Running(a) if *a == key.attempt),
            )
        }
        Event::Lost { key } => {
            let r = s
                .runs
                .get(&key.run)
                .ok_or_else(|| FoldError::UnknownRun(key.run.clone()))?;
            let d = r
                .steps
                .iter()
                .find(|d| d.id == key.step)
                .ok_or_else(|| unknown_step(&key.run, &key.step))?;
            let retry = d.kind == Kind::Idempotent && key.attempt < r.max_attempts;
            let to = if retry {
                StepState::Retrying(key.attempt + 1)
            } else {
                StepState::Interrupted(key.attempt)
            };
            set(
                s,
                key,
                "lost",
                to,
                |st| matches!(st, StepState::Starting(a) | StepState::Running(a) if *a == key.attempt),
            )
        }
        Event::Skipped { run, step, reason } => {
            set_queued(s, run, step, "skipped", StepState::Skipped(reason.clone()))
        }
        Event::Paused { run, step, reason } => {
            set_queued(s, run, step, "paused", StepState::Paused(reason.clone()))
        }
        Event::RunFinished { run, status } => {
            let r = s
                .runs
                .get_mut(run)
                .ok_or_else(|| FoldError::UnknownRun(run.clone()))?;
            if r.finished.is_some() || !r.state.values().all(StepState::terminal) {
                return Err(FoldError::RunNotDone(run.clone()));
            }
            r.finished = Some(*status);
            Ok(())
        }
    }
}

/// Checks events against a state without changing it: applies them to a copy of the runs they touch.
pub fn check(s: &State, events: &[Event]) -> Result<(), FoldError> {
    let touched: BTreeSet<&str> = events.iter().map(Event::run).collect();
    let mut scratch = State {
        runs: touched
            .iter()
            .filter_map(|r| s.runs.get(*r).map(|v| (r.to_string(), v.clone())))
            .collect(),
    };
    for e in events {
        apply(&mut scratch, e)?;
    }
    Ok(())
}

/// A run's steps must have unique ids, name only earlier steps as needs (so the list is in dependency order), and
/// allow at least one attempt.
pub fn validate(run: &str, steps: &[StepDef], max_attempts: u32) -> Result<(), FoldError> {
    let invalid = |why: String| FoldError::InvalidRun {
        run: run.into(),
        why,
    };
    if max_attempts == 0 {
        return Err(invalid("max_attempts is 0".into()));
    }
    let mut seen = BTreeSet::new();
    for d in steps {
        if let Some(u) = d.needs.iter().find(|u| !seen.contains(u.as_str())) {
            return Err(invalid(format!(
                "{} needs {u}, which is not an earlier step",
                d.id
            )));
        }
        if !seen.insert(d.id.as_str()) {
            return Err(invalid(format!("step {} twice", d.id)));
        }
    }
    Ok(())
}

fn unknown_step(run: &str, step: &str) -> FoldError {
    FoldError::UnknownStep {
        run: run.into(),
        step: step.into(),
    }
}

fn step_mut<'a>(s: &'a mut State, run: &str, step: &str) -> Result<&'a mut StepState, FoldError> {
    let r = s
        .runs
        .get_mut(run)
        .ok_or_else(|| FoldError::UnknownRun(run.into()))?;
    r.state.get_mut(step).ok_or_else(|| unknown_step(run, step))
}

fn set(
    s: &mut State,
    key: &Key,
    event: &'static str,
    to: StepState,
    allowed: impl Fn(&StepState) -> bool,
) -> Result<(), FoldError> {
    let st = step_mut(s, &key.run, &key.step)?;
    if !allowed(st) {
        return Err(FoldError::Transition {
            run: key.run.clone(),
            step: key.step.clone(),
            event,
            from: format!("{st:?}"),
        });
    }
    *st = to;
    Ok(())
}

fn set_queued(
    s: &mut State,
    run: &str,
    step: &str,
    event: &'static str,
    to: StepState,
) -> Result<(), FoldError> {
    let st = step_mut(s, run, step)?;
    if *st != StepState::Queued {
        return Err(FoldError::Transition {
            run: run.into(),
            step: step.into(),
            event,
            from: format!("{st:?}"),
        });
    }
    *st = to;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str, needs: &[&str]) -> StepDef {
        StepDef {
            id: id.into(),
            kind: Kind::Idempotent,
            needs: needs.iter().map(|s| s.to_string()).collect(),
            paused: None,
            command: vec![],
        }
    }

    #[test]
    fn a_run_must_list_its_steps_in_dependency_order() {
        let e = Event::RunCreated {
            run: "r".into(),
            steps: vec![step("b", &["a"]), step("a", &[])],
            max_attempts: 3,
        };
        assert!(matches!(fold(&[e]), Err(FoldError::InvalidRun { .. })));
    }

    #[test]
    fn an_impossible_transition_is_an_error_and_changes_nothing() {
        let mut s = fold(&[Event::RunCreated {
            run: "r".into(),
            steps: vec![step("a", &[])],
            max_attempts: 3,
        }])
        .unwrap();
        let before = s.clone();
        let e = Event::Finished {
            key: Key::new("r", "a", 1),
            outcome: Outcome::Succeeded,
        };
        assert!(matches!(
            apply(&mut s, &e),
            Err(FoldError::Transition { .. })
        ));
        assert_eq!(s, before);
        assert!(
            check(
                &s,
                &[
                    Event::Intent {
                        key: Key::new("r", "a", 1)
                    },
                    e.clone()
                ]
            )
            .is_ok()
        );
        assert!(
            check(
                &s,
                &[
                    Event::Intent {
                        key: Key::new("r", "a", 1)
                    },
                    e.clone(),
                    e
                ]
            )
            .is_err()
        );
    }

    #[test]
    fn a_lost_attempt_is_retried_only_when_idempotent() {
        let mut once = step("n", &[]);
        once.kind = Kind::NotIdempotent;
        let s = fold(&[
            Event::RunCreated {
                run: "r".into(),
                steps: vec![step("i", &[]), once],
                max_attempts: 3,
            },
            Event::Intent {
                key: Key::new("r", "i", 1),
            },
            Event::Intent {
                key: Key::new("r", "n", 1),
            },
            Event::Lost {
                key: Key::new("r", "i", 1),
            },
            Event::Lost {
                key: Key::new("r", "n", 1),
            },
        ])
        .unwrap();
        assert_eq!(s.runs["r"].state["i"], StepState::Retrying(2));
        assert_eq!(s.runs["r"].state["n"], StepState::Interrupted(1));
    }

    #[test]
    fn events_round_trip_as_json() {
        let e = Event::Finished {
            key: Key::new("r", "a", 2),
            outcome: Outcome::Failed("exit 1".into()),
        };
        let text = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<Event>(&text).unwrap(), e);
        assert!(text.contains("\"event\":\"finished\""), "{text}");
    }
}
