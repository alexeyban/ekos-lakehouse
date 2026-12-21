//! The event log and the scheduler lease, behind one trait. Every append is fenced by the lease's epoch:
//! a scheduler whose lease was taken over cannot write, whatever it still believes.

use crate::model::Event;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

#[derive(Debug, PartialEq, Eq)]
pub struct Fenced;

pub trait Store {
    /// Take or renew the lease. Returns the epoch held, or `None` while another holder's lease runs.
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Option<u64>;
    /// Append atomically, only while `epoch` is the current one and the log still holds exactly `after` events,
    /// the ones the decision was made from. Either check alone lets two writers in: the epoch does not tell two
    /// processes with one holder name apart, and the length alone would let a deposed scheduler write.
    fn append(&mut self, epoch: u64, after: usize, events: &[Event]) -> Result<(), Fenced>;
    fn read(&self) -> Vec<Event>;
}

#[derive(Default)]
pub struct MemStore {
    pub events: Vec<Event>,
    pub holder: Option<(String, u64, u64)>, // holder, epoch, expires
    pub epoch: u64,
}

impl Store for MemStore {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Option<u64> {
        match &self.holder {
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
        }
    }
    fn append(&mut self, epoch: u64, after: usize, events: &[Event]) -> Result<(), Fenced> {
        if epoch != self.epoch || self.events.len() != after {
            return Err(Fenced);
        }
        self.events.extend_from_slice(events);
        Ok(())
    }
    fn read(&self) -> Vec<Event> {
        self.events.clone()
    }
}

pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    pub fn open(path: &str) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;
             CREATE TABLE IF NOT EXISTS lease (id INTEGER PRIMARY KEY CHECK (id = 1), holder TEXT, epoch INTEGER NOT NULL, expires INTEGER NOT NULL);
             INSERT OR IGNORE INTO lease VALUES (1, NULL, 0, 0);
             CREATE TABLE IF NOT EXISTS events (seq INTEGER PRIMARY KEY AUTOINCREMENT, epoch INTEGER NOT NULL, body TEXT NOT NULL);",
        )?;
        Ok(SqliteStore { conn })
    }
}

impl Store for SqliteStore {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Option<u64> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).ok()?;
        let (h, epoch, expires): (Option<String>, i64, i64) =
            tx.query_row("SELECT holder, epoch, expires FROM lease WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?;
        let (epoch, expires, now, ttl) = (epoch as u64, expires as u64, now as i64, ttl as i64);
        let now_u = now as u64;
        let got = if h.as_deref() == Some(holder) && expires > now_u {
            tx.execute("UPDATE lease SET expires = ?1 WHERE id = 1", params![now + ttl]).ok()?;
            Some(epoch)
        } else if expires > now_u {
            None
        } else {
            tx.execute("UPDATE lease SET holder = ?1, epoch = ?2, expires = ?3 WHERE id = 1", params![holder, epoch as i64 + 1, now + ttl]).ok()?;
            Some(epoch + 1)
        };
        tx.commit().ok()?;
        got
    }
    fn append(&mut self, epoch: u64, after: usize, events: &[Event]) -> Result<(), Fenced> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|_| Fenced)?;
        let current: Option<i64> = tx.query_row("SELECT epoch FROM lease WHERE id = 1", [], |r| r.get(0)).optional().map_err(|_| Fenced)?;
        let len: i64 = tx.query_row("SELECT count(*) FROM events", [], |r| r.get(0)).map_err(|_| Fenced)?;
        if current != Some(epoch as i64) || len != after as i64 {
            return Err(Fenced);
        }
        for e in events {
            tx.execute("INSERT INTO events (epoch, body) VALUES (?1, ?2)", params![epoch as i64, serde_json::to_string(e).unwrap()]).map_err(|_| Fenced)?;
        }
        tx.commit().map_err(|_| Fenced)
    }
    fn read(&self) -> Vec<Event> {
        let mut st = self.conn.prepare("SELECT body FROM events ORDER BY seq").unwrap();
        st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(|b| serde_json::from_str(&b.unwrap()).unwrap()).collect()
    }
}
