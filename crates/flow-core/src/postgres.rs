//! The state store on PostgreSQL, for a scheduler and its standby on different machines. The lease row is locked
//! (`FOR UPDATE`) by every lease change and every append, so the epoch check and the insert are one step; positions
//! are explicit, never a sequence, because a sequence leaves gaps on a rollback.
//!
//! Lease expiry uses the caller's clock, as the other stores do. A clock that is off between two machines can only
//! delay a takeover or end a lease early: the fences of every append do not depend on time.

use crate::model::Event;
use crate::store::{
    AppendError, RunRequest, Store, StoreError, decode, decode_request, encode, encode_request,
};
use postgres::{Client, NoTls};

pub struct PgStore {
    client: Client,
}

fn err(e: postgres::Error) -> StoreError {
    StoreError(e.to_string())
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS flow_lease (
    id INTEGER PRIMARY KEY CHECK (id = 1), holder TEXT, epoch BIGINT NOT NULL, expires BIGINT NOT NULL);
INSERT INTO flow_lease VALUES (1, NULL, 0, 0) ON CONFLICT (id) DO NOTHING;
CREATE TABLE IF NOT EXISTS flow_events (pos BIGINT PRIMARY KEY, epoch BIGINT NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS flow_requests (seq BIGSERIAL PRIMARY KEY, run TEXT NOT NULL UNIQUE, body TEXT NOT NULL);";

/// The lease decision shared by the SQL stores: `Some(epoch)` to hold (the same epoch is a renewal), `None` while
/// another holder's lease runs.
pub(crate) fn lease_decision(
    current: Option<&str>,
    epoch: i64,
    expires: i64,
    holder: &str,
    now: i64,
) -> Option<i64> {
    if current == Some(holder) && expires > now {
        Some(epoch)
    } else if expires > now {
        None
    } else {
        Some(epoch + 1)
    }
}

impl PgStore {
    /// Connects and creates the two tables if they are missing. The tables go to the connection's first schema on
    /// the search path; give a dedicated database or `options=-csearch_path=<schema>` in the URL.
    pub fn connect(url: &str) -> Result<Self, StoreError> {
        let mut client = Client::connect(url, NoTls).map_err(err)?;
        client.batch_execute(SCHEMA).map_err(err)?;
        Ok(PgStore { client })
    }
}

impl Store for PgStore {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Result<Option<u64>, StoreError> {
        let mut tx = self.client.transaction().map_err(err)?;
        let row = tx
            .query_one(
                "SELECT holder, epoch, expires FROM flow_lease WHERE id = 1 FOR UPDATE",
                &[],
            )
            .map_err(err)?;
        let (h, epoch, expires): (Option<String>, i64, i64) = (row.get(0), row.get(1), row.get(2));
        let until = (now + ttl) as i64;
        let got = match lease_decision(h.as_deref(), epoch, expires, holder, now as i64) {
            Some(e) if e == epoch => {
                tx.execute("UPDATE flow_lease SET expires = $1 WHERE id = 1", &[&until])
                    .map_err(err)?;
                Some(e as u64)
            }
            Some(e) => {
                tx.execute(
                    "UPDATE flow_lease SET holder = $1, epoch = $2, expires = $3 WHERE id = 1",
                    &[&holder, &e, &until],
                )
                .map_err(err)?;
                Some(e as u64)
            }
            None => None,
        };
        tx.commit().map_err(err)?;
        Ok(got)
    }

    fn release(&mut self, holder: &str, epoch: u64) -> Result<(), StoreError> {
        self.client
            .execute(
                "UPDATE flow_lease SET expires = 0 WHERE id = 1 AND holder = $1 AND epoch = $2",
                &[&holder, &(epoch as i64)],
            )
            .map_err(err)?;
        Ok(())
    }

    fn read_after(&mut self, after: u64) -> Result<Vec<Event>, StoreError> {
        let rows = self
            .client
            .query(
                "SELECT pos, body FROM flow_events WHERE pos >= $1 ORDER BY pos",
                &[&(after as i64)],
            )
            .map_err(err)?;
        let mut out = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let (pos, body): (i64, &str) = (row.get(0), row.get(1));
            if pos != after as i64 + i as i64 {
                return Err(StoreError(format!(
                    "the log has a gap before position {pos}"
                )));
            }
            out.push(decode(pos, body)?);
        }
        Ok(out)
    }

    fn append(&mut self, epoch: u64, after: u64, events: &[Event]) -> Result<(), AppendError> {
        let mut tx = self.client.transaction().map_err(err)?;
        let current: i64 = tx
            .query_one("SELECT epoch FROM flow_lease WHERE id = 1 FOR UPDATE", &[])
            .map_err(err)?
            .get(0);
        let len: i64 = tx
            .query_one("SELECT coalesce(max(pos) + 1, 0) FROM flow_events", &[])
            .map_err(err)?
            .get(0);
        if current != epoch as i64 || len != after as i64 {
            return Err(AppendError::Fenced);
        }
        let ins = tx
            .prepare("INSERT INTO flow_events (pos, epoch, body) VALUES ($1, $2, $3)")
            .map_err(err)?;
        for (i, e) in events.iter().enumerate() {
            tx.execute(
                &ins,
                &[&(after as i64 + i as i64), &(epoch as i64), &encode(e)],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(())
    }

    fn submit(&mut self, request: &RunRequest) -> Result<(), StoreError> {
        self.client
            .execute(
                "INSERT INTO flow_requests (run, body) VALUES ($1, $2) ON CONFLICT (run) DO NOTHING",
                &[&request.run, &encode_request(request)],
            )
            .map_err(err)?;
        Ok(())
    }

    fn requests_after(&mut self, after: u64) -> Result<Vec<(u64, RunRequest)>, StoreError> {
        let rows = self
            .client
            .query(
                "SELECT seq, body FROM flow_requests WHERE seq > $1 ORDER BY seq",
                &[&(after as i64)],
            )
            .map_err(err)?;
        rows.iter()
            .map(|r| decode_request(r.get(0), r.get(1)).map(|q| (r.get::<_, i64>(0) as u64, q)))
            .collect()
    }
}
