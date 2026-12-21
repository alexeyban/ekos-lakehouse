//! The scheduler holds nothing in memory between ticks: each tick takes the lease, folds the log, decides one
//! action and performs it. A crash between any two ticks, or between deciding and performing, loses nothing
//! that was written; what was not written is decided again.

use crate::model::{Event, Key, Kind, Outcome, RunStatus, State, StepState, fold};
use crate::store::{Fenced, Store};

/// What an executor knows of one attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Poll {
    /// Never received.
    Unknown,
    Running,
    Done(Outcome),
    /// Received, and gone without an outcome (its process was killed, its machine lost).
    Lost,
}

pub trait Executor {
    /// Start an attempt. Starting a key it already has does nothing. `epoch` is a fencing token: an executor
    /// refuses a start older than the newest epoch it has seen.
    fn start(&mut self, key: &Key, kind: Kind, epoch: u64) -> Result<(), Fenced>;
    fn poll(&mut self, key: &Key) -> Poll;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Append(Vec<Event>),
    Start(Key, Kind),
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub epoch: u64,
    /// How many events the decision was made from.
    pub after: usize,
    pub action: Action,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tick {
    NotLeader,
    Idle,
    Did,
    Fenced,
}

pub struct Scheduler {
    pub holder: String,
    pub ttl: u64,
    /// Attempts running at once, across runs (one pool in the spike).
    pub pool: usize,
}

impl Scheduler {
    pub fn tick(&self, store: &mut dyn Store, exec: &mut dyn Executor, now: u64) -> Tick {
        match self.decide(store, exec, now) {
            Err(t) => t,
            Ok(plan) => self.perform(&plan, store, exec),
        }
    }

    pub fn decide(&self, store: &mut dyn Store, exec: &mut dyn Executor, now: u64) -> Result<Plan, Tick> {
        let epoch = store.lease(&self.holder, now, self.ttl).ok_or(Tick::NotLeader)?;
        let events = store.read();
        let state = fold(&events);
        next(&state, exec, self.pool).map(|action| Plan { epoch, after: events.len(), action }).ok_or(Tick::Idle)
    }

    pub fn perform(&self, plan: &Plan, store: &mut dyn Store, exec: &mut dyn Executor) -> Tick {
        let r = match &plan.action {
            Action::Append(events) => store.append(plan.epoch, plan.after, events),
            Action::Start(key, kind) => exec.start(key, *kind, plan.epoch),
        };
        if r.is_ok() { Tick::Did } else { Tick::Fenced }
    }
}

/// The one decision function. Deterministic in the state and the executor's answers.
pub fn next(state: &State, exec: &mut dyn Executor, pool: usize) -> Option<Action> {
    let busy = state
        .runs
        .values()
        .flat_map(|r| r.state.values())
        .filter(|s| matches!(s, StepState::Starting(_) | StepState::Running(_)))
        .count();
    for (run, r) in &state.runs {
        if r.finished.is_some() {
            continue;
        }
        // First, what is in flight: its outcome may change what else can run.
        for d in &r.steps {
            let key = |attempt| Key { run: run.clone(), step: d.id.clone(), attempt };
            match r.state[&d.id] {
                StepState::Starting(a) => match exec.poll(&key(a)) {
                    Poll::Unknown => return Some(Action::Start(key(a), d.kind)),
                    Poll::Running => return Some(Action::Append(vec![Event::Started { key: key(a) }])),
                    Poll::Done(o) => return Some(Action::Append(vec![Event::Finished { key: key(a), outcome: o }])),
                    Poll::Lost => return Some(Action::Append(vec![Event::Lost { key: key(a) }])),
                },
                StepState::Running(a) => match exec.poll(&key(a)) {
                    Poll::Running => {}
                    Poll::Done(o) => return Some(Action::Append(vec![Event::Finished { key: key(a), outcome: o }])),
                    // An executor that no longer knows an attempt it confirmed has lost it.
                    Poll::Lost | Poll::Unknown => return Some(Action::Append(vec![Event::Lost { key: key(a) }])),
                },
                _ => {}
            }
        }
        for d in &r.steps {
            match &r.state[&d.id] {
                StepState::Retrying(a) if busy < pool => {
                    return Some(Action::Append(vec![Event::Intent { key: Key { run: run.clone(), step: d.id.clone(), attempt: *a } }]));
                }
                StepState::Queued => {
                    if d.paused {
                        let reason = "schema change pending".to_string();
                        return Some(Action::Append(vec![Event::Paused { run: run.clone(), step: d.id.clone(), reason }]));
                    }
                    if let Some(up) = d.needs.iter().find(|u| r.state[*u].blocks()) {
                        let reason = format!("upstream {up} {}", word(&r.state[up]));
                        return Some(Action::Append(vec![Event::Skipped { run: run.clone(), step: d.id.clone(), reason }]));
                    }
                    if busy < pool && d.needs.iter().all(|u| matches!(r.state[u], StepState::Succeeded(_))) {
                        return Some(Action::Append(vec![Event::Intent { key: Key { run: run.clone(), step: d.id.clone(), attempt: 1 } }]));
                    }
                }
                _ => {}
            }
        }
        if r.state.values().all(StepState::terminal) {
            let ok = r.state.values().all(|s| matches!(s, StepState::Succeeded(_)));
            let status = if ok { RunStatus::Succeeded } else { RunStatus::Failed };
            return Some(Action::Append(vec![Event::RunFinished { run: run.clone(), status }]));
        }
    }
    None
}

fn word(s: &StepState) -> &'static str {
    match s {
        StepState::Failed(..) => "failed",
        StepState::Interrupted(_) => "interrupted",
        StepState::Skipped(_) => "skipped",
        StepState::Paused(_) => "paused",
        _ => "not available",
    }
}
