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
    /// The failed checks' names, for a plan note.
    pub fn failed(&self) -> Vec<String> {
        self.checks
            .iter()
            .filter(|c| c["ok"] == json!(false) && c["name"] != json!("DDL text (optional)"))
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
    let text = runtime_properties(
        &render(target, namespace_prefix, tables),
        dir,
        &target.source,
    );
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
    let mut n = 0;
    for t in plan.tables.iter_mut() {
        if let Some(why) = not_streamable(t) {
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
            "ekos-cdc preflight passed (archive log, supplemental logging, grants): every insert, \
             update and delete is read from the redo log, so cdc replaces {before} (EKOS RFC 0303)"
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

/// The SCN of the stored offset, when ekos-cdc has stored one.
pub fn stored_scn(dir: &Path, source: &str) -> Option<u64> {
    let text = std::fs::read_to_string(dir.join(format!("{source}.offsets.json"))).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let o = v.as_array()?.first()?.get("offset")?;
    o["scn"].as_str()?.parse().ok()
}

/// The source's current SCN, read through the lakehouse's own source session.
pub fn source_scn(reader: &dyn ekos_migrate_validate::EngineReader) -> Result<u64> {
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

/// RFC 0303 §7: wait until ekos-cdc's stored offset — written only after its sink committed —
/// reaches `target`, so bronze holds every transaction committed before it.
pub fn quiesce(dir: &Path, source: &str, target: u64, timeout: Duration) -> Result<u64> {
    let deadline = Instant::now() + timeout;
    loop {
        let got = stored_scn(dir, source).unwrap_or(0);
        if got >= target {
            return Ok(got);
        }
        if Instant::now() >= deadline {
            bail!(
                "bronze did not reach the source's SCN {target} in {}s (ekos-cdc's stored position \
                 is {got}); is `lakehouse cdc run` running?",
                timeout.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Create every CDC table's namespace and table and bring its columns to the plan's, as the
/// orchestrator does before a batch load (RFC 0192): ekos-cdc's sink appends to these tables.
pub fn prepare_bronze(settings: &Settings, plan: &Plan) -> Result<usize> {
    use ekos_lakehouse_bronze::render;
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
/// `ekos-cdc.progress`, read through Trino) and ekos-cdc's stored offset.
pub fn status(settings: &Settings, plan: &Plan, dir: &Path) -> Result<Value> {
    let reader = ekos_lakehouse_trino::TrinoReader::new(settings.trino_connection()?)?;
    let s = &plan.settings;
    let mut tables = vec![];
    for t in plan
        .tables
        .iter()
        .filter(|t| matches!(t.decision.mode, LoadMode::Cdc))
    {
        let props = format!(
            "\"{}\".\"{}\".\"{}$properties\"",
            s.target_catalog,
            t.namespace.to_lowercase(),
            ekos_lakehouse_bronze::iceberg_name(&t.table).to_lowercase()
        );
        let progress = reader
            .read(&format!(
                "SELECT value FROM {props} WHERE key = 'ekos-cdc.progress'"
            ))
            .ok()
            .and_then(|r| r.into_iter().next())
            .and_then(|r| r.into_iter().next())
            .and_then(|v| serde_json::from_str::<Value>(&v).ok());
        tables.push(json!({"table": format!("{}.{}", t.schema, t.table), "progress": progress}));
    }
    let source = s.cdc.as_ref().map(|c| c.source.clone()).unwrap_or_default();
    Ok(json!({
        "source": source,
        "stored_scn": stored_scn(dir, &source),
        "tables": tables,
    }))
}

pub fn command() -> clap::Command {
    let json_flag = || {
        clap::Arg::new("json")
            .long("json")
            .action(clap::ArgAction::SetTrue)
            .help("Machine-readable output")
    };
    clap::Command::new("cdc")
        .about("Stream an Oracle source into bronze with ekos-cdc (EKOS RFC 0303)")
        .subcommand_required(true)
        .subcommand(
            clap::Command::new("preflight")
                .about("Check the source for ekos-cdc (archive log, supplemental logging, grants) and print the DBA script")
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
                    "cdc is not configured: an Oracle source and [extensions.lakehouse.cdc] user and                      cdb-service"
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
                    println!("\n-- DBA script (run as SYSDBA):");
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
            let n = crate::off_runtime(|| prepare_bronze(settings, &plan))?;
            eprintln!(
                "lakehouse cdc: {} bronze tables, {n} created or brought to the plan",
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
        Some(("status", m)) => {
            let repo = crate::pipeline_dir(settings, ctx);
            let plan = crate::plan_cmd::read_lock_for(&repo, settings)?;
            let v = crate::off_runtime(|| status(settings, &plan, &dir))?;
            if m.get_flag("json") {
                println!("{v}");
            } else {
                println!(
                    "source {}  stored offset SCN {}",
                    v["source"].as_str().unwrap_or("?"),
                    v["stored_scn"]
                );
                for t in v["tables"].as_array().into_iter().flatten() {
                    let p = &t["progress"];
                    println!(
                        "  {:<40} snapshot {:<6} commit SCN {}",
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
    fn stored_scn_reads_the_connect_offset_layout() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("s.offsets.json"),
            r#"[{"partition":{"server":"s"},"offset":{"scn":"4770","commit_scn":null}}]"#,
        )
        .unwrap();
        assert_eq!(stored_scn(d.path(), "s"), Some(4770));
        assert_eq!(stored_scn(d.path(), "other"), None);
        assert!(quiesce(d.path(), "s", 4770, Duration::from_millis(1)).is_ok());
        assert!(quiesce(d.path(), "s", 4771, Duration::from_millis(1)).is_err());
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
