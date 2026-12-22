//! The folded log, kept between ticks so a tick reads only what was appended since the last one (RFC 0312 §6). It
//! is a cache of the store, never a source: it is rebuilt from scratch whenever the scheduler takes the lease, and an
//! append succeeds only at the log length it was folded from.

use crate::model::{Event, FoldError, State, apply, check};
use crate::store::{AppendError, Store, StoreError};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JournalError {
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The log holds an event that does not fold, or a decision produced one (a defect either way).
    #[error("the log does not fold: {0}")]
    Fold(#[from] FoldError),
    #[error("fenced: the lease moved or the log grew since the decision")]
    Fenced,
}

impl From<AppendError> for JournalError {
    fn from(e: AppendError) -> Self {
        match e {
            AppendError::Fenced => JournalError::Fenced,
            AppendError::Store(s) => JournalError::Store(s),
        }
    }
}

pub struct Journal<S> {
    pub store: S,
    state: State,
    len: u64,
    /// The last run request looked at. Only saves work: a request whose run exists is skipped anyway.
    pub(crate) requests_seen: u64,
    /// The lease epoch this journal was last refolded under.
    pub(crate) held_epoch: Option<u64>,
}

impl<S: Store> Journal<S> {
    pub fn new(store: S) -> Self {
        Journal {
            store,
            state: State::default(),
            len: 0,
            requests_seen: 0,
            held_epoch: None,
        }
    }
    pub fn state(&self) -> &State {
        &self.state
    }
    /// How many events are folded into [`Self::state`].
    pub fn len(&self) -> u64 {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Folds the events appended since the last read.
    pub fn catch_up(&mut self) -> Result<(), JournalError> {
        let events = self.store.read_after(self.len)?;
        for e in &events {
            if let Err(err) = apply(&mut self.state, e) {
                // What was folded before the bad event stays consistent with `len`.
                return Err(err.into());
            }
            self.len += 1;
        }
        Ok(())
    }

    /// Forgets everything and folds the whole log again.
    pub fn refold(&mut self) -> Result<(), JournalError> {
        self.state = State::default();
        self.len = 0;
        self.requests_seen = 0;
        self.catch_up()
    }

    /// Appends at the folded length under `epoch`, after checking that the events fold (rule 6), then folds them.
    pub fn append(&mut self, epoch: u64, events: &[Event]) -> Result<(), JournalError> {
        self.append_at(epoch, self.len, events)
    }

    /// As [`Self::append`], at a length a decision was made from. Refused unless it is still the folded length.
    pub fn append_at(
        &mut self,
        epoch: u64,
        after: u64,
        events: &[Event],
    ) -> Result<(), JournalError> {
        if after != self.len {
            return Err(JournalError::Fenced);
        }
        if events.is_empty() {
            return Ok(());
        }
        check(&self.state, events)?;
        self.store.append(epoch, after, events)?;
        for e in events {
            apply(&mut self.state, e).expect("checked above");
        }
        self.len += events.len() as u64;
        Ok(())
    }
}
