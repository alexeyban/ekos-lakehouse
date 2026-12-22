//! The event log and the scheduler lease, behind one trait (RFC 0312 §9). Every append is fenced twice: by the
//! lease's epoch, so a deposed scheduler cannot write, and by the log's length when the decision was made, so two
//! processes that both believe they hold the lease cannot both write (RFC 0312 §4.1 rule 3).

use crate::model::Event;

/// The store could not be reached or answered with an error. Not a refusal: the caller tries again later.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("state store: {0}")]
pub struct StoreError(pub String);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AppendError {
    /// The epoch is no longer current, or the log moved since the decision: nothing was written.
    #[error("fenced: the lease moved or the log grew since the decision")]
    Fenced,
    #[error(transparent)]
    Store(#[from] StoreError),
}

pub trait Store {
    /// Takes or renews the lease for `holder` until `now + ttl` (milliseconds). Returns the epoch held, or `None`
    /// while another holder's lease runs. A new holder gets a new epoch; a renewal keeps it.
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Result<Option<u64>, StoreError>;
    /// Gives the lease up at once, if `holder` still holds `epoch`, so a standby need not wait for it to run out.
    fn release(&mut self, holder: &str, epoch: u64) -> Result<(), StoreError>;
    /// The events from position `after` (0-based) to the end, in order.
    fn read_after(&mut self, after: u64) -> Result<Vec<Event>, StoreError>;
    /// Appends atomically at position `after`, only while `epoch` is current and the log holds exactly `after`
    /// events: the ones the decision was made from.
    fn append(&mut self, epoch: u64, after: u64, events: &[Event]) -> Result<(), AppendError>;
    /// Asks for a run. Needs no lease: the scheduler holding it turns requests into `RunCreated` events. A second
    /// request for the same run id is ignored.
    fn submit(&mut self, request: &RunRequest) -> Result<(), StoreError>;
    /// Requests with a sequence number above `after`, in order, with their numbers.
    fn requests_after(&mut self, after: u64) -> Result<Vec<(u64, RunRequest)>, StoreError>;
}

/// A run asked for: its id, its steps in dependency order, and how many attempts an idempotent step gets.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunRequest {
    pub run: String,
    pub steps: Vec<crate::model::StepDef>,
    pub max_attempts: u32,
}

impl RunRequest {
    pub fn event(&self) -> Event {
        Event::RunCreated {
            run: self.run.clone(),
            steps: self.steps.clone(),
            max_attempts: self.max_attempts,
        }
    }
}

impl<T: Store + ?Sized> Store for Box<T> {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Result<Option<u64>, StoreError> {
        (**self).lease(holder, now, ttl)
    }
    fn release(&mut self, holder: &str, epoch: u64) -> Result<(), StoreError> {
        (**self).release(holder, epoch)
    }
    fn read_after(&mut self, after: u64) -> Result<Vec<Event>, StoreError> {
        (**self).read_after(after)
    }
    fn append(&mut self, epoch: u64, after: u64, events: &[Event]) -> Result<(), AppendError> {
        (**self).append(epoch, after, events)
    }
    fn submit(&mut self, request: &RunRequest) -> Result<(), StoreError> {
        (**self).submit(request)
    }
    fn requests_after(&mut self, after: u64) -> Result<Vec<(u64, RunRequest)>, StoreError> {
        (**self).requests_after(after)
    }
}

/// A store in memory, for tests and the simulation. `down` makes every call fail, as an unreachable database.
#[derive(Default)]
pub struct MemStore {
    pub events: Vec<Event>,
    /// Holder, epoch, expiry.
    pub holder: Option<(String, u64, u64)>,
    pub epoch: u64,
    pub down: bool,
    pub requests: Vec<RunRequest>,
}

impl MemStore {
    fn up(&self) -> Result<(), StoreError> {
        if self.down {
            Err(StoreError("down".into()))
        } else {
            Ok(())
        }
    }
}

impl Store for MemStore {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Result<Option<u64>, StoreError> {
        self.up()?;
        Ok(match &self.holder {
            Some((h, e, exp)) if h == holder && *e == self.epoch && *exp > now => {
                let e = *e;
                self.holder = Some((holder.into(), e, now + ttl));
                Some(e)
            }
            Some((_, _, exp)) if *exp > now => None,
            _ => {
                self.epoch += 1;
                self.holder = Some((holder.into(), self.epoch, now + ttl));
                Some(self.epoch)
            }
        })
    }
    fn release(&mut self, holder: &str, epoch: u64) -> Result<(), StoreError> {
        self.up()?;
        if matches!(&self.holder, Some((h, e, _)) if h == holder && *e == epoch) {
            self.holder = None;
        }
        Ok(())
    }
    fn read_after(&mut self, after: u64) -> Result<Vec<Event>, StoreError> {
        self.up()?;
        Ok(self
            .events
            .get(after as usize..)
            .map(<[Event]>::to_vec)
            .unwrap_or_default())
    }
    fn append(&mut self, epoch: u64, after: u64, events: &[Event]) -> Result<(), AppendError> {
        self.up()?;
        if epoch != self.epoch || self.events.len() as u64 != after {
            return Err(AppendError::Fenced);
        }
        self.events.extend_from_slice(events);
        Ok(())
    }
    fn submit(&mut self, request: &RunRequest) -> Result<(), StoreError> {
        self.up()?;
        if !self.requests.iter().any(|r| r.run == request.run) {
            self.requests.push(request.clone());
        }
        Ok(())
    }
    fn requests_after(&mut self, after: u64) -> Result<Vec<(u64, RunRequest)>, StoreError> {
        self.up()?;
        Ok(self
            .requests
            .iter()
            .enumerate()
            .map(|(i, r)| (i as u64 + 1, r.clone()))
            .filter(|(n, _)| *n > after)
            .collect())
    }
}

pub(crate) fn encode_request(r: &RunRequest) -> String {
    serde_json::to_string(r).expect("a request always serialises")
}

pub(crate) fn decode_request(seq: i64, body: &str) -> Result<RunRequest, StoreError> {
    serde_json::from_str(body)
        .map_err(|e| StoreError(format!("request {seq} does not decode: {e}")))
}

pub(crate) fn encode(e: &Event) -> String {
    serde_json::to_string(e).expect("an event always serialises")
}

pub(crate) fn decode(pos: i64, body: &str) -> Result<Event, StoreError> {
    serde_json::from_str(body).map_err(|e| StoreError(format!("event {pos} does not decode: {e}")))
}

/// Opens a store from a location: `sqlite:<path>`, a path ending in `.sqlite` / `.db`, or a `postgres://` URL.
pub fn open(location: &str) -> Result<Box<dyn Store + Send>, StoreError> {
    if location.starts_with("postgres://") || location.starts_with("postgresql://") {
        Ok(Box::new(crate::postgres::PgStore::connect(location)?))
    } else {
        let path = location.strip_prefix("sqlite:").unwrap_or(location);
        Ok(Box::new(crate::sqlite::SqliteStore::open(path)?))
    }
}
