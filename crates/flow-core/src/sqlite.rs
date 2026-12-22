//! The state store on SQLite: one file, write-ahead log, a full sync on every commit. Every write is an immediate
//! transaction, so the lease check and the append are one step for every process sharing the file.

use crate::model::Event;
use crate::store::{
    AppendError, RunRequest, Store, StoreError, decode, decode_request, encode, encode_request,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::path::Path;

pub struct SqliteStore {
    conn: Connection,
}

fn err(e: rusqlite::Error) -> StoreError {
    StoreError(e.to_string())
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
CREATE TABLE IF NOT EXISTS flow_lease (
    id INTEGER PRIMARY KEY CHECK (id = 1), holder TEXT, epoch INTEGER NOT NULL, expires INTEGER NOT NULL);
INSERT OR IGNORE INTO flow_lease VALUES (1, NULL, 0, 0);
CREATE TABLE IF NOT EXISTS flow_events (pos INTEGER PRIMARY KEY, epoch INTEGER NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS flow_requests (seq INTEGER PRIMARY KEY AUTOINCREMENT, run TEXT NOT NULL UNIQUE, body TEXT NOT NULL);";

impl SqliteStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let conn = Connection::open(path).map_err(err)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))
            .map_err(err)?;
        conn.execute_batch(SCHEMA).map_err(err)?;
        Ok(SqliteStore { conn })
    }
}

impl Store for SqliteStore {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Result<Option<u64>, StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let (h, epoch, expires): (Option<String>, i64, i64) = tx
            .query_row(
                "SELECT holder, epoch, expires FROM flow_lease WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(err)?;
        let until = (now + ttl) as i64;
        let got =
            match super::postgres::lease_decision(h.as_deref(), epoch, expires, holder, now as i64)
            {
                Some(e) if e == epoch => {
                    tx.execute(
                        "UPDATE flow_lease SET expires = ?1 WHERE id = 1",
                        params![until],
                    )
                    .map_err(err)?;
                    Some(e as u64)
                }
                Some(e) => {
                    tx.execute(
                        "UPDATE flow_lease SET holder = ?1, epoch = ?2, expires = ?3 WHERE id = 1",
                        params![holder, e, until],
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
        self.conn
            .execute(
                "UPDATE flow_lease SET expires = 0 WHERE id = 1 AND holder = ?1 AND epoch = ?2",
                params![holder, epoch as i64],
            )
            .map_err(err)?;
        Ok(())
    }

    fn read_after(&mut self, after: u64) -> Result<Vec<Event>, StoreError> {
        let mut st = self
            .conn
            .prepare_cached("SELECT pos, body FROM flow_events WHERE pos >= ?1 ORDER BY pos")
            .map_err(err)?;
        let rows = st
            .query_map(params![after as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(err)?;
        let mut out = Vec::new();
        for (i, row) in rows.enumerate() {
            let (pos, body) = row.map_err(err)?;
            if pos != after as i64 + i as i64 {
                return Err(StoreError(format!(
                    "the log has a gap before position {pos}"
                )));
            }
            out.push(decode(pos, &body)?);
        }
        Ok(out)
    }

    fn append(&mut self, epoch: u64, after: u64, events: &[Event]) -> Result<(), AppendError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let current: Option<i64> = tx
            .query_row("SELECT epoch FROM flow_lease WHERE id = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(err)?;
        let len: i64 = tx
            .query_row(
                "SELECT coalesce(max(pos) + 1, 0) FROM flow_events",
                [],
                |r| r.get(0),
            )
            .map_err(err)?;
        if current != Some(epoch as i64) || len != after as i64 {
            return Err(AppendError::Fenced);
        }
        {
            let mut ins = tx
                .prepare_cached("INSERT INTO flow_events (pos, epoch, body) VALUES (?1, ?2, ?3)")
                .map_err(err)?;
            for (i, e) in events.iter().enumerate() {
                ins.execute(params![after as i64 + i as i64, epoch as i64, encode(e)])
                    .map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        Ok(())
    }

    fn submit(&mut self, request: &RunRequest) -> Result<(), StoreError> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO flow_requests (run, body) VALUES (?1, ?2)",
                params![request.run, encode_request(request)],
            )
            .map_err(err)?;
        Ok(())
    }

    fn requests_after(&mut self, after: u64) -> Result<Vec<(u64, RunRequest)>, StoreError> {
        let mut st = self
            .conn
            .prepare_cached("SELECT seq, body FROM flow_requests WHERE seq > ?1 ORDER BY seq")
            .map_err(err)?;
        let rows = st
            .query_map(params![after as i64], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(err)?;
        let mut out = Vec::new();
        for row in rows {
            let (seq, body) = row.map_err(err)?;
            out.push((seq as u64, decode_request(seq, &body)?));
        }
        Ok(out)
    }
}
