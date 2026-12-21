//! DuckDB's marts, read by a program that has DuckDB: one query a line in, one JSON line out.

use ekos_migrate_validate::{Dialect, EngineReader, ReadError};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, PoisonError};

const SCRIPT: &str = r"
import duckdb, json, sys
c = duckdb.connect(sys.argv[1], read_only=True)
for line in sys.stdin:
    try:
        rows = c.execute(json.loads(line)).fetchall()
        out = {'rows': [['' if v is None else str(v) for v in r] for r in rows]}
    except Exception as e:
        out = {'error': str(e)}
    print(json.dumps(out), flush=True)
";

struct Pipe(Child, ChildStdin, BufReader<ChildStdout>);

pub struct DuckDb(Mutex<Pipe>);

impl DuckDb {
    /// `python` is a command that starts a Python with the module `duckdb`.
    pub fn open(python: &[String], file: &str) -> anyhow::Result<Self> {
        let (program, args) = python
            .split_first()
            .ok_or_else(|| anyhow::anyhow!("`python` is empty"))?;
        let mut child = Command::new(program)
            .args(args)
            .args(["-c", SCRIPT, file])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(i), Some(o)) = (child.stdin.take(), child.stdout.take()) else {
            anyhow::bail!("no pipe to {program}");
        };
        Ok(DuckDb(Mutex::new(Pipe(child, i, BufReader::new(o)))))
    }

    fn ask(&self, sql: &str) -> Result<Vec<Vec<String>>, String> {
        let mut p = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let line = serde_json::to_string(sql).map_err(|e| e.to_string())?;
        writeln!(p.1, "{line}").map_err(|e| e.to_string())?;
        let mut answer = String::new();
        p.2.read_line(&mut answer).map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        match v.get("error").and_then(|e| e.as_str()) {
            Some(e) => Err(e.to_string()),
            None => serde_json::from_value(v["rows"].clone()).map_err(|e| e.to_string()),
        }
    }
}

impl Drop for DuckDb {
    fn drop(&mut self) {
        let p = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        let _ = p.0.kill();
        let _ = p.0.wait();
    }
}

impl EngineReader for DuckDb {
    fn dialect(&self) -> Dialect {
        ekos_migrate_validate::duckdb::dialect()
    }

    fn label(&self) -> &str {
        "duckdb"
    }

    fn query(&self, sql: &str) -> Result<Vec<Vec<String>>, ReadError> {
        self.ask(sql).map_err(|message| ReadError::Query {
            engine: "duckdb".into(),
            message,
        })
    }
}
