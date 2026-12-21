//! `lakehouse load`, `build` and `maintain`: a project's steps on the native engine (EKOS RFC 0308, P4.18).
//! This side decides what runs, compares with the source and records the facts; `ekos-lake` reads and
//! writes the rows. The generated Dagster code calls these, and so can anything else that keeps a schedule.

use crate::deletes;
use crate::facts::RunReport;
use crate::reconcile::{Comparison, Reconciliation, Verdict};
use crate::settings::Settings;
use crate::sync::RELOAD_DIR;
use anyhow::{Context, Result, bail, ensure};
use ekos_kir::source_capabilities::SourceCapabilities;
use ekos_lakehouse_bronze::plan::{Plan, TablePlan, iceberg_name};
use ekos_lakehouse_bronze::{Cadence, LoadMode, SourceEngine};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// The variable `ekos-lake` finds the source's password in. Its own name, so that a password kept in a file
/// and one kept in the project's variable are handed over alike.
const PASSWORD: &str = "EKOS_LAKE_SOURCE_PASSWORD";

pub fn require(s: &Settings) -> Result<()> {
    ensure!(
        s.native.enabled,
        "this project runs on Trino: set `[extensions.lakehouse.native] enabled = true`, or use its Dagster job"
    );
    Ok(())
}

/// One table after `lakehouse load`: what its line says.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct TableRun {
    pub table: String,
    /// `ok`, `failed` or `paused`.
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// Rows marked as gone from the source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// Why it failed or waits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl TableRun {
    fn failed(table: &str, message: String) -> Self {
        TableRun {
            table: table.into(),
            status: "failed".into(),
            message: Some(message),
            ..Default::default()
        }
    }
    pub fn is_failed(&self) -> bool {
        self.status == "failed"
    }
    /// For a person.
    pub fn text(&self) -> String {
        let mut out = format!("{:<8} {:<40}", self.status, self.table);
        if let Some(n) = self.rows {
            let mode = self.mode.as_deref().unwrap_or_default();
            out.push_str(&format!(" {n} rows ({mode})"));
        }
        if let Some(n) = self.deleted.filter(|n| *n > 0) {
            out.push_str(&format!(", {n} deleted"));
        }
        if let Some(why) = &self.message {
            out.push_str(&format!(" {}", why.replace('\n', " ")));
        }
        out
    }
}

/// One table, with what the ledger is to hold of it.
#[derive(Default)]
pub struct Done {
    pub line: TableRun,
    pub run: Option<RunReport>,
    pub check: Option<deletes::Check>,
    pub compared: Option<(Reconciliation, Vec<String>)>,
}

pub struct Load<'a> {
    pub settings: &'a Settings,
    pub plan: &'a Plan,
    pub repo: &'a Path,
    pub cdc_dir: &'a Path,
    /// All when empty.
    pub tables: Vec<String>,
    pub run: String,
    pub jobs: usize,
    /// When each table's deletes were last looked for.
    pub checked: BTreeMap<String, String>,
}

fn name(t: &TablePlan) -> String {
    format!("{}.{}", t.schema, t.table)
}

/// The table's name in the lake, as `ekos-lake` has names.
pub fn lake_name(t: &TablePlan) -> String {
    format!("{}.{}", t.namespace, iceberg_name(&t.table)).to_lowercase()
}

/// The silver table of a source table, likewise.
pub fn silver_name(t: &TablePlan) -> String {
    let schema = ekos_lakehouse_silver::silver_schema(t);
    format!("{schema}.{}", iceberg_name(&t.table)).to_lowercase()
}

/// What DuckDB reads a table from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Readable {
    pub table: String,
    /// The Iceberg metadata file, or a Parquet file with the rows.
    pub file: String,
    pub parquet: bool,
    /// Columns that the Parquet file has as bytes.
    pub uuids: Vec<String>,
}

/// Each table's metadata file, by the table's name in the lake; or its rows, written under `dir`, when its
/// files are where DuckDB as we ship it cannot sign in (`gs://`, `abfss://`).
pub fn for_duckdb(s: &Settings, tables: &[String], dir: &Path) -> Result<Vec<Readable>> {
    let known =
        |at: &str| !at.contains("://") || at.starts_with("s3://") || at.starts_with("file://");
    let at = metadata(s, tables)?;
    let (mut out, mut rest) = (vec![], vec![]);
    for (table, file) in at {
        if known(&file) {
            out.push(Readable {
                table,
                file,
                parquet: false,
                uuids: vec![],
            });
        } else {
            rest.push(table);
        }
    }
    if rest.is_empty() {
        return Ok(out);
    }
    let mut args = vec![
        "export".to_string(),
        "--to".into(),
        dir.display().to_string(),
    ];
    args.extend(rest.iter().map(|t| format!("--table={t}")));
    let (ok, said) = Lake::start(s, &args, None)?.lines(|v| {
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
        let uuids = v["uuids"].as_array().into_iter().flatten();
        out.push(Readable {
            table: text("table"),
            file: text("file"),
            parquet: true,
            uuids: uuids
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
        });
        Ok(())
    })?;
    ensure!(ok, "ekos-lake does not give silver's rows: {said}");
    Ok(out)
}

/// The metadata file of each table, by its name in the lake. One that is not there is an error.
pub fn metadata(s: &Settings, tables: &[String]) -> Result<Vec<(String, String)>> {
    if tables.is_empty() {
        return Ok(vec![]);
    }
    let mut args = vec!["tables".to_string()];
    args.extend(tables.iter().map(|t| format!("--table={t}")));
    let mut out = vec![];
    let (ok, said) = Lake::start(s, &args, None)?.lines(|v| {
        let name = v["table"].as_str().unwrap_or_default().to_string();
        let at = v["metadata"].as_str();
        let at = at.with_context(|| format!("{name} is not built yet"))?;
        out.push((name, at.to_string()));
        Ok(())
    })?;
    ensure!(ok, "ekos-lake does not say where silver is: {said}");
    Ok(out)
}

/// How far ekos-cdc has come in each table, as it wrote there. A table it has not written has none.
pub fn cdc_progress(s: &Settings, tables: &[String]) -> Result<BTreeMap<String, Value>> {
    let mut out = BTreeMap::new();
    if tables.is_empty() {
        return Ok(out);
    }
    let mut args = vec!["tables".to_string()];
    args.extend(tables.iter().map(|t| format!("--table={t}")));
    let (ok, said) = Lake::start(s, &args, None)?.lines(|v| {
        if let (Some(t), Some(p)) = (v["table"].as_str(), v["cdc"].as_str()) {
            out.insert(t.to_string(), serde_json::from_str(p)?);
        }
        Ok(())
    })?;
    ensure!(ok, "ekos-lake does not say what is in the tables: {said}");
    Ok(out)
}

/// The tables ekos-cdc appends to, made and with the plan's columns: for these `ekos-lake load` does no more.
pub fn prepare_streamed(s: &Settings, repo: &Path, tables: &[String]) -> Result<usize> {
    require(s)?;
    if tables.is_empty() {
        return Ok(0);
    }
    let _turn = turn(repo, false)?;
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source.properties");
    std::fs::write(&source, source_properties(s, false)?)?;
    let lock = repo.join("lakehouse.lock.json");
    let mut args: Vec<String> = ["load", "--run-id", "cdc", "--jobs", "4", "--plan"]
        .map(String::from)
        .to_vec();
    args.extend([lock.display().to_string(), "--source".into()]);
    args.push(source.display().to_string());
    args.extend(tables.iter().map(|t| format!("--table={t}")));
    let (mut n, mut failed) = (0, vec![]);
    let (ok, said) = Lake::start(s, &args, Some(&password(s)?))?.lines(|v| {
        match v["error"].as_str() {
            Some(e) => failed.push(format!("{}: {e}", loaded_name(&v))),
            None => n += 1,
        }
        Ok(())
    })?;
    ensure!(failed.is_empty(), "{}", failed.join("\n"));
    ensure!(ok, "the streamed tables were not made ready: {said}");
    Ok(n)
}

/// Held by every step of one pipeline repository; maintenance holds it alone, since a table compacted
/// while it is replaced fails one of the two.
pub(crate) fn turn(repo: &Path, alone: bool) -> Result<std::fs::File> {
    let dir = repo.join(".lakehouse");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("native.lock");
    let f = std::fs::File::create(&path).with_context(|| path.display().to_string())?;
    let held = if alone {
        f.try_lock()
    } else {
        f.try_lock_shared()
    };
    if held.is_err() {
        eprintln!("waiting for another step of this pipeline to end");
        if alone { f.lock()? } else { f.lock_shared()? }
    }
    Ok(f)
}

/// An `ekos-lake` process whose answers are JSON lines. What it says on standard error is passed on, and
/// its end kept for an error.
struct Lake {
    child: Child,
    said: std::thread::JoinHandle<String>,
}

impl Lake {
    fn start(s: &Settings, args: &[String], password: Option<&str>) -> Result<Lake> {
        let mut c = Command::new(s.native.program());
        c.arg("--config").arg(s.native.config()).args(args);
        if let Some(p) = password {
            c.env(PASSWORD, p);
        }
        let mut child = c
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("start {}", s.native.program().display()))?;
        let err = child.stderr.take().context("no standard error")?;
        let said = std::thread::spawn(move || {
            let mut last = VecDeque::new();
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                eprintln!("{line}");
                last.push_back(line);
                if last.len() > 20 {
                    last.pop_front();
                }
            }
            Vec::from(last).join("\n")
        });
        Ok(Lake { child, said })
    }

    /// Gives each line to `each`, then the exit: whether it succeeded, and its last words.
    fn lines(mut self, mut each: impl FnMut(Value) -> Result<()>) -> Result<(bool, String)> {
        let out = self.child.stdout.take().context("no standard output")?;
        let read = || -> Result<()> {
            for line in BufReader::new(out).lines() {
                let line = line?;
                // A database's client library writes there when it dies.
                match serde_json::from_str(&line) {
                    Ok(v) => each(v)?,
                    Err(_) => eprintln!("{line}"),
                }
            }
            Ok(())
        };
        let r = read();
        if r.is_err() {
            let _ = self.child.kill();
        }
        let ok = self.child.wait()?.success();
        let said = self.said.join().unwrap_or_default();
        r.map(|()| (ok, said))
    }
}

/// The source as `ekos-lake load` reads it: an ekos-cdc configuration, with the password by its variable.
pub fn source_properties(s: &Settings, mariadb: bool) -> Result<String> {
    let (connector, at, user) = source(s, mariadb)?;
    let mut lines = vec![(
        "connector.class",
        format!("io.debezium.connector.{connector}"),
    )];
    lines.extend(at);
    lines.push(("database.user", user));
    lines.push(("database.password", format!("${{env:{PASSWORD}}}")));
    let mut out = String::new();
    for (k, v) in lines {
        // A line's end would start another key.
        ensure!(
            !v.contains(['\n', '\r']),
            "{k}: a value of one line is needed"
        );
        out.push_str(&format!("{k}={v}\n"));
    }
    Ok(out)
}

type Keys = Vec<(&'static str, String)>;

/// The connector, what it connects to, and as whom.
fn source(s: &Settings, mariadb: bool) -> Result<(&'static str, Keys, String)> {
    let engine = s.engine();
    let server = |host: String, port: u16| {
        vec![
            ("database.hostname", host),
            ("database.port", port.to_string()),
        ]
    };
    if engine == SourceEngine::POSTGRES {
        let (host, port) = s.source_host_port()?;
        let name = s.source_database.clone();
        let mut at = server(host, port);
        at.push(("database.dbname", name.context("set `source-database`")?));
        let user = s.source_user.clone().unwrap_or_else(|| "ekos".into());
        return Ok(("postgresql.PostgresConnector", at, user));
    }
    let db = s.database.as_ref();
    let db = db.context("`source-database` names no [[databases]] entry")?;
    let (connector, at) = if engine == SourceEngine::ORACLE {
        let (host, port, service) = ekos_lakehouse_bronze::cdc::easy_connect(&db.connect)
            .with_context(|| format!("{}: `connect` is not host:port/service", db.name))?;
        let mut at = server(host, port);
        at.push(("database.dbname", service));
        ("oracle.OracleConnector", at)
    } else if engine == SourceEngine::SQLSERVER {
        let c = ekos_plugin_sqlserver::SqlServerConnection::parse(&db.connect, &db.user, "")
            .map_err(|e| anyhow::anyhow!("{}: {e}", db.name))?;
        let mut at = server(c.host, c.port);
        at.push(("database.names", c.database));
        if c.trust_server_certificate {
            at.push(("database.trustServerCertificate", "true".into()));
        }
        ("sqlserver.SqlServerConnector", at)
    } else if engine == SourceEngine::MYSQL {
        let c = ekos_plugin_mysql::MySqlConnection::parse(&db.connect, &db.user, "")
            .map_err(|e| anyhow::anyhow!("{}: {e}", db.name))?;
        let mut at = server(c.host, c.port);
        at.push(("database.include.list", db.owners.join(",")));
        at.push(("bigint.unsigned.handling.mode", "precise".into()));
        let connector = if mariadb {
            "mariadb.MariaDbConnector"
        } else {
            "mysql.MySqlConnector"
        };
        (connector, at)
    } else {
        bail!("ekos-lake has no reader for a {engine} source");
    };
    Ok((connector, at, db.user.clone()))
}

/// The source's password, from the variable or the file the project names.
fn password(s: &Settings) -> Result<String> {
    let var = match &s.database {
        Some(db) => Some(db.password_env.as_str()).filter(|v| !v.is_empty()),
        None => s.source_password_env.as_deref(),
    };
    if let Some(v) = var.and_then(|v| std::env::var(v).ok()) {
        return Ok(v);
    }
    if let Some(f) = &s.source_password_file {
        let text = std::fs::read_to_string(f).with_context(|| f.clone())?;
        return Ok(text.lines().next().unwrap_or_default().to_string());
    }
    match var {
        Some(v) => bail!("the environment variable {v}, the source's password, is not set"),
        None => Ok(String::new()),
    }
}

fn one(c: &Comparison<'_>, sql: &str) -> Option<String> {
    let rows = c.source.reader().query(sql).ok()?;
    rows.into_iter().next()?.into_iter().next()
}

/// What `lakehouse sync` left for the tables: the proposal a paused one waits for.
fn paused(repo: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(repo.join(".lakehouse/status.json")).unwrap_or_default();
    let all: BTreeMap<String, (String, Option<String>)> =
        serde_json::from_str(&text).unwrap_or_default();
    all.into_iter()
        .filter(|(_, (state, _))| state == "paused")
        .map(|(t, (_, on))| (t, on.unwrap_or_default()))
        .collect()
}

/// Loads the tables, looks for rows deleted at the source, compares with it. `each` gets a table when all
/// of that is done; tables are done in any order.
pub fn load(l: &Load<'_>, mut each: impl FnMut(Done)) -> Result<()> {
    require(l.settings)?;
    let _turn = turn(l.repo, false)?;
    let mut of: BTreeMap<String, &TablePlan> = BTreeMap::new();
    for t in &l.plan.tables {
        if l.tables.is_empty() || l.tables.contains(&name(t)) {
            of.insert(name(t), t);
        }
    }
    if let Some(t) = l.tables.iter().find(|t| !of.contains_key(*t)) {
        bail!("{t} is not in the deployed plan (lakehouse.lock.json)");
    }
    for (t, on) in paused(l.repo) {
        if of.remove(&t).is_some() {
            each(Done {
                line: TableRun {
                    table: t,
                    status: "paused".into(),
                    message: Some(format!("a schema change waits on {on}")),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
    }
    if of.is_empty() {
        return Ok(());
    }
    let first = Comparison::open(l.settings, l.plan, &l.run)?;
    let engine = l.settings.engine();
    let lsn = if engine == SourceEngine::POSTGRES {
        // Unknown on a replica, or for a role without the function.
        one(&first, "SELECT pg_current_wal_lsn()::text").unwrap_or_default()
    } else {
        String::new()
    };
    let mariadb = engine == SourceEngine::MYSQL
        && one(&first, "SELECT VERSION()").is_some_and(|v| v.contains("MariaDB"));
    let trust = first.trust.clone();
    drop(first);

    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source.properties");
    std::fs::write(&source, source_properties(l.settings, mariadb)?)?;
    let lock = l.repo.join("lakehouse.lock.json");
    let mut args: Vec<String> = vec![
        "load".into(),
        "--plan".into(),
        lock.display().to_string(),
        "--source".into(),
        source.display().to_string(),
        "--run-id".into(),
        l.run.clone(),
        "--lsn".into(),
        lsn,
        "--jobs".into(),
        l.jobs.to_string(),
    ];
    let reload = |t: &str| l.repo.join(RELOAD_DIR).join(t).is_file();
    let mut wholes = vec![];
    for (t, plan) in &of {
        args.extend(["--table".into(), t.clone()]);
        if reload(t) {
            if matches!(plan.decision.mode, LoadMode::Cdc) {
                eprintln!(
                    "{t} is streamed by ekos-cdc: a reload is a new ekos-cdc snapshot, not a bronze load"
                );
            } else {
                args.extend(["--whole".into(), t.clone()]);
                wholes.push(t.clone());
            }
        }
    }
    let lake = Lake::start(l.settings, &args, Some(&password(l.settings)?))?;

    // Tables go to the threads as `ekos-lake` ends them, and come back compared.
    let (to, from) = std::sync::mpsc::channel::<Value>();
    let (done, results) = std::sync::mpsc::channel::<Done>();
    let work = Work {
        load: l,
        of: &of,
        wholes: &wholes,
        lock: &lock,
        trust,
        from: Mutex::new(from),
    };
    let (seen, said) = std::thread::scope(|sc| -> Result<_> {
        for _ in 0..l.jobs {
            let (work, done) = (&work, done.clone());
            sc.spawn(move || work.run(&done));
        }
        drop(done);
        let reader = sc.spawn(move || {
            let mut seen = BTreeSet::new();
            let end = lake.lines(|v| {
                seen.insert(loaded_name(&v));
                to.send(v).context("no thread compares tables")
            });
            end.map(|(_, said)| (seen, said))
        });
        results.into_iter().for_each(&mut each);
        reader
            .join()
            .map_err(|_| anyhow::anyhow!("reading ekos-lake failed"))?
    })?;
    // Ended before its time: these tables have no line.
    for t in of.keys().filter(|t| !seen.contains(*t)) {
        each(Done {
            line: TableRun::failed(t, format!("not loaded, ekos-lake ended early: {said}")),
            run: Some(report(t, &l.run, "failed", Some(said.clone()))),
            ..Default::default()
        });
    }
    Ok(())
}

fn loaded_name(v: &Value) -> String {
    let of = |k: &str| v[k].as_str().unwrap_or_default();
    format!("{}.{}", of("schema"), of("table"))
}

fn report(table: &str, run: &str, status: &str, message: Option<String>) -> RunReport {
    RunReport {
        table: table.into(),
        layer: "bronze".into(),
        run_id: run.into(),
        status: status.into(),
        rows: None,
        duration_ms: None,
        snapshot_id: None,
        message: message.map(|m| m.chars().take(500).collect()),
    }
}

/// The comparing threads' share of a load.
struct Work<'a> {
    load: &'a Load<'a>,
    of: &'a BTreeMap<String, &'a TablePlan>,
    /// Loaded whole on request.
    wholes: &'a [String],
    lock: &'a Path,
    trust: SourceCapabilities,
    from: Mutex<std::sync::mpsc::Receiver<Value>>,
}

impl Work<'_> {
    fn run(&self, done: &std::sync::mpsc::Sender<Done>) {
        // Connected when a table is there: a short run needs fewer than it may have.
        let mut own = None;
        loop {
            // One waits with the lock, which is free again as soon as it has a table.
            let next = self
                .from
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
            let Ok(v) = next else { return };
            let table = loaded_name(&v);
            let Some(t) = self.of.get(&table) else {
                continue;
            };
            if done.send(self.table(t, &table, &v, &mut own)).is_err() {
                return;
            }
        }
    }

    fn table<'s>(
        &'s self,
        t: &TablePlan,
        table: &str,
        v: &Value,
        own: &mut Option<Comparison<'s>>,
    ) -> Done {
        let l = self.load;
        let mut d = Done {
            run: Some(report(table, &l.run, "ok", None)),
            line: TableRun {
                table: table.into(),
                status: "ok".into(),
                mode: v["mode"].as_str().map(str::to_string),
                rows: v["rows"].as_i64(),
                snapshot_id: v["snapshot_id"].as_i64().map(|s| s.to_string()),
                seconds: v["seconds"].as_f64(),
                ..Default::default()
            },
            ..Default::default()
        };
        if let Some(r) = &mut d.run {
            r.rows = d.line.rows;
            r.duration_ms = d.line.seconds.map(|s| (s * 1000.0) as u64);
            r.snapshot_id.clone_from(&d.line.snapshot_id);
        }
        if let Err(e) = self.finish(t, table, v, own, &mut d) {
            let why = format!("{e:#}");
            d.run = Some(report(table, &l.run, "failed", Some(why.clone())));
            d.line.status = "failed".into();
            d.line.message = Some(why);
            return d;
        }
        // The load is in either way: what fails from here on is the comparison.
        match own.as_ref().map(|c| c.compare(t)) {
            Some(Ok((r, q))) => {
                d.line.verdict = Some(r.verdict);
                if r.verdict != Verdict::Green {
                    d.line.status = "failed".into();
                    d.line.message = Some(differs(&r));
                }
                d.compared = Some((r, q));
            }
            Some(Err(e)) => {
                d.line.status = "failed".into();
                d.line.message = Some(format!("not compared with its source: {e:#}"));
            }
            None => {}
        }
        d
    }

    /// What is left of a load after its rows are written: the deletes, and for a streamed table the wait.
    fn finish<'s>(
        &'s self,
        t: &TablePlan,
        table: &str,
        v: &Value,
        own: &mut Option<Comparison<'s>>,
        d: &mut Done,
    ) -> Result<()> {
        let l = self.load;
        if let Some(e) = v["error"].as_str() {
            bail!("{e}");
        }
        let c = match own {
            Some(c) => c,
            None => {
                let trust = self.trust.clone();
                own.insert(Comparison::trusting(l.settings, l.plan, &l.run, trust)?)
            }
        };
        if self.wholes.iter().any(|w| w == table) {
            std::fs::remove_file(l.repo.join(RELOAD_DIR).join(table))?;
        } else {
            look_for_deletes(l, t, self.lock, c, d)?;
        }
        if matches!(t.decision.mode, LoadMode::Cdc) {
            c.wait_for_stream(l.cdc_dir, &[table.to_string()])?;
        }
        Ok(())
    }
}

fn differs(r: &Reconciliation) -> String {
    let found = r.tiers.iter().flat_map(|t| &t.divergences);
    let found: Vec<&str> = found.take(3).map(String::as_str).collect();
    match r.verdict {
        Verdict::Unverified => format!("not verified: {}", r.control_detail),
        _ => format!("differs from its source: {}", found.join("; ")),
    }
}

fn look_for_deletes(
    l: &Load<'_>,
    t: &TablePlan,
    lock: &Path,
    c: &Comparison<'_>,
    d: &mut Done,
) -> Result<()> {
    let Some(how) = deletes::plan_for(t, true) else {
        return Ok(());
    };
    let last = l.checked.get(&name(t)).cloned();
    if let Cadence::Audit { days } = how.cadence
        && !deletes::due(last.as_deref(), days, chrono::Utc::now())
    {
        return Ok(());
    }
    let (check, _) = deletes::run(&deletes::Run {
        settings: l.settings,
        plan: l.plan,
        lock,
        table: t,
        how: &how,
        source: c.source.reader(),
        bronze: c.bronze.as_ref(),
        run: &l.run,
        last,
        accept: false,
    })?;
    let stopped = check.stopped();
    d.line.deleted = Some(check.applied);
    d.check = Some(check);
    match stopped {
        Some(why) => bail!("{why}"),
        None => Ok(()),
    }
}

pub struct Build<'a> {
    pub settings: &'a Settings,
    pub repo: &'a Path,
    /// `name`, `+name`, `name+`; all when empty.
    pub select: Vec<String>,
    pub full_refresh: bool,
    /// One JSON object.
    pub vars: Option<String>,
    pub threads: usize,
}

/// The silver project of the repository.
fn project(s: &Settings, repo: &Path) -> Result<PathBuf> {
    require(s)?;
    let p = repo.join("dbt");
    ensure!(
        p.join("dbt_project.yml").is_file(),
        "{} has no silver project: `lakehouse generate` writes one",
        repo.display()
    );
    Ok(p)
}

/// Builds and tests silver. `each` gets every model and test as it ends; `record` the directory of the two
/// result files when the run got that far, whether it passed or not. Returns whether it passed.
pub fn build(
    b: &Build<'_>,
    each: impl FnMut(Value) -> Result<()>,
    record: impl FnOnce(&Path) -> Result<()>,
) -> Result<bool> {
    let project = project(b.settings, b.repo)?;
    let _turn = turn(b.repo, false)?;
    // A directory of its own: `dbt/target` may hold an earlier run's results, and reading those after a
    // build that ended early would report it as passed.
    let dir = tempfile::tempdir()?;
    let mut args: Vec<String> = vec![
        "build".into(),
        "--verbose".into(),
        "--project".into(),
        project.display().to_string(),
        "--target".into(),
        dir.path().display().to_string(),
        "--threads".into(),
        b.threads.to_string(),
    ];
    for s in &b.select {
        args.push(format!("--select={s}"));
    }
    if b.full_refresh {
        args.push("--full-refresh".into());
    }
    if let Some(v) = &b.vars {
        args.push(format!("--vars={v}"));
    }
    let (ok, said) = Lake::start(b.settings, &args, None)?.lines(each)?;
    ensure!(
        dir.path().join("run_results.json").is_file(),
        "silver was not built: {said}"
    );
    record(dir.path())?;
    let target = project.join("target");
    std::fs::create_dir_all(&target)?;
    for f in ["manifest.json", "run_results.json"] {
        let tmp = target.join(format!("{f}.{}.tmp", std::process::id()));
        std::fs::copy(dir.path().join(f), &tmp)?;
        std::fs::rename(&tmp, target.join(f))?;
    }
    Ok(ok)
}

/// A line of the build for a person: what did not pass, and the sums at the end.
pub fn build_line(v: &Value) -> Option<String> {
    let of = |k: &str| v[k].as_str().unwrap_or_default();
    if v["id"].is_null() {
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        return Some(format!(
            "{} built, {} failed, {} skipped; tests: {} passed, {} failed",
            n("success"),
            n("error"),
            n("skipped"),
            n("pass"),
            n("fail")
        ));
    }
    let fine = matches!(of("status"), "success" | "pass");
    (!fine).then(|| format!("{:<8} {} {}", of("status"), of("id"), of("message")))
}

/// Silver's models and snapshots, with what they read; nothing is built.
pub fn nodes(s: &Settings, repo: &Path) -> Result<Vec<Value>> {
    let args = [
        "parse".into(),
        "--project".into(),
        project(s, repo)?.display().to_string(),
    ];
    let mut out = vec![];
    let (ok, said) = Lake::start(s, &args, None)?.lines(|v| {
        out.extend(v.as_array().cloned().unwrap_or_default());
        Ok(())
    })?;
    ensure!(ok, "the silver project was not read: {said}");
    Ok(out)
}

/// Reads a row of each table with `ekos-lake`, by its name in the lake. Returns how many it read and how many
/// are not there, and the others with the reason. The rows are dropped here.
pub fn readable(
    s: &Settings,
    names: &[String],
) -> Result<(crate::switch::Tables, Vec<(String, String)>)> {
    // Once, so that a lake that does not open says so once.
    s.bronze_reader()?.query("SELECT 1")?;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let one = || -> Result<(crate::switch::Tables, Vec<(String, String)>)> {
        let lake = s.bronze_reader()?;
        let (mut tables, mut bad) = (crate::switch::Tables::default(), vec![]);
        while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let (ns, t) = name.split_once('.').unwrap_or(("", name));
            let q = |n: &str| n.replace('"', "\"\"");
            let sql = format!("SELECT * FROM iceberg.\"{}\".\"{}\" LIMIT 1", q(ns), q(t));
            match lake.query(&sql).map_err(|e| e.to_string()) {
                Ok(_) => tables.read += 1,
                // Read, and only then not to be written as text.
                Err(e) if e.contains("has no text form here") => tables.read += 1,
                // The table, and not one of its files.
                Err(e) if e.contains(&format!("table 'iceberg.{name}' not found")) => {
                    tables.absent += 1
                }
                Err(e) => bad.push((name.clone(), e)),
            }
        }
        Ok((tables, bad))
    };
    std::thread::scope(|sc| {
        let all: Vec<_> = (0..4).map(|_| sc.spawn(one)).collect();
        let mut out = (crate::switch::Tables::default(), vec![]);
        for t in all {
            let (tables, bad) = t
                .join()
                .map_err(|_| anyhow::anyhow!("reading the lake failed"))??;
            out.0.read += tables.read;
            out.0.absent += tables.absent;
            out.1.extend(bad);
        }
        out.1.sort();
        Ok(out)
    })
}

/// The tables of this project, bronze's and silver's: another project may be in the same catalog.
fn tables(s: &Settings, plan: &Plan, repo: &Path) -> Result<Vec<String>> {
    let mut all: Vec<String> = plan.tables.iter().map(lake_name).collect();
    if repo.join("dbt/dbt_project.yml").is_file() && s.native.silver {
        let nodes = nodes(s, repo)?;
        all.extend(
            nodes
                .iter()
                .filter_map(|n| n["table"].as_str().map(str::to_string)),
        );
    }
    Ok(all)
}

/// Compaction, expiry and orphan files for this project's tables, with nothing else of it running.
/// `policy` goes to `ekos-lake maintain` as it is.
pub fn maintain(
    s: &Settings,
    plan: &Plan,
    repo: &Path,
    policy: &[String],
    each: impl FnMut(Value) -> Result<()>,
) -> Result<bool> {
    require(s)?;
    let tables = tables(s, plan, repo)?;
    let _turn = turn(repo, true)?;
    let mut args = vec!["maintain".to_string()];
    args.extend(tables.iter().map(|t| format!("--table={t}")));
    args.extend(policy.iter().cloned());
    Ok(Lake::start(s, &args, None)?.lines(each)?.0)
}

/// A catalog move as `lakehouse catalog move` was asked for it.
pub struct Move {
    /// The new `lake.toml`.
    pub to: PathBuf,
    pub copy_files: bool,
    pub forget: bool,
    pub apply: bool,
    pub jobs: usize,
}

/// Gives this project's tables to another catalog, with nothing else of it running; then the project's
/// `lake.toml` is the new one, and the old one is kept beside it. Returns where, when it was applied.
pub fn move_catalog(
    s: &Settings,
    plan: &Plan,
    repo: &Path,
    m: &Move,
    each: impl FnMut(Value) -> Result<()>,
) -> Result<Option<PathBuf>> {
    require(s)?;
    let now = s.native.config();
    let text = std::fs::read_to_string(&m.to).with_context(|| m.to.display().to_string())?;
    ensure!(
        std::fs::canonicalize(&m.to)? != std::fs::canonicalize(&now)?,
        "{} is the project's configuration of now: write the new catalog's into a file of its own",
        now.display()
    );
    let tables = tables(s, plan, repo)?;
    let _turn = turn(repo, true)?;
    let mut args = vec![
        "move".to_string(),
        "--to".into(),
        m.to.display().to_string(),
        format!("--jobs={}", m.jobs),
    ];
    for (flag, on) in [
        ("--copy-files", m.copy_files),
        ("--forget", m.forget),
        ("--apply", m.apply),
    ] {
        if on {
            args.push(flag.into());
        }
    }
    args.extend(tables.iter().map(|t| format!("--table={t}")));
    let (ok, said) = Lake::start(s, &args, None)?.lines(each)?;
    ensure!(
        ok,
        "not every table can be moved; run it again when the cause is gone, and those that went stay: {said}"
    );
    if !m.apply {
        return Ok(None);
    }
    let kept = now.with_extension("toml.before-move");
    std::fs::rename(&now, &kept).with_context(|| now.display().to_string())?;
    std::fs::write(&now, text).with_context(|| now.display().to_string())?;
    Ok(Some(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn postgres() -> Settings {
        Settings {
            source: Some("db.example:5433".into()),
            source_database: Some("shop".into()),
            source_user: Some("reader".into()),
            ..Default::default()
        }
    }

    #[test]
    fn the_source_is_written_without_its_password() {
        let p = source_properties(&postgres(), false).unwrap();
        assert_eq!(
            p,
            "connector.class=io.debezium.connector.postgresql.PostgresConnector\n\
             database.hostname=db.example\ndatabase.port=5433\ndatabase.dbname=shop\n\
             database.user=reader\ndatabase.password=${env:EKOS_LAKE_SOURCE_PASSWORD}\n"
        );
        let mut s = postgres();
        s.source_user = Some("a\ndatabase.password=x".into());
        assert!(source_properties(&s, false).is_err());
    }

    #[test]
    fn each_engine_has_its_own_reader() {
        let of = |engine: SourceEngine, connect: &str, mariadb: bool| {
            let db = serde_json::json!({
                "name": "db", "kind": "oracle", "connect": connect, "user": "reader",
                "password-env": "P", "owners": ["shop", "stock"]
            });
            let s = Settings {
                source_engine: Some(engine),
                database: Some(serde_json::from_value(db).unwrap()),
                ..Default::default()
            };
            source_properties(&s, mariadb)
                .map(|p| p.lines().map(str::to_string).collect::<Vec<_>>())
        };
        let has = |p: Vec<String>, want: &[&str]| {
            for w in want {
                assert!(p.iter().any(|l| l == w), "{w} in {p:?}");
            }
        };
        has(
            of(SourceEngine::ORACLE, "ora:1522/XEPDB1", false).unwrap(),
            &[
                "connector.class=io.debezium.connector.oracle.OracleConnector",
                "database.port=1522",
                "database.dbname=XEPDB1",
                "database.user=reader",
            ],
        );
        has(
            of(
                SourceEngine::SQLSERVER,
                "ms/Sales?trust-server-certificate=true",
                false,
            )
            .unwrap(),
            &[
                "database.hostname=ms",
                "database.port=1433",
                "database.names=Sales",
                "database.trustServerCertificate=true",
            ],
        );
        for (mariadb, class) in [
            (false, "mysql.MySqlConnector"),
            (true, "mariadb.MariaDbConnector"),
        ] {
            has(
                of(SourceEngine::MYSQL, "my:3307", mariadb).unwrap(),
                &[
                    &format!("connector.class=io.debezium.connector.{class}"),
                    "database.include.list=shop,stock",
                    "bigint.unsigned.handling.mode=precise",
                ],
            );
        }
        let e = of(SourceEngine::from_static("sap"), "x", false);
        assert!(e.unwrap_err().to_string().contains("no reader for a sap"));
    }

    #[test]
    fn a_password_that_is_not_set_is_named() {
        let mut s = postgres();
        s.source_password_env = Some("EKOS_TEST_NO_SUCH_VARIABLE".into());
        let e = password(&s).unwrap_err().to_string();
        assert!(e.contains("EKOS_TEST_NO_SUCH_VARIABLE"), "{e}");
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("p");
        std::fs::write(&f, "s3 cret\n").unwrap();
        s.source_password_file = Some(f.display().to_string());
        assert_eq!(password(&s).unwrap(), "s3 cret");
    }

    #[test]
    fn a_paused_table_is_read_from_the_last_sync() {
        let d = tempfile::tempdir().unwrap();
        assert!(paused(d.path()).is_empty());
        std::fs::create_dir(d.path().join(".lakehouse")).unwrap();
        std::fs::write(
            d.path().join(".lakehouse/status.json"),
            r#"{"public.a": ["active", null], "public.b": ["paused", "lakehouse/x"]}"#,
        )
        .unwrap();
        let p = paused(d.path());
        assert_eq!(
            p.into_iter().collect::<Vec<_>>(),
            [("public.b".into(), "lakehouse/x".into())]
        );
    }

    #[test]
    fn maintenance_waits_for_a_step_and_steps_do_not_wait_for_each_other() {
        let d = tempfile::tempdir().unwrap();
        let a = turn(d.path(), false).unwrap();
        let _b = turn(d.path(), false).unwrap();
        let f = std::fs::File::open(d.path().join(".lakehouse/native.lock")).unwrap();
        assert!(f.try_lock().is_err());
        drop((a, _b));
        // A process that another test starts just now has the file too, until it is running.
        let free = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            f.try_lock().is_ok()
        });
        assert!(free);
    }
}
