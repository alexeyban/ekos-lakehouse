//! EKOS RFC 0303: the `cdc` load mode. The plan proposes it where ekos-cdc's preflight passes
//! (§7); `lakehouse cdc run` runs ekos-cdc on the generated configuration and turns its progress
//! lines into `LakehouseCdcProgress` facts (§6); `reconcile` waits for bronze to reach the
//! source's current SCN before it compares (§7).
//!
//! The lakehouse moves no rows here: ekos-cdc writes bronze through its Iceberg sink.

use crate::settings::Settings;
use anyhow::{Context, Result, bail};
use ekos_kir::{KirId, KirObject, ObjectKind};
use ekos_lakehouse_bronze::cdc::{CdcTarget, render};
use ekos_lakehouse_bronze::{LoadMode, Plan};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, Seek};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const PROGRESS_KIND: &str = "LakehouseCdcProgress";

/// What ekos-cdc's preflight said (its `--json` document), or why it could not run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Preflight {
    pub ok: bool,
    #[serde(default)]
    pub checks: Vec<Value>,
    #[serde(default)]
    pub script: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Preflight {
    /// EKOS RFC 0307: tables a per-table check keeps out of `cdc` while the rest stream — ekos-cdc's
    /// optional `generated columns of <schema.table>` check (a generated column the WAL does not
    /// carry). Lower-case `schema.table` → the check's detail.
    pub fn table_limits(&self) -> BTreeMap<String, String> {
        // Per-table limits ekos-cdc reports: PostgreSQL's generated columns (EKOS RFC 0307), MySQL's
        // columns of types it leaves out of a change (EKOS RFC 0306).
        const PREFIXES: &[&str] = &["generated columns of ", "column types of "];
        self.checks
            .iter()
            .filter(|c| c["ok"] == json!(false))
            .filter_map(|c| {
                let name = c["name"].as_str()?;
                let table = PREFIXES
                    .iter()
                    .find_map(|p| name.strip_prefix(p))?
                    .trim_end_matches(" (optional)");
                Some((
                    table.to_lowercase(),
                    c["detail"].as_str().unwrap_or("").to_string(),
                ))
            })
            .collect()
    }

    /// The failed checks' names, for a plan note.
    pub fn failed(&self) -> Vec<String> {
        self.checks
            .iter()
            // A check named `… (optional)` never blocks (ekos-cdc's `passed`).
            .filter(|c| {
                c["ok"] == json!(false) && !c["name"].as_str().unwrap_or("").ends_with("(optional)")
            })
            .filter_map(|c| c["name"].as_str().map(String::from))
            .collect()
    }
}

pub use ekos_lakehouse_bronze::cdc::not_streamable;

/// The tables `propose` would stream (`SCHEMA.TABLE`).
pub fn candidates(plan: &Plan) -> Vec<String> {
    let mut v: Vec<String> = plan
        .tables
        .iter()
        .filter(|t| not_streamable(t).is_none())
        .map(|t| format!("{}.{}", t.schema, t.table))
        .collect();
    v.sort();
    v
}

/// The project's ekos-cdc state: offsets, schema history, progress lines, run-time config.
pub fn state_dir(ctx: &ekos::extension::CommandContext<'_>) -> PathBuf {
    ctx.config.ekos_dir(ctx.cwd).join("lakehouse/cdc")
}

/// The run-time configuration: the generated one plus where the run keeps its state.
pub fn runtime_properties(base: &str, dir: &Path, source: &str) -> String {
    format!(
        "{base}offset.storage.file.filename={}\nschema.history.internal.file.filename={}\nekos.progress.file={}\n",
        dir.join(format!("{source}.offsets.json")).display(),
        dir.join(format!("{source}.history.jsonl")).display(),
        dir.join(format!("{source}.progress.jsonl")).display(),
    )
}

/// ekos-cdc's configuration with the project's lake as its sink. The generated one names the catalog of the
/// plan's settings; a native project's tables are where `lake.toml` says.
fn sink_of(settings: &Settings, base: &str) -> Result<String> {
    use ekos_lakehouse_lake_client::config::{CDC_SINK, LakeConfig};
    if !settings.native.enabled {
        return Ok(base.to_string());
    }
    let lake = LakeConfig::read(&settings.native.config())?.cdc_sink()?;
    let own = base.lines().filter(|l| !l.starts_with(CDC_SINK));
    let lines: Vec<&str> = own.chain(lake.iter().map(String::as_str)).collect();
    Ok(lines.join("\n") + "\n")
}

/// Run `ekos-cdc preflight --json` for `tables`. Never fails: a missing binary or an
/// unreadable answer is a preflight that did not pass, with the reason.
pub fn preflight(
    settings: &Settings,
    target: &CdcTarget,
    namespace_prefix: &str,
    tables: &[String],
    dir: &Path,
) -> Preflight {
    let fail = |e: String| Preflight {
        error: Some(e),
        ..Default::default()
    };
    if tables.is_empty() {
        return fail("no table has a primary key and no LOB column".into());
    }
    if let Err(e) = std::fs::create_dir_all(dir) {
        return fail(format!("{}: {e}", dir.display()));
    }
    let path = dir.join("preflight.properties");
    let base = match sink_of(settings, &render(target, namespace_prefix, tables)) {
        Ok(b) => b,
        Err(e) => return fail(format!("{e:#}")),
    };
    let text = runtime_properties(&base, dir, &target.source);
    if let Err(e) = std::fs::write(&path, text) {
        return fail(format!("{}: {e}", path.display()));
    }
    let bin = settings.cdc.binary();
    let out = std::process::Command::new(&bin)
        .args(["preflight", "--json", "--config"])
        .arg(&path)
        .env_remove("EKOS_CDC_LOG_FORMAT")
        .output();
    match out {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => fail(format!(
            "`{bin}` is not installed or not on PATH ([extensions.lakehouse.cdc] binary)"
        )),
        Err(e) => fail(format!("{bin}: {e}")),
        Ok(o) => match serde_json::from_slice::<Preflight>(&o.stdout) {
            Ok(p) => p,
            Err(_) => {
                let err = String::from_utf8_lossy(&o.stderr);
                fail(format!(
                    "ekos-cdc preflight gave no answer: {}",
                    err.lines().last().unwrap_or("").trim()
                ))
            }
        },
    }
}

/// EKOS RFC 0303 §7: with a passing preflight, every streamable table is proposed as `cdc`;
/// otherwise each keeps its batch mode and the plan says why. Returns lines for stderr.
pub fn propose(plan: &mut Plan, pf: &Preflight) -> Vec<String> {
    let mut out = vec![];
    if !pf.ok {
        let why = match (&pf.error, pf.failed()) {
            (Some(e), _) => e.clone(),
            (None, f) => format!(
                "the preflight's checks {} fail (`lakehouse cdc preflight` prints the DBA script)",
                f.join(", ")
            ),
        };
        out.push(format!("cdc not proposed: {why}"));
        for t in plan.tables.iter_mut() {
            if not_streamable(t).is_none() {
                t.decision.notes.push(format!("cdc not proposed: {why}"));
            }
        }
        return out;
    }
    // What the preflight proved, and where the changes are read from, per engine.
    let sqlserver = plan
        .settings
        .cdc
        .as_ref()
        .is_some_and(|c| c.engine == ekos_lakehouse_bronze::SourceEngine::SQLSERVER);
    let postgres = plan
        .settings
        .cdc
        .as_ref()
        .is_some_and(|c| c.engine == ekos_lakehouse_bronze::SourceEngine::POSTGRES);
    let mysql = plan
        .settings
        .cdc
        .as_ref()
        .is_some_and(|c| c.engine == ekos_lakehouse_bronze::SourceEngine::MYSQL);
    let (checked, log) = if sqlserver {
        (
            "CDC enabled on the database and the table, the agent running, grants",
            "the table's change table (EKOS RFC 0305)",
        )
    } else if postgres {
        (
            "logical decoding, the replication role, the publication, each table's replica identity",
            "the write-ahead log through a logical replication slot (EKOS RFC 0307)",
        )
    } else if mysql {
        (
            "the row-based binlog with full row images, the replication grants",
            "the binlog, read as a replica (EKOS RFC 0306)",
        )
    } else {
        ("archive log, supplemental logging, grants", "the redo log")
    };
    let blocked = pf.table_limits();
    let mut n = 0;
    for t in plan.tables.iter_mut() {
        if let Some(why) = not_streamable(t) {
            t.decision
                .notes
                .push(format!("stays batch, not cdc: {why}"));
            continue;
        }
        if let Some(why) = blocked.get(&format!("{}.{}", t.schema, t.table).to_lowercase()) {
            t.decision
                .notes
                .push(format!("stays batch, not cdc: {why}"));
            continue;
        }
        let before = match &t.decision.mode {
            LoadMode::Full => "full".to_string(),
            LoadMode::Incremental { watermark, .. } => format!("incremental by {watermark}"),
            LoadMode::Cdc => continue,
        };
        t.decision.mode = LoadMode::Cdc;
        t.decision.deletes = None;
        t.decision.evidence.push(format!(
            "ekos-cdc preflight passed ({checked}): every insert, update and delete is read from \
             {log}, so cdc replaces {before} (EKOS RFC 0303)"
        ));
        n += 1;
    }
    out.push(format!(
        "cdc proposed for {n} tables (ekos-cdc preflight passed)"
    ));
    out
}

/// One progress line of ekos-cdc (`ekos.progress.file`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProgressLine {
    pub ts_ms: i64,
    #[serde(default)]
    pub offset: Value,
    #[serde(default)]
    pub events: BTreeMap<String, u64>,
    #[serde(default)]
    pub milliseconds_behind_source: u64,
}

/// Progress lines added since `pos` (a byte offset), and the new offset.
pub fn read_progress(path: &Path, pos: u64) -> Result<(Vec<ProgressLine>, u64)> {
    let Ok(mut f) = std::fs::File::open(path) else {
        return Ok((vec![], pos));
    };
    let len = f.metadata()?.len();
    let start = if len < pos { 0 } else { pos };
    f.seek(std::io::SeekFrom::Start(start))?;
    let mut lines = vec![];
    let mut read = start;
    for l in std::io::BufReader::new(f).lines() {
        let l = l?;
        // A line still being written has no newline yet: stop before it.
        let Ok(p) = serde_json::from_str::<ProgressLine>(&l) else {
            break;
        };
        read += l.len() as u64 + 1;
        lines.push(p);
    }
    Ok((lines, read))
}

fn fact_id(source: &str, minute: i64) -> KirId {
    KirId(uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        format!("lakehouse-cdc-progress:{source}:{minute}").as_bytes(),
    ))
}

/// Fold lines into one `LakehouseCdcProgress` fact: the last position and lag, events summed
/// per table (the topic's `SCHEMA.TABLE`). Never a row value.
pub fn progress_fact(source: &str, lines: &[ProgressLine]) -> Option<KirObject> {
    let last = lines.last()?;
    let mut events: BTreeMap<String, u64> = BTreeMap::new();
    for l in lines {
        for (topic, n) in &l.events {
            let table = topic
                .strip_prefix(&format!("{source}."))
                .unwrap_or(topic)
                .to_string();
            *events.entry(table).or_default() += n;
        }
    }
    let minute = last.ts_ms / 60_000;
    let mut obj = KirObject::new(
        format!("{source} cdc progress {minute}"),
        ObjectKind::Custom(PROGRESS_KIND.into()),
    );
    obj.id = fact_id(source, minute);
    obj.properties.insert("source".into(), json!(source));
    obj.properties.insert("at_ms".into(), json!(last.ts_ms));
    obj.properties.insert("offset".into(), last.offset.clone());
    obj.properties.insert(
        "milliseconds_behind_source".into(),
        json!(last.milliseconds_behind_source),
    );
    obj.properties
        .insert("events".into(), json!(events.values().sum::<u64>()));
    obj.properties.insert("tables".into(), json!(events));
    Some(obj)
}

/// `lakehouse cdc run`: ekos-cdc on the deployed plan's configuration, until it stops. Its
/// progress becomes a fact at most once a minute, and once more when it stops.
pub fn run(
    settings: &Settings,
    plan: &Plan,
    dir: &Path,
    record: &mut dyn FnMut(&KirObject) -> Result<()>,
) -> Result<std::process::ExitStatus> {
    let Some((_, base)) = ekos_lakehouse_bronze::cdc::properties(plan) else {
        bail!("the deployed plan streams no table (no table is in cdc mode)");
    };
    let target = plan
        .settings
        .cdc
        .as_ref()
        .expect("properties imply a target");
    std::fs::create_dir_all(dir)?;
    let config = dir.join(format!("{}.properties", target.source));
    let base = sink_of(settings, &base)?;
    std::fs::write(&config, runtime_properties(&base, dir, &target.source))?;
    let progress = dir.join(format!("{}.progress.jsonl", target.source));
    let mut pos = std::fs::metadata(&progress).map(|m| m.len()).unwrap_or(0);
    let bin = settings.cdc.binary();
    eprintln!("lakehouse cdc: {bin} run --config {}", config.display());
    let mut child = std::process::Command::new(&bin)
        .arg("run")
        .arg("--config")
        .arg(&config)
        .spawn()
        .with_context(|| format!("start {bin}"))?;
    let mut pending: Vec<ProgressLine> = vec![];
    let mut last_fact = Instant::now();
    loop {
        let status = child.try_wait()?;
        let (lines, p) = read_progress(&progress, pos)?;
        pos = p;
        pending.extend(lines);
        if (status.is_some() || last_fact.elapsed() >= Duration::from_secs(60))
            && let Some(obj) = progress_fact(&target.source, &pending)
        {
            if let Err(e) = record(&obj) {
                eprintln!("warning: the cdc progress fact was not recorded: {e}");
            }
            pending.clear();
            last_fact = Instant::now();
        }
        if let Some(s) = status {
            return Ok(s);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// A SQL Server LSN (`0000002a:000004f8:0003`, or the 20 hex digits of `CONVERT(…, 2)`) as one
/// number: LSNs order as their bytes do.
pub fn lsn(text: &str) -> Option<u128> {
    let hex: String = text.trim().trim_start_matches("0x").replace(':', "");
    (!hex.is_empty())
        .then(|| u128::from_str_radix(&hex, 16).ok())
        .flatten()
}

/// The position of the stored offset, when ekos-cdc has stored one: Oracle's SCN, or SQL
/// Server's commit LSN (EKOS RFC 0322) — the lowest over the databases a SQL Server source reads.
pub fn stored_position(dir: &Path, source: &str) -> Option<u128> {
    let text = std::fs::read_to_string(dir.join(format!("{source}.offsets.json"))).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    // Oracle: `{"offset": {"scn": "…"}}`. SQL Server: one position per database,
    // `{"offset": {"AdventureWorks2022": {"commit_lsn": "…"}}}`.
    v.as_array()?
        .iter()
        .filter_map(|e| e.get("offset"))
        .flat_map(|o| match o.get("scn").and_then(Value::as_str) {
            Some(scn) => vec![scn.parse().ok()],
            // EKOS RFC 0307: PostgreSQL's confirmed position, a number.
            None if o.get("ekos_confirmed").is_some() => {
                vec![o["ekos_confirmed"].as_u64().map(u128::from)]
            }
            // EKOS RFC 0306: MySQL's binlog file and position, as one number.
            None if o.get("file").is_some() => vec![binlog_position(
                o["file"].as_str().unwrap_or_default(),
                o["pos"].as_u64().unwrap_or(0),
            )],
            None => o
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .map(|d| d.get("commit_lsn").and_then(Value::as_str).and_then(lsn))
                .collect(),
        })
        .collect::<Option<Vec<u128>>>()?
        .into_iter()
        .min()
}

/// The source's current position, read through the lakehouse's own source session: Oracle's
/// current SCN, or (EKOS RFC 0322) the newest change of the streamed `tables` (`SCHEMA.TABLE`) in
/// SQL Server's change tables. Not `sys.fn_cdc_get_max_lsn()`: the capture job records idle
/// marks there (transaction id `0x00`), which no change, and so no stored offset, ever reaches.
pub fn source_position(
    reader: &dyn ekos_migrate_validate::EngineReader,
    tables: &[String],
) -> Result<u128> {
    if reader.dialect().name() == "sqlserver" {
        return sqlserver_position(reader, tables);
    }
    if reader.dialect().name() == "mysql" {
        // EKOS RFC 0306: the binlog's end. ekos-cdc's offset reaches it once every transaction
        // before it is in bronze (a heartbeat moves it past what no captured table wrote).
        for sql in ["SHOW BINARY LOG STATUS", "SHOW MASTER STATUS"] {
            if let Ok(rows) = reader.query(sql)
                && let Some(r) = rows.first()
                && let (Some(f), Some(p)) = (r.first(), r.get(1))
                && let Some(n) = binlog_position(f, p.trim().parse().unwrap_or(0))
            {
                return Ok(n);
            }
        }
        bail!("the source's binlog position could not be read (SHOW BINARY LOG STATUS)");
    }
    if reader.dialect().name() == "postgres" {
        // EKOS RFC 0307: the current WAL position, as a number. ekos-cdc's confirmed position
        // reaches it once every transaction committed before it is in bronze (an idle keepalive
        // moves it past WAL no captured table wrote).
        let rows = reader
            .query("SELECT (pg_current_wal_lsn() - '0/0'::pg_lsn)::text")
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        return rows
            .first()
            .and_then(|r| r.first())
            .and_then(|v| v.trim().parse().ok())
            .ok_or_else(|| anyhow::anyhow!("the source's current WAL position could not be read"));
    }
    for sql in [
        "SELECT TO_CHAR(current_scn) FROM v$database",
        "SELECT TO_CHAR(TIMESTAMP_TO_SCN(SYSTIMESTAMP)) FROM dual",
    ] {
        if let Ok(rows) = reader.query(sql)
            && let Some(v) = rows.first().and_then(|r| r.first())
            && let Ok(n) = v.trim().parse()
        {
            return Ok(n);
        }
    }
    bail!("the source's current SCN could not be read (v$database or TIMESTAMP_TO_SCN)")
}

/// A binlog position as one number: the file's sequence number, then the position in it.
pub fn binlog_position(file: &str, pos: u64) -> Option<u128> {
    let seq: u128 = file.rsplit('.').next()?.parse().ok()?;
    Some((seq << 64) | u128::from(pos))
}

/// The newest `__$start_lsn` in the change tables of `tables`; 0 when they hold no change.
fn sqlserver_position(
    reader: &dyn ekos_migrate_validate::EngineReader,
    tables: &[String],
) -> Result<u128> {
    if tables.is_empty() {
        return Ok(0);
    }
    let list = tables
        .iter()
        .map(|t| format!("N'{}'", t.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(", ");
    let err = |e: ekos_migrate_validate::ReadError| anyhow::anyhow!("{e}");
    let instances = reader
        .query(&format!(
            "SELECT ct.capture_instance FROM cdc.change_tables ct \
             JOIN sys.tables t ON t.object_id = ct.source_object_id \
             JOIN sys.schemas s ON s.schema_id = t.schema_id \
             WHERE s.name + N'.' + t.name IN ({list})"
        ))
        .map_err(err)?;
    if instances.is_empty() {
        return Ok(0);
    }
    let union = instances
        .iter()
        .filter_map(|r| r.first())
        .map(|i| {
            format!(
                "SELECT MAX(__$start_lsn) AS l FROM cdc.[{}]",
                format!("{i}_CT").replace(']', "]]")
            )
        })
        .collect::<Vec<_>>()
        .join(" UNION ALL ");
    let rows = reader
        .query(&format!(
            "SELECT CONVERT(varchar(30), MAX(l), 2) FROM ({union}) x"
        ))
        .map_err(err)?;
    Ok(rows
        .first()
        .and_then(|r| r.first())
        .and_then(|v| lsn(v))
        .unwrap_or(0))
}

/// RFC 0303 §7: wait until ekos-cdc's stored offset — written only after its sink committed —
/// reaches `target`, so bronze holds every transaction committed before it.
pub fn quiesce(dir: &Path, source: &str, target: u128, timeout: Duration) -> Result<u128> {
    let deadline = Instant::now() + timeout;
    loop {
        let got = stored_position(dir, source).unwrap_or(0);
        if got >= target {
            return Ok(got);
        }
        if Instant::now() >= deadline {
            bail!(
                "bronze did not reach the source's position {target} in {}s (ekos-cdc's stored \
                 position is {got}); is `lakehouse cdc run` running?",
                timeout.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Create every CDC table's namespace and table and bring its columns to the plan's, as the
/// orchestrator does before a batch load (RFC 0192): ekos-cdc's sink appends to these tables.
pub fn prepare_bronze(settings: &Settings, repo: &Path, plan: &Plan) -> Result<usize> {
    use ekos_lakehouse_bronze::render;
    if settings.native.enabled {
        let tables = ekos_lakehouse_bronze::cdc::tables(plan);
        return crate::native::prepare_streamed(settings, repo, &tables);
    }
    let client = ekos_lakehouse_trino::Client::new(settings.trino_connection()?)?;
    let reader = ekos_lakehouse_trino::TrinoReader::new(settings.trino_connection()?)?;
    let s = &plan.settings;
    let cdc: Vec<&ekos_lakehouse_bronze::TablePlan> = plan
        .tables
        .iter()
        .filter(|t| matches!(t.decision.mode, LoadMode::Cdc))
        .collect();
    // What exists already, in one query per namespace: a restart touches only what is missing.
    let mut have: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        Default::default();
    let namespaces: std::collections::BTreeSet<String> =
        cdc.iter().map(|t| t.namespace.to_lowercase()).collect();
    for ns in &namespaces {
        let sql = format!(
            "SELECT table_name, column_name FROM \"{}\".information_schema.columns WHERE table_schema = '{}'",
            s.target_catalog,
            ns.replace('\'', "''")
        );
        for row in reader.read(&sql).unwrap_or_default() {
            if let [t, c] = row.as_slice() {
                have.entry(format!("{ns}.{t}"))
                    .or_default()
                    .insert(c.to_lowercase());
            }
        }
    }
    let mut done = std::collections::BTreeSet::new();
    let mut n = 0;
    for t in cdc {
        let name = format!(
            "{}.{}",
            t.namespace.to_lowercase(),
            ekos_lakehouse_bronze::iceberg_name(&t.table).to_lowercase()
        );
        let complete = have.get(&name).is_some_and(|cols| {
            t.columns
                .iter()
                .all(|m| cols.contains(&m.column.to_lowercase()))
                && t.renames.is_empty()
        });
        if complete {
            continue;
        }
        let mut sql = vec![];
        if done.insert(t.namespace.clone()) {
            sql.extend(render::statements(&render::namespace_sql(&t.namespace, s)));
        }
        if let Some(c) = render::create_sql(t, s) {
            sql.extend(render::statements(&c));
        }
        if have.contains_key(&name)
            && let Some(c) = render::schema_sql(t, s)
        {
            sql.extend(render::statements(&c));
        }
        for q in sql {
            client
                .execute(&q)
                .with_context(|| format!("{}.{}: {q}", t.schema, t.table))?;
        }
        n += 1;
    }
    Ok(n)
}

/// `lakehouse cdc status`: each CDC table's committed position in bronze (the table property
/// `ekos-cdc.progress`) and ekos-cdc's stored offset.
pub fn status(settings: &Settings, plan: &Plan, dir: &Path) -> Result<Value> {
    let s = &plan.settings;
    let streamed: Vec<_> = plan
        .tables
        .iter()
        .filter(|t| matches!(t.decision.mode, LoadMode::Cdc))
        .collect();
    let tables: Vec<Value> = if settings.native.enabled {
        let names: Vec<String> = streamed
            .iter()
            .map(|t| crate::native::lake_name(t))
            .collect();
        let at = crate::native::cdc_progress(settings, &names)?;
        streamed
            .iter()
            .zip(&names)
            .map(|(t, n)| json!({"table": format!("{}.{}", t.schema, t.table), "progress": at.get(n)}))
            .collect()
    } else {
        let reader = ekos_lakehouse_trino::TrinoReader::new(settings.trino_connection()?)?;
        let progress = |t: &ekos_lakehouse_bronze::TablePlan| -> Option<Value> {
            let sql = format!(
                "SELECT value FROM \"{}\".\"{}\".\"{}$properties\" WHERE key = 'ekos-cdc.progress'",
                s.target_catalog,
                t.namespace.to_lowercase(),
                ekos_lakehouse_bronze::iceberg_name(&t.table).to_lowercase()
            );
            let v = reader
                .read(&sql)
                .ok()?
                .into_iter()
                .next()?
                .into_iter()
                .next()?;
            serde_json::from_str(&v).ok()
        };
        streamed
            .iter()
            .map(|t| json!({"table": format!("{}.{}", t.schema, t.table), "progress": progress(t)}))
            .collect()
    };
    let source = s.cdc.as_ref().map(|c| c.source.clone()).unwrap_or_default();
    Ok(json!({
        "source": source,
        "stored_position": stored_position(dir, &source).map(|p| p.to_string()),
        "tables": tables,
    }))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn when(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

/// The last preflight, kept for the console's Capture page (`preflight.json` beside the
/// configuration). Its DBA script is shown there; nothing secret is in it.
pub fn save_preflight(dir: &Path, pf: &Preflight) {
    let mut v = serde_json::to_value(pf).unwrap_or_default();
    v["at"] = json!(when(now_ms()));
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join("preflight.json"), v.to_string());
}

/// EKOS RFC 0320 §4.1 (P7.13): what the Capture page shows, from the ledger's
/// `LakehouseCdcProgress` facts, the deployed plan and the files beside ekos-cdc's configuration.
/// Pure over what it is given.
pub fn overview(plan: Option<&Plan>, dir: &Path, objects: &[KirObject], now_ms: i64) -> Value {
    let mut latest: BTreeMap<String, &KirObject> = BTreeMap::new();
    for o in objects
        .iter()
        .filter(|o| matches!(&o.kind, ObjectKind::Custom(k) if k == PROGRESS_KIND))
    {
        let Some(src) = o.properties.get("source").and_then(Value::as_str) else {
            continue;
        };
        let at = |x: &KirObject| {
            x.properties
                .get("at_ms")
                .and_then(Value::as_i64)
                .unwrap_or(0)
        };
        if latest.get(src).is_none_or(|old| at(o) >= at(old)) {
            latest.insert(src.to_string(), o);
        }
    }
    let sources: Vec<Value> = latest
        .iter()
        .map(|(src, o)| {
            let p = &o.properties;
            let at_ms = p.get("at_ms").and_then(Value::as_i64).unwrap_or(0);
            json!({
                "source": src,
                "at": when(at_ms),
                "minutes_since": (now_ms - at_ms).max(0) / 60_000,
                "lag_ms": p.get("milliseconds_behind_source"),
                "position": stored_position(dir, src).map(|x| x.to_string()),
                "offset": p.get("offset"),
                "events": p.get("events"),
            })
        })
        .collect();
    let events_of = |table: &str| -> Value {
        latest
            .values()
            .find_map(|o| o.properties.get("tables")?.get(table).cloned())
            .unwrap_or(Value::Null)
    };
    let tables: Vec<Value> = plan
        .map(|p| {
            p.tables
                .iter()
                .filter(|t| matches!(t.decision.mode, LoadMode::Cdc))
                .map(|t| {
                    let name = format!("{}.{}", t.schema, t.table);
                    json!({"table": name, "events_last_minute": events_of(&name)})
                })
                .collect()
        })
        .unwrap_or_default();
    let preflight = std::fs::read_to_string(dir.join("preflight.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let script = preflight
        .as_ref()
        .and_then(|p| p["script"].as_array())
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    json!({
        "sources": sources,
        "tables": tables,
        "preflight": preflight.as_ref().map(|p| json!({
            "at": p["at"], "ok": p["ok"], "error": p["error"],
            "failed": p["checks"].as_array().map(|c| c.iter()
                .filter(|x| x["ok"] != json!(true))
                .map(|x| x["name"].clone()).collect::<Vec<_>>()).unwrap_or_default(),
        })),
        "script": if script.is_empty() { "No DBA script: run the preflight.".to_string() } else { script },
    })
}

/// Whether a program can be run: a path that exists, or a name found on `PATH`.
fn installed(bin: &str) -> bool {
    let p = Path::new(bin);
    if p.components().count() > 1 {
        return p.is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join(bin).is_file()))
}

/// EKOS RFC 0320 §4.1: the Capture module's health — configured, installed, and something to
/// stream. Reads no ledger, so the console's menu can ask often.
pub fn health(settings: &Settings, plan: Option<&Plan>) -> Value {
    let no = |why: String| json!({"ok": false, "reason": why});
    if settings.cdc_target().is_none() {
        return no(
            "ekos-cdc is not configured for this project ([extensions.lakehouse.cdc])".into(),
        );
    }
    let bin = settings.cdc.binary();
    if !installed(&bin) {
        return no(format!("ekos-cdc is not installed: `{bin}` was not found"));
    }
    let streamed = plan.map_or(0, |p| {
        p.tables
            .iter()
            .filter(|t| matches!(t.decision.mode, LoadMode::Cdc))
            .count()
    });
    if streamed == 0 {
        return no("no table of the deployed plan is streamed (mode cdc)".into());
    }
    json!({"ok": true, "reason": format!("{streamed} table(s) streamed by `{bin}`")})
}

pub fn command() -> clap::Command {
    let json_flag = || {
        clap::Arg::new("json")
            .long("json")
            .action(clap::ArgAction::SetTrue)
            .help("Machine-readable output")
    };
    clap::Command::new("cdc")
        .about("Stream an Oracle, SQL Server, PostgreSQL, MySQL or MariaDB source into bronze with ekos-cdc (EKOS RFC 0303, 0322, 0307, 0306)")
        .subcommand_required(true)
        .subcommand(
            clap::Command::new("preflight")
                .about("Check the source for ekos-cdc (Oracle: archive log, supplemental logging; SQL Server: CDC on the database and tables, the agent; grants) and print the DBA script")
                .arg(json_flag()),
        )
        .subcommand(
            clap::Command::new("run")
                .about("Create the CDC tables in bronze, then run ekos-cdc on the deployed plan until it stops; its progress becomes ledger facts"),
        )
        .subcommand(
            clap::Command::new("resnapshot")
                .about("Read tables again while streaming goes on (an incremental snapshot, EKOS RFC 0304); needs [extensions.lakehouse.cdc] signal-table")
                .arg(
                    clap::Arg::new("table")
                        .long("table")
                        .required(true)
                        .action(clap::ArgAction::Append)
                        .help("SCHEMA.TABLE; repeat it"),
                ),
        )
        .subcommand(
            clap::Command::new("status")
                .about("Each CDC table's committed position in bronze and ekos-cdc's stored offset; read-only")
                .arg(json_flag()),
        )
        .subcommand(
            clap::Command::new("overview")
                .about("Each source's last position, lag and events, the tables streamed, the last preflight and its DBA script — from the ledger and local files only (EKOS RFC 0320's Capture page)")
                .arg(json_flag()),
        )
        .subcommand(
            clap::Command::new("health")
                .about("Whether ekos-cdc is installed and configured for this project: {\"ok\", \"reason\"} (the console's Capture module)")
                .arg(json_flag()),
        )
}

pub fn dispatch(
    ctx: &ekos::extension::CommandContext<'_>,
    m: &clap::ArgMatches,
    settings: &Settings,
) -> Result<()> {
    let dir = state_dir(ctx);
    match m.subcommand() {
        Some(("preflight", m)) => {
            let Some(target) = settings.cdc_target() else {
                bail!(
                    "cdc is not configured: an Oracle source with [extensions.lakehouse.cdc] user and \
                     cdb-service, or a SQL Server source with [extensions.lakehouse.cdc] user"
                );
            };
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock(&repo).ok();
            // Before a plan exists: every table of the source's schemas (Debezium's list is a
            // list of anchored regular expressions).
            let tables = match &plan {
                Some(p) => candidates(p),
                None => settings
                    .schemas()
                    .iter()
                    .map(|o| format!("{o}\\..*"))
                    .collect(),
            };
            let pf = preflight(
                settings,
                &target,
                &settings.plan_settings().namespace_prefix,
                &tables,
                &dir,
            );
            save_preflight(&dir, &pf);
            if m.get_flag("json") {
                println!("{}", serde_json::to_string(&pf)?);
            } else {
                if let Some(e) = &pf.error {
                    println!("cannot check: {e}");
                }
                for c in &pf.checks {
                    println!(
                        "{} {:32} {}",
                        if c["ok"] == json!(true) {
                            "ok  "
                        } else {
                            "MISS"
                        },
                        c["name"].as_str().unwrap_or(""),
                        c["detail"].as_str().unwrap_or("")
                    );
                }
                if !pf.script.is_empty() {
                    println!(
                        "\n-- DBA script (run as {}):",
                        if target.engine == ekos_lakehouse_bronze::SourceEngine::SQLSERVER {
                            "a sysadmin or the database owner"
                        } else if target.engine == ekos_lakehouse_bronze::SourceEngine::POSTGRES {
                            "a superuser or the tables' owner"
                        } else if target.engine == ekos_lakehouse_bronze::SourceEngine::MYSQL {
                            "an administrator with the GRANT OPTION"
                        } else {
                            "SYSDBA"
                        }
                    );
                    for l in &pf.script {
                        println!("{l}");
                    }
                }
                println!(
                    "\n{}",
                    if pf.ok {
                        "cdc can run"
                    } else {
                        "cdc cannot run yet"
                    }
                );
            }
            Ok(())
        }
        Some(("run", _)) => {
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock_for(&repo, settings)?;
            let n = crate::off_runtime(|| prepare_bronze(settings, &repo, &plan))?;
            eprintln!(
                "lakehouse cdc: {} bronze tables, {n} looked at, and made or brought to the plan if need be",
                ekos_lakehouse_bronze::cdc::tables(&plan).len()
            );
            let mut record = |obj: &KirObject| -> Result<()> {
                let store = crate::facts::open_store_waiting(ctx.config, ctx.cwd)?;
                store.append_object(obj)?;
                Ok(())
            };
            let status = run(settings, &plan, &dir, &mut record)?;
            if !status.success() {
                bail!("ekos-cdc stopped: {status}");
            }
            Ok(())
        }
        Some(("resnapshot", m)) => {
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock_for(&repo, settings)?;
            let Some(target) = &plan.settings.cdc else {
                bail!("the deployed plan streams no table");
            };
            if target.signal_table.is_empty() {
                bail!(
                    "set [extensions.lakehouse.cdc] signal-table, generate, and restart `lakehouse cdc run`"
                );
            }
            let streamed = ekos_lakehouse_bronze::cdc::tables(&plan);
            let tables: Vec<String> = m
                .get_many::<String>("table")
                .into_iter()
                .flatten()
                .cloned()
                .collect();
            for t in &tables {
                if !streamed.iter().any(|s| s.eq_ignore_ascii_case(t)) {
                    bail!("{t} is not streamed by ekos-cdc in the deployed plan");
                }
            }
            let config = dir.join(format!("{}.properties", target.source));
            if !config.exists() {
                bail!(
                    "{} does not exist: start `lakehouse cdc run` first",
                    config.display()
                );
            }
            let mut cmd = std::process::Command::new(settings.cdc.binary());
            cmd.arg("signal").arg("--config").arg(&config);
            for t in &tables {
                cmd.arg("--table").arg(t);
            }
            let status = cmd
                .status()
                .with_context(|| format!("run {}", settings.cdc.binary()))?;
            if !status.success() {
                bail!("ekos-cdc signal failed: {status}");
            }
            Ok(())
        }
        Some(("overview", m)) => {
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock_for(&repo, settings).ok();
            let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
            let v = overview(plan.as_ref(), &dir, &store.all_objects()?, now_ms());
            if m.get_flag("json") {
                println!("{v}");
            } else {
                for src in v["sources"].as_array().into_iter().flatten() {
                    println!(
                        "{}  lag {} ms  position {}  last progress {}",
                        src["source"].as_str().unwrap_or("?"),
                        src["lag_ms"],
                        src["position"].as_str().unwrap_or("-"),
                        src["at"].as_str().unwrap_or("-")
                    );
                }
                println!(
                    "{} table(s) streamed",
                    v["tables"].as_array().map_or(0, Vec::len)
                );
            }
            Ok(())
        }
        Some(("health", m)) => {
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock_for(&repo, settings).ok();
            let v = health(settings, plan.as_ref());
            if m.get_flag("json") {
                println!("{v}");
            } else {
                println!(
                    "{}: {}",
                    if v["ok"] == json!(true) {
                        "ok"
                    } else {
                        "not available"
                    },
                    v["reason"].as_str().unwrap_or("")
                );
            }
            Ok(())
        }
        Some(("status", m)) => {
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock_for(&repo, settings)?;
            let v = crate::off_runtime(|| status(settings, &plan, &dir))?;
            if m.get_flag("json") {
                println!("{v}");
            } else {
                println!(
                    "source {}  stored offset position {}",
                    v["source"].as_str().unwrap_or("?"),
                    v["stored_position"]
                );
                for t in v["tables"].as_array().into_iter().flatten() {
                    let p = &t["progress"];
                    println!(
                        "  {:<40} snapshot {:<6} commit position {}",
                        t["table"].as_str().unwrap_or(""),
                        if p["snapshot_done"] == json!(true) {
                            "done"
                        } else {
                            "-"
                        },
                        p["commit_scn"].as_str().unwrap_or("-")
                    );
                }
            }
            Ok(())
        }
        other => bail!("unknown cdc command {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EKOS RFC 0320 §4.1 (P7.13): the Capture page's data — the latest progress per source, the
    /// tables streamed with their last events, and the last preflight with its DBA script.
    #[test]
    fn the_overview_shows_lag_tables_and_the_last_preflight() {
        let d = tempfile::tempdir().unwrap();
        let settings = ekos_lakehouse_bronze::plan::PlanSettings {
            source_engine: ekos_lakehouse_bronze::SourceEngine::ORACLE,
            ..Default::default()
        };
        let mut plan = ekos_lakehouse_bronze::plan::plan_with(
            &[
                source("C_INVOICE", true, false),
                source("T_REPORT", false, false),
            ],
            &settings,
            &Default::default(),
        );
        propose(
            &mut plan,
            &Preflight {
                ok: true,
                ..Default::default()
            },
        );
        let line = |ts: i64, lag: u64, n: u64| ProgressLine {
            ts_ms: ts,
            offset: json!({"scn": ts.to_string()}),
            events: [("idem.ADEMPIERE.C_INVOICE".to_string(), n)].into(),
            milliseconds_behind_source: lag,
        };
        let older = progress_fact("idem", &[line(60_000, 900, 4)]).unwrap();
        let newer = progress_fact("idem", &[line(180_000, 12, 2)]).unwrap();
        let empty = overview(Some(&plan), d.path(), &[], 0);
        assert!(empty["sources"].as_array().unwrap().is_empty());
        assert!(
            empty["script"]
                .as_str()
                .unwrap()
                .contains("run the preflight")
        );

        save_preflight(
            d.path(),
            &Preflight {
                ok: false,
                checks: vec![json!({"name": "supplemental logging", "ok": false})],
                script: vec!["ALTER DATABASE ADD SUPPLEMENTAL LOG DATA;".into()],
                error: None,
            },
        );
        let v = overview(Some(&plan), d.path(), &[newer, older], 240_000);
        let src = &v["sources"][0];
        assert_eq!(src["source"], "idem");
        assert_eq!(src["lag_ms"], json!(12), "the newest fact");
        assert_eq!(src["minutes_since"], json!(1));
        assert_eq!(
            v["tables"],
            json!([{"table": "ADEMPIERE.C_INVOICE", "events_last_minute": 2}])
        );
        assert_eq!(v["preflight"]["ok"], json!(false));
        assert_eq!(v["preflight"]["failed"], json!(["supplemental logging"]));
        assert_eq!(v["script"], "ALTER DATABASE ADD SUPPLEMENTAL LOG DATA;");
    }

    #[test]
    fn a_program_is_installed_when_its_path_or_name_resolves() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("ekos-cdc");
        assert!(!installed(bin.to_str().unwrap()));
        std::fs::write(&bin, "").unwrap();
        assert!(installed(bin.to_str().unwrap()));
        assert!(installed("sh"), "found on PATH");
        assert!(!installed("surely-not-a-program-ekos-cdc"));
    }

    #[test]
    fn progress_lines_fold_into_one_fact_without_values() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("p.jsonl");
        std::fs::write(
            &p,
            "{\"ts_ms\":120000,\"offset\":{\"scn\":\"10\"},\"events\":{\"idem.ADEMPIERE.C_ORDER\":3},\"milliseconds_behind_source\":40}\n\
             {\"ts_ms\":130000,\"offset\":{\"scn\":\"12\"},\"events\":{\"idem.ADEMPIERE.C_ORDER\":2,\"idem.ADEMPIERE.C_INVOICE\":1},\"milliseconds_behind_source\":7}\n\
             {\"ts_ms\":1400",
        )
        .unwrap();
        let (lines, pos) = read_progress(&p, 0).unwrap();
        assert_eq!(lines.len(), 2);
        let (none, same) = read_progress(&p, pos).unwrap();
        assert!(none.is_empty());
        assert_eq!(same, pos);
        let f = progress_fact("idem", &lines).unwrap();
        assert_eq!(f.properties["events"], json!(6));
        assert_eq!(f.properties["tables"]["ADEMPIERE.C_ORDER"], json!(5));
        assert_eq!(f.properties["offset"]["scn"], json!("12"));
        assert_eq!(f.properties["milliseconds_behind_source"], json!(7));
        assert_eq!(f.id, fact_id("idem", 2));
    }

    #[test]
    fn stored_positions_read_the_connect_offset_layout() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("s.offsets.json"),
            r#"[{"partition":{"server":"s"},"offset":{"scn":"4770","commit_scn":null}}]"#,
        )
        .unwrap();
        assert_eq!(stored_position(d.path(), "s"), Some(4770));
        assert_eq!(stored_position(d.path(), "other"), None);
        assert!(quiesce(d.path(), "s", 4770, Duration::from_millis(1)).is_ok());
        assert!(quiesce(d.path(), "s", 4771, Duration::from_millis(1)).is_err());
        // EKOS RFC 0322: SQL Server's offset is a commit LSN per database.
        std::fs::write(
            d.path().join("aw.offsets.json"),
            r#"[{"partition":{"server":"aw"},"offset":{"AW":{"commit_lsn":"0000002a:000004f8:0003","change_lsn":"0000002a:000004f8:0002"},"AW2":{"commit_lsn":"0000002b:00000001:0001"}}}]"#,
        )
        .unwrap();
        // EKOS RFC 0306: MySQL's offset is a binlog file and position.
        std::fs::write(
            d.path().join("my.offsets.json"),
            r#"[{"partition":{"server":"my"},"offset":{"ts_sec":1,"file":"mysql-bin.000003","pos":311481,"gtids":"u:1-9"}}]"#,
        )
        .unwrap();
        let my = stored_position(d.path(), "my").unwrap();
        assert_eq!(Some(my), binlog_position("mysql-bin.000003", 311481));
        assert!(binlog_position("mysql-bin.000004", 4).unwrap() > my);
        let p = stored_position(d.path(), "aw").unwrap();
        assert_eq!(p, lsn("0000002A000004F80003").unwrap());
        assert!(lsn("0000002A000004F80004").unwrap() > p);
    }

    fn source(name: &str, key: bool, lob: bool) -> ekos_lakehouse_bronze::SourceTable {
        let col = |n: &str, ty: &str, trino: &str| ekos_lakehouse_bronze::SourceColumn {
            name: n.into(),
            pg_type: ty.into(),
            kind: ekos_lakehouse_bronze::TypeKind::Base,
            not_null: false,
            trino_type: Some(trino.into()),
            numeric_used: None,
            comment: None,
            enum_labels: vec![],
            pii_candidate: None,
            infinite_values: None,
            attnum: 0,
            has_default: false,
        };
        let mut columns = vec![col("ID", "NUMBER(10,0)", "decimal(10,0)")];
        if lob {
            columns.push(col("BINARYDATA", "BLOB", "varbinary"));
        }
        ekos_lakehouse_bronze::SourceTable {
            schema: "ADEMPIERE".into(),
            name: name.into(),
            oid: 0,
            columns,
            primary_key: if key { vec!["ID".into()] } else { vec![] },
            row_estimate: 10,
            update_triggers: vec![],
            foreign_keys: vec![],
            comment: None,
        }
    }

    #[test]
    fn a_passing_preflight_streams_keyed_tables_without_lobs() {
        let settings = ekos_lakehouse_bronze::plan::PlanSettings {
            source_engine: ekos_lakehouse_bronze::SourceEngine::ORACLE,
            ..Default::default()
        };
        let mut plan = ekos_lakehouse_bronze::plan::plan_with(
            &[
                source("C_INVOICE", true, false),
                source("AD_IMAGE", true, true),
                source("T_REPORT", false, false),
            ],
            &settings,
            &Default::default(),
        );
        assert_eq!(candidates(&plan), vec!["ADEMPIERE.C_INVOICE".to_string()]);
        let notes = propose(
            &mut plan,
            &Preflight {
                ok: true,
                ..Default::default()
            },
        );
        assert_eq!(
            notes,
            vec!["cdc proposed for 1 tables (ekos-cdc preflight passed)".to_string()]
        );
        let mode = |t: &str| {
            plan.tables
                .iter()
                .find(|x| x.table == t)
                .map(|x| x.decision.mode.clone())
        };
        assert_eq!(mode("C_INVOICE"), Some(LoadMode::Cdc));
        assert_ne!(mode("AD_IMAGE"), Some(LoadMode::Cdc));
        let image = plan.tables.iter().find(|x| x.table == "AD_IMAGE").unwrap();
        assert!(
            image
                .decision
                .notes
                .iter()
                .any(|n| n.contains("BINARYDATA"))
        );
    }

    /// EKOS RFC 0307: a table whose generated column the WAL does not carry stays batch; the rest
    /// still stream.
    #[test]
    fn a_table_with_unpublished_generated_columns_stays_batch() {
        let settings = ekos_lakehouse_bronze::plan::PlanSettings {
            source_engine: ekos_lakehouse_bronze::SourceEngine::POSTGRES,
            ..Default::default()
        };
        let mut plan = ekos_lakehouse_bronze::plan::plan_with(
            &[source("FILM", true, false), source("ACTOR", true, false)],
            &settings,
            &Default::default(),
        );
        let pf = Preflight {
            ok: true,
            checks: vec![json!({
                "name": "generated columns of ADEMPIERE.FILM (optional)",
                "ok": false,
                "detail": "virtual generated columns length_hours are computed on read"
            })],
            ..Default::default()
        };
        let notes = propose(&mut plan, &pf);
        assert_eq!(
            notes[0],
            "cdc proposed for 1 tables (ekos-cdc preflight passed)"
        );
        let film = plan.tables.iter().find(|x| x.table == "FILM").unwrap();
        assert_ne!(film.decision.mode, LoadMode::Cdc);
        assert!(
            film.decision
                .notes
                .iter()
                .any(|n| n.contains("length_hours"))
        );
        assert!(pf.failed().is_empty(), "an optional check is not a failure");
    }

    #[test]
    fn a_failed_preflight_proposes_nothing_and_says_why() {
        let pf = Preflight {
            ok: false,
            checks: vec![
                json!({"name": "ARCHIVELOG", "ok": false}),
                json!({"name": "DDL text (optional)", "ok": false}),
                json!({"name": "LOGMINING", "ok": true}),
            ],
            ..Default::default()
        };
        assert_eq!(pf.failed(), vec!["ARCHIVELOG".to_string()]);
        let mut plan = Plan {
            format: 1,
            settings: Default::default(),
            tables: vec![],
            refused: vec![],
        };
        let notes = propose(&mut plan, &pf);
        assert!(notes[0].contains("ARCHIVELOG"), "{notes:?}");
    }
}
