//! Events and the state they fold into. A run's state is never stored: it is computed from its events.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type StepId = String;

/// Whether running a step's effect twice is the same as running it once.
/// A load keyed by run id and a publish by rename are; an append or a notification is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Idempotent,
    NotIdempotent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepDef {
    pub id: StepId,
    pub kind: Kind,
    pub needs: Vec<StepId>,
    /// Paused before the run starts (a schema change pending, RFC 0260).
    pub paused: bool,
}

/// The key an executor de-duplicates on: one attempt of one step of one run.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key {
    pub run: String,
    pub step: StepId,
    pub attempt: u32,
}

impl Key {
    pub fn text(&self) -> String {
        format!("{}.{}.{}", self.run, self.step, self.attempt)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Succeeded,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    RunCreated { run: String, steps: Vec<StepDef>, max_attempts: u32 },
    /// Written before the executor is asked to start the attempt.
    Intent { key: Key },
    /// The executor has the attempt.
    Started { key: Key },
    Finished { key: Key, outcome: Outcome },
    /// The executor no longer has the attempt and it left no outcome.
    Lost { key: Key },
    Skipped { run: String, step: StepId, reason: String },
    Paused { run: String, step: StepId, reason: String },
    RunFinished { run: String, status: RunStatus },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStatus {
    Succeeded,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
            StepState::Succeeded(_) | StepState::Failed(..) | StepState::Interrupted(_) | StepState::Skipped(_) | StepState::Paused(_)
        )
    }
    /// A step whose downstream cannot run.
    pub fn blocks(&self) -> bool {
        self.terminal() && !matches!(self, StepState::Succeeded(_))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunState {
    pub steps: Vec<StepDef>,
    pub max_attempts: u32,
    pub state: BTreeMap<StepId, StepState>,
    pub finished: Option<RunStatus>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub runs: BTreeMap<String, RunState>,
}

/// The only way state is made. Events that do not fit the state they arrive in are a bug, and panic.
pub fn fold(events: &[Event]) -> State {
    let mut s = State::default();
    for e in events {
        apply(&mut s, e);
    }
    s
}

pub fn apply(s: &mut State, e: &Event) {
    match e {
        Event::RunCreated { run, steps, max_attempts } => {
            let state = steps.iter().map(|d| (d.id.clone(), StepState::Queued)).collect();
            s.runs.insert(
                run.clone(),
                RunState { steps: steps.clone(), max_attempts: *max_attempts, state, finished: None },
            );
        }
        Event::Intent { key } => set(s, key, StepState::Starting(key.attempt), |st| {
            (matches!(st, StepState::Queued) && key.attempt == 1) || matches!(st, StepState::Retrying(a) if *a == key.attempt)
        }),
        Event::Started { key } => set(s, key, StepState::Running(key.attempt), |st| matches!(st, StepState::Starting(a) if *a == key.attempt)),
        Event::Finished { key, outcome } => {
            let to = match outcome {
                Outcome::Succeeded => StepState::Succeeded(key.attempt),
                Outcome::Failed(m) => StepState::Failed(key.attempt, m.clone()),
            };
            set(s, key, to, |st| matches!(st, StepState::Starting(a) | StepState::Running(a) if *a == key.attempt))
        }
        Event::Lost { key } => {
            let r = s.runs.get(&key.run).expect("lost: unknown run");
            let kind = r.steps.iter().find(|d| d.id == key.step).expect("lost: unknown step").kind;
            let retry = kind == Kind::Idempotent && key.attempt < r.max_attempts;
            let to = if retry { StepState::Retrying(key.attempt + 1) } else { StepState::Interrupted(key.attempt) };
            set(s, key, to, |st| matches!(st, StepState::Starting(a) | StepState::Running(a) if *a == key.attempt))
        }
        Event::Skipped { run, step, reason } => {
            let st = s.runs.get_mut(run).unwrap().state.get_mut(step).unwrap();
            assert_eq!(*st, StepState::Queued, "skip of {step} in {st:?}");
            *st = StepState::Skipped(reason.clone());
        }
        Event::Paused { run, step, reason } => {
            let st = s.runs.get_mut(run).unwrap().state.get_mut(step).unwrap();
            assert_eq!(*st, StepState::Queued, "pause of {step} in {st:?}");
            *st = StepState::Paused(reason.clone());
        }
        Event::RunFinished { run, status } => {
            let r = s.runs.get_mut(run).unwrap();
            assert!(r.finished.is_none() && r.state.values().all(StepState::terminal), "run finished early");
            r.finished = Some(*status);
        }
    }
}

fn set(s: &mut State, key: &Key, to: StepState, allowed: impl Fn(&StepState) -> bool) {
    let r = s.runs.get_mut(&key.run).expect("unknown run");
    let st = r.state.get_mut(&key.step).expect("unknown step");
    assert!(allowed(st), "{:?} after {:?} for {}", to, st, key.text());
    *st = to;
}
