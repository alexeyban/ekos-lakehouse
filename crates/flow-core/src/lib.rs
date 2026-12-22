//! ekos-flow's core (EKOS RFC 0312 §4, §9): the events a run is made of, the fold that turns them into state, the
//! state store with its lease, and the scheduler that decides what happens next. Nothing here starts a process;
//! executors implement [`scheduler::Executor`].
//!
//! The rules of RFC 0312 §4.1 hold here:
//! 1. an attempt's `Intent` is written before the executor is asked for it, and the executor de-duplicates on its key;
//! 2. every decision is made from the folded log ([`journal::Journal`]); nothing the scheduler keeps is load-bearing;
//! 3. every append is fenced by the lease's epoch **and** by the log length the decision was made from;
//! 4. a lost attempt is retried only when its step is idempotent;
//! 5. downstream of a step that did not succeed is skipped, with the reason;
//! 6. a transition the fold rejects is never appended ([`model::FoldError`]).

pub mod journal;
pub mod model;
pub mod postgres;
pub mod scheduler;
pub mod sim;
pub mod sqlite;
pub mod store;

pub use journal::Journal;
pub use model::{
    Event, FoldError, Key, Kind, Outcome, RunState, RunStatus, State, StepDef, StepState,
};
pub use scheduler::{Executor, Poll, Scheduler, Tick};
pub use store::{AppendError, MemStore, Store, StoreError};
