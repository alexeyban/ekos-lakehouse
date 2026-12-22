//! The scheduler (RFC 0312 §4.1, §6). Each tick takes the lease, brings the folded log up to date, decides every
//! action the state allows at once (a batch), appends them in one fenced write, and only then asks the executor to
//! start the attempts it announced. A crash anywhere loses nothing that was written; what was not written is decided
//! again from the log.

use crate::journal::{Journal, JournalError};
use crate::model::{Event, Key, Outcome, RunStatus, State, StepDef, StepState, apply};
use crate::store::Store;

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

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("executor: {0}")]
pub struct ExecError(pub String);

/// Runs attempts (RFC 0312 §7). `start` of a key it already has does nothing: that is what makes a start safe to
/// repeat after any crash, and why an executor needs no fencing token.
pub trait Executor {
    fn start(&mut self, key: &Key, step: &StepDef) -> Result<(), ExecError>;
    fn poll(&mut self, key: &Key) -> Poll;
}

/// Attempts to start, with the step each runs.
pub type Starts = Vec<(Key, StepDef)>;

/// What one decision found to do, and the log length and epoch it was made at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub epoch: u64,
    pub after: u64,
    pub events: Vec<Event>,
    /// Attempts to start once the events are written: new intents, and intents the executor never received.
    pub starts: Starts,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tick {
    NotLeader,
    Idle,
    Did {
        appended: usize,
        started: usize,
        start_errors: usize,
    },
    Fenced,
}

pub struct Scheduler {
    /// A process, never a configured name alone (RFC 0312 §4.1 rule 3): see [`holder_for`].
    pub holder: String,
    /// Lease length in milliseconds.
    pub ttl: u64,
    /// Attempts in flight at once, across runs.
    pub pool: usize,
}

/// A holder name that tells two processes apart even when both were given the same name.
pub fn holder_for(name: &str, now_ms: u64) -> String {
    format!("{name}-{}-{now_ms}", std::process::id())
}

impl Scheduler {
    pub fn tick<S: Store>(
        &self,
        j: &mut Journal<S>,
        exec: &mut dyn Executor,
        now: u64,
    ) -> Result<Tick, JournalError> {
        match self.decide(j, exec, now)? {
            Ok(plan) => self.perform(&plan, j, exec),
            Err(t) => Ok(t),
        }
    }

    /// Takes or renews the lease and decides. Refolds the whole log when the lease was just taken; otherwise reads
    /// only what is new.
    pub fn decide<S: Store>(
        &self,
        j: &mut Journal<S>,
        exec: &mut dyn Executor,
        now: u64,
    ) -> Result<Result<Plan, Tick>, JournalError> {
        let Some(epoch) = j.store.lease(&self.holder, now, self.ttl)? else {
            return Ok(Err(Tick::NotLeader));
        };
        if j.held_epoch != Some(epoch) {
            j.refold()?;
            j.held_epoch = Some(epoch);
        } else {
            j.catch_up()?;
        }
        let mut events = Vec::new();
        // Requests first: a new run is planned in the same tick.
        for (seq, req) in j.store.requests_after(j.requests_seen)? {
            j.requests_seen = seq;
            let new = !j.state().runs.contains_key(&req.run)
                && !events.iter().any(|e: &Event| e.run() == req.run);
            // An invalid request (refused by `ekos-flow run` before it is sent) is left alone.
            if new && crate::model::validate(&req.run, &req.steps, req.max_attempts).is_ok() {
                events.push(req.event());
            }
        }
        let (mut decided, starts) = decide(j.state(), &events, exec, self.pool)?;
        events.append(&mut decided);
        if events.is_empty() && starts.is_empty() {
            return Ok(Err(Tick::Idle));
        }
        Ok(Ok(Plan {
            epoch,
            after: j.len(),
            events,
            starts,
        }))
    }

    /// Writes the plan's events (fenced), then starts its attempts. A fenced plan starts nothing.
    pub fn perform<S: Store>(
        &self,
        plan: &Plan,
        j: &mut Journal<S>,
        exec: &mut dyn Executor,
    ) -> Result<Tick, JournalError> {
        match j.append_at(plan.epoch, plan.after, &plan.events) {
            Ok(()) => {}
            Err(JournalError::Fenced) => return Ok(Tick::Fenced),
            Err(e) => return Err(e),
        }
        let mut start_errors = 0;
        for (key, step) in &plan.starts {
            if exec.start(key, step).is_err() {
                start_errors += 1; // still `Starting` in the log: the next tick asks the executor again
            }
        }
        Ok(Tick::Did {
            appended: plan.events.len(),
            started: plan.starts.len() - start_errors,
            start_errors,
        })
    }

    /// Gives the lease up, for a clean shutdown.
    pub fn release<S: Store>(&self, j: &mut Journal<S>) -> Result<(), JournalError> {
        if let Some(e) = j.held_epoch.take() {
            j.store.release(&self.holder, e)?;
        }
        Ok(())
    }
}

/// The decision function: deterministic in the state, the pending events and the executor's answers. Works on a
/// copy of the unfinished runs, applying each decided event as it goes, so later decisions in the batch see earlier
/// ones (a failure decided here skips its downstream in the same batch).
pub fn decide(
    state: &State,
    pending: &[Event],
    exec: &mut dyn Executor,
    pool: usize,
) -> Result<(Vec<Event>, Starts), JournalError> {
    let mut scratch = State {
        runs: state
            .runs
            .iter()
            .filter(|(_, r)| r.finished.is_none())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    };
    for e in pending {
        apply(&mut scratch, e)?;
    }
    let mut events = Vec::new();
    let mut starts = Vec::new();
    let push =
        |scratch: &mut State, events: &mut Vec<Event>, e: Event| -> Result<(), JournalError> {
            apply(scratch, &e)?;
            events.push(e);
            Ok(())
        };
    let runs: Vec<String> = scratch.runs.keys().cloned().collect();

    // In flight first: an outcome may change what else can run.
    for run in &runs {
        let steps = scratch.runs[run].steps.clone();
        for d in &steps {
            let key = |a| Key::new(run, &d.id, a);
            let e = match scratch.runs[run].state[&d.id] {
                StepState::Starting(a) => match exec.poll(&key(a)) {
                    Poll::Unknown => {
                        starts.push((key(a), d.clone()));
                        None
                    }
                    Poll::Running => Some(Event::Started { key: key(a) }),
                    Poll::Done(o) => Some(Event::Finished {
                        key: key(a),
                        outcome: o,
                    }),
                    Poll::Lost => Some(Event::Lost { key: key(a) }),
                },
                StepState::Running(a) => match exec.poll(&key(a)) {
                    Poll::Running => None,
                    Poll::Done(o) => Some(Event::Finished {
                        key: key(a),
                        outcome: o,
                    }),
                    // An executor that no longer knows an attempt it confirmed has lost it.
                    Poll::Lost | Poll::Unknown => Some(Event::Lost { key: key(a) }),
                },
                _ => None,
            };
            if let Some(e) = e {
                push(&mut scratch, &mut events, e)?;
            }
        }
    }

    let mut busy = scratch
        .runs
        .values()
        .flat_map(|r| r.state.values())
        .filter(|s| s.in_flight())
        .count();
    for run in &runs {
        let steps = scratch.runs[run].steps.clone();
        for d in &steps {
            let r = &scratch.runs[run];
            let e = match &r.state[&d.id] {
                StepState::Retrying(a) if busy < pool => Some(Event::Intent {
                    key: Key::new(run, &d.id, *a),
                }),
                StepState::Queued => {
                    if let Some(reason) = &d.paused {
                        Some(Event::Paused {
                            run: run.clone(),
                            step: d.id.clone(),
                            reason: reason.clone(),
                        })
                    } else if let Some(up) = d.needs.iter().find(|u| r.state[*u].blocks()) {
                        let reason = format!("upstream {up} {}", r.state[up].word());
                        Some(Event::Skipped {
                            run: run.clone(),
                            step: d.id.clone(),
                            reason,
                        })
                    } else if busy < pool
                        && d.needs
                            .iter()
                            .all(|u| matches!(r.state[u], StepState::Succeeded(_)))
                    {
                        Some(Event::Intent {
                            key: Key::new(run, &d.id, 1),
                        })
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(e) = e {
                if let Event::Intent { key } = &e {
                    busy += 1;
                    starts.push((key.clone(), d.clone()));
                }
                push(&mut scratch, &mut events, e)?;
            }
        }
        let r = &scratch.runs[run];
        if r.state.values().all(StepState::terminal) {
            let ok = r
                .state
                .values()
                .all(|s| matches!(s, StepState::Succeeded(_)));
            let status = if ok {
                RunStatus::Succeeded
            } else {
                RunStatus::Failed
            };
            push(
                &mut scratch,
                &mut events,
                Event::RunFinished {
                    run: run.clone(),
                    status,
                },
            )?;
        }
    }
    Ok((events, starts))
}
