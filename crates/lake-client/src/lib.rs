//! The control plane's side of the native engine (EKOS RFC 0308 §3): DataFusion's canonical form and an
//! [`EngineReader`] that asks an `ekos-lake` process, so nothing here links DataFusion or iceberg-rust.
//!
//! The protocol is one JSON object a line, over the process's standard input and output
//! (`ekos-lake session`): a [`Request`] is answered by one [`Response`].

pub mod canon;

use ekos_migrate_validate::{Dialect, EngineReader, ReadError};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// One read-only statement.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub sql: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Column {
    pub name: String,
    /// The Arrow type's name.
    #[serde(rename = "type")]
    pub type_name: String,
}

/// A statement's answer. Values are text (see `ekos_lakehouse_engine::text`), SQL NULL is `null`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Response {
    Rows {
        columns: Vec<Column>,
        rows: Vec<Row>,
    },
    Error(String),
}

/// A row's values; SQL NULL is `None`.
pub type Row = Vec<Option<String>>;

#[derive(Debug, thiserror::Error)]
pub enum LakeError {
    #[error("start {program}: {source}")]
    Start {
        program: String,
        source: std::io::Error,
    },
    #[error("the ekos-lake process: {0}")]
    Io(#[from] std::io::Error),
    #[error("the ekos-lake process ended; its messages are on standard error")]
    Ended,
    #[error("not an ekos-lake answer: {0}")]
    Protocol(#[from] serde_json::Error),
    #[error("{0}")]
    Query(String),
}

struct Pipe {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
}

impl Drop for Pipe {
    /// Closing its input ends the session; waiting leaves no zombie.
    fn drop(&mut self) {
        self.stdin = None;
        let _ = self.child.wait();
    }
}

/// The read path into the native engine. `ekos-lake` refuses every statement that is not a query.
pub struct NativeReader {
    pipe: Mutex<Pipe>,
    label: String,
}

impl NativeReader {
    /// Start `program session --config <config>`.
    pub fn start(program: &Path, config: &Path) -> Result<NativeReader, LakeError> {
        let mut child = Command::new(program)
            .arg("session")
            .arg("--config")
            .arg(config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|source| LakeError::Start {
                program: program.display().to_string(),
                source,
            })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(LakeError::Ended);
        };
        Ok(NativeReader {
            pipe: Mutex::new(Pipe {
                child,
                stdin: Some(stdin),
                stdout: BufReader::new(stdout),
            }),
            label: format!("ekos-lake:{}", config.display()),
        })
    }

    pub fn ask(&self, sql: &str) -> Result<(Vec<Column>, Vec<Row>), LakeError> {
        let mut line = serde_json::to_string(&Request { sql: sql.into() })?;
        line.push('\n');
        let mut p = self.pipe.lock().unwrap_or_else(PoisonError::into_inner);
        p.stdin
            .as_mut()
            .ok_or(LakeError::Ended)?
            .write_all(line.as_bytes())?;
        let mut answer = String::new();
        if p.stdout.read_line(&mut answer)? == 0 {
            return Err(LakeError::Ended);
        }
        match serde_json::from_str(&answer)? {
            Response::Rows { columns, rows } => Ok((columns, rows)),
            Response::Error(e) => Err(LakeError::Query(e)),
        }
    }
}

impl EngineReader for NativeReader {
    fn dialect(&self) -> Dialect {
        canon::dialect()
    }

    fn label(&self) -> &str {
        &self.label
    }

    /// SQL NULL as an empty cell, as the other readers return it.
    fn query(&self, sql: &str) -> Result<Vec<Vec<String>>, ReadError> {
        let (_, rows) = self.ask(sql).map_err(|e| ReadError::Query {
            engine: self.label.clone(),
            message: e.to_string(),
        })?;
        Ok(rows
            .into_iter()
            .map(|r| r.into_iter().map(Option::unwrap_or_default).collect())
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_protocol_is_one_line_a_message() {
        let r = Response::Rows {
            columns: vec![Column {
                name: "a".into(),
                type_name: "Utf8".into(),
            }],
            rows: vec![vec![Some("x\ny".into())], vec![None]],
        };
        let s = serde_json::to_string(&r).unwrap();
        assert!(!s.contains('\n'), "{s}");
        assert_eq!(serde_json::from_str::<Response>(&s).unwrap(), r);
        assert_eq!(
            serde_json::to_string(&Response::Error("no".into())).unwrap(),
            r#"{"error":"no"}"#
        );
    }

    #[test]
    fn a_missing_program_says_which() {
        let e = NativeReader::start(Path::new("/nowhere/ekos-lake"), Path::new("x.toml"));
        assert!(e.err().unwrap().to_string().contains("/nowhere/ekos-lake"));
    }
}
