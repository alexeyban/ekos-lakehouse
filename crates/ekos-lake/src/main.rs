//! `ekos-lake`: the native lakehouse data plane (EKOS RFC 0308). The control plane (`ekos-lakehouse`)
//! plans and reconciles; this binary reads and writes the tables.

use anyhow::{Context, Result, bail};
use cdc_core::config::Config;
use clap::{Parser, Subcommand, ValueEnum};
use ekos_lakehouse_bronze::plan::{Plan, TablePlan};
use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::{Engine, columns};
use ekos_lakehouse_engine::text;
use ekos_lakehouse_lake_client::{Column, Request, Response, Tombstoned};
use ekos_lakehouse_lake_load::tombstone::tombstone;
use ekos_lakehouse_lake_load::{Cdc, Run, TableSource, load};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(name = "ekos-lake", version, about = "The native lakehouse engine")]
struct Cli {
    /// Where the tables are: catalog, storage and limits.
    #[arg(long, global = true, default_value = "lake.toml")]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run one query and print its rows. Anything that is not a query is refused.
    Query {
        sql: String,
        #[arg(long, value_enum, default_value_t = Format::Table)]
        format: Format,
    },
    /// Load source tables into bronze, as the approved plan says. One JSON line a table; a table that
    /// fails leaves bronze as it was, and the others go on.
    Load {
        /// The plan: `lakehouse.lock.json` in the pipeline repository.
        #[arg(long)]
        plan: PathBuf,
        /// The source, as an ekos-cdc configuration (`connector.class`, `database.hostname`, …).
        #[arg(long)]
        source: PathBuf,
        /// `SCHEMA.TABLE`; may be given again. Every table of the plan when absent.
        #[arg(long = "table")]
        tables: Vec<String>,
        /// `SCHEMA.TABLE` to read whole and write anew, its earlier snapshots kept: an incremental table
        /// whose old rows are no longer right. May be given again.
        #[arg(long = "whole")]
        whole: Vec<String>,
        /// Marks every row written by this run.
        #[arg(long)]
        run_id: String,
        /// The source's position, when the caller knows it.
        #[arg(long, default_value = "")]
        lsn: String,
        /// Tables read at the same time.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u16).range(1..=64))]
        jobs: u16,
    },
    /// Mark rows as deleted at the source: their keys on standard input, one JSON string a line, in the
    /// canonical form of reconciliation. `ekos-lakehouse lakehouse deletes` decides which, and guards.
    Tombstone {
        #[arg(long)]
        plan: PathBuf,
        /// `SCHEMA.TABLE`.
        #[arg(long)]
        table: String,
        /// `delete`, or `purge` for a row the lakehouse keeps in silver.
        #[arg(long, value_parser = ["delete", "purge"])]
        op: String,
        #[arg(long)]
        run_id: String,
    },
    /// Build a dbt project written for this engine: its models, history and tests, in the order of what
    /// they read. Writes `target/manifest.json` and `target/run_results.json`. One JSON line for each
    /// that did not pass, and one for the whole. Exit 1 when something failed.
    Build {
        /// The directory of `dbt_project.yml`.
        #[arg(long, default_value = "dbt")]
        project: PathBuf,
        /// `name`, `+name` with all it reads, `name+` with all that reads it. May be given again.
        #[arg(long = "select")]
        select: Vec<String>,
        /// Make incremental tables anew.
        #[arg(long)]
        full_refresh: bool,
        /// Variables, as one JSON object.
        #[arg(long, default_value = "{}")]
        vars: String,
        /// Models built at the same time.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u16).range(1..=64))]
        threads: u16,
        /// Build without testing.
        #[arg(long)]
        no_tests: bool,
        /// A line for every model and test.
        #[arg(long)]
        verbose: bool,
        /// Where `manifest.json` and `run_results.json` go; the project's `target/` when absent.
        #[arg(long)]
        target: Option<PathBuf>,
    },
    /// The models and snapshots of a dbt project, with what they read: one JSON array. Builds nothing.
    Parse {
        #[arg(long, default_value = "dbt")]
        project: PathBuf,
    },
    /// Write a dbt project made for Trino as one for this engine. A file with something that has no rule is
    /// named and left out. Exit 1 when there is one.
    Translate {
        #[arg(long)]
        project: PathBuf,
        /// A directory that is not there yet.
        #[arg(long)]
        to: PathBuf,
    },
    /// Put small files together and apply deletes, let old snapshots go, and remove files that belong to no
    /// snapshot. One JSON line for each table where something was done or left for a reason.
    Maintain {
        /// `namespace.table`, or a namespace's beginning: `bronze_*`. May be given again. All when absent.
        #[arg(long = "table")]
        tables: Vec<String>,
        /// Snapshots older than this go: no query can go back further.
        #[arg(long, default_value_t = 7)]
        expire_days: u64,
        /// Snapshots that stay whatever their age.
        #[arg(long, default_value_t = 5)]
        retain_last: usize,
        /// Files of no snapshot go when they are older than this; a younger one may be of a running write.
        /// Less than a day only with `--dry-run`.
        #[arg(long, default_value_t = 3)]
        orphan_days: u64,
        #[arg(long, default_value_t = 128)]
        target_mb: u64,
        /// Tables at the same time.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u16).range(1..=64))]
        jobs: u16,
        /// Say what would be done, and do nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Where tables are: one JSON line for each, with its metadata file. A name that is not there has none.
    Tables {
        /// `namespace.table`, or a namespace's beginning: `silver_*`. May be given again. All when absent.
        #[arg(long = "table")]
        tables: Vec<String>,
    },
    /// Write tables into a directory, one Parquet file each: one JSON line for each. For the marts, where
    /// DuckDB does not know the storage.
    Export {
        /// `namespace.table`; may be given again.
        #[arg(long = "table", required = true)]
        tables: Vec<String>,
        #[arg(long)]
        to: PathBuf,
    },
    /// Give the tables to another catalog, by name alone: no data is rewritten. Without `--apply` it says
    /// which would go. Stop every writer first, Trino and ekos-cdc among them.
    Move {
        /// The configuration of the new catalog, with a `name` in its `[catalog]`.
        #[arg(long)]
        to: PathBuf,
        /// `namespace.table`, or a namespace's beginning: `bronze_*`. May be given again. All when absent.
        #[arg(long = "table")]
        tables: Vec<String>,
        /// Copy the files as well, to the same paths in the new configuration's storage.
        #[arg(long)]
        copy_files: bool,
        /// Take the names out of the old catalog, when every table is in the new one. The files stay.
        #[arg(long)]
        forget: bool,
        #[arg(long)]
        apply: bool,
        /// Tables at the same time.
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u16).range(1..=64))]
        jobs: u16,
    },
    /// The tables, read-only, over the PostgreSQL wire protocol, as `[endpoint]` in `lake.toml` says:
    /// its users, their roles, and the schemas a role may read. Prints one JSON line when it listens.
    Serve,
    /// Answer queries read from standard input, one JSON object a line (used by ekos-lakehouse).
    Session,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Table,
    Json,
}

async fn answer(engine: &Engine, sql: &str) -> Result<Response> {
    let df = engine.query(sql).await?;
    let columns = columns(&df)
        .await?
        .fields()
        .iter()
        .map(|f| Column {
            name: f.name().clone(),
            type_name: f.data_type().to_string(),
        })
        .collect();
    Ok(Response::Rows {
        columns,
        rows: text::rows(&df.collect().await?)?,
    })
}

fn table(columns: &[Column], rows: &[Vec<Option<String>>]) -> String {
    let mut lines: Vec<Vec<&str>> = vec![columns.iter().map(|c| c.name.as_str()).collect()];
    lines.extend(
        rows.iter()
            .map(|r| r.iter().map(|v| v.as_deref().unwrap_or("NULL")).collect()),
    );
    let width: Vec<usize> = (0..columns.len())
        .map(|i| {
            lines
                .iter()
                .map(|l| l[i].chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();
    for l in &lines {
        let cells: Vec<String> = l
            .iter()
            .zip(&width)
            .map(|(v, w)| format!("{v:<w$}"))
            .collect();
        out.push_str(cells.join("  ").trim_end());
        out.push('\n');
    }
    out
}

async fn session(engine: &Engine) -> Result<()> {
    // No lock is held across a query: this runs on a worker thread.
    let mut line = String::new();
    loop {
        line.clear();
        if std::io::stdin().lock().read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line.trim().is_empty() {
            continue;
        }
        let r = match serde_json::from_str::<Request>(&line) {
            Ok(q) => answer(engine, &q.sql)
                .await
                .unwrap_or_else(|e| Response::Error(format!("{e:#}"))),
            Err(e) => Response::Error(format!("not a request: {e}")),
        };
        let mut text = serde_json::to_string(&r)?;
        text.push('\n');
        let mut out = std::io::stdout().lock();
        out.write_all(text.as_bytes())?;
        out.flush()?;
    }
}

struct LoadArgs {
    plan: PathBuf,
    source: PathBuf,
    tables: Vec<String>,
    whole: Vec<String>,
    run: Run,
    jobs: usize,
}

/// Files of a dbt project by their path under it, without what dbt itself makes.
fn project_files(
    root: &std::path::Path,
    at: &std::path::Path,
    out: &mut std::collections::BTreeMap<String, String>,
) -> Result<()> {
    for e in std::fs::read_dir(at).with_context(|| at.display().to_string())? {
        let p = e?.path();
        let name = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if p.is_dir() {
            if !matches!(name.as_str(), "target" | "logs" | "dbt_packages" | ".git") {
                project_files(root, &p, out)?;
            }
        } else if let Ok(text) = std::fs::read_to_string(&p) {
            let rel = p.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            out.insert(rel, text);
        }
    }
    Ok(())
}

fn translate(project: &std::path::Path, to: &std::path::Path) -> Result<()> {
    if to.exists() {
        bail!("{} is there already", to.display());
    }
    let mut all = std::collections::BTreeMap::new();
    project_files(project, project, &mut all)?;
    if !all.contains_key("dbt_project.yml") {
        bail!("{} has no dbt_project.yml", project.display());
    }
    let (new, left) = ekos_lakehouse_lake_sql::project::files(&all);
    for (path, text) in &new {
        let p = to.join(path);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(&p, text).with_context(|| p.display().to_string())?;
    }
    for (path, why) in &left {
        println!(
            "{}",
            serde_json::json!({"left_out": path, "why": why.to_string()})
        );
    }
    println!(
        "{}",
        serde_json::json!({"written": new.len(), "left_out": left.len()})
    );
    if !left.is_empty() {
        bail!("{} file(s) have no native form", left.len());
    }
    Ok(())
}

async fn build_project(
    engine: Engine,
    project: &std::path::Path,
    vars: &str,
    o: ekos_lakehouse_lake_run::Options,
    verbose: bool,
    target: Option<PathBuf>,
) -> Result<()> {
    use ekos_lakehouse_lake_run::{Project, Status, build, write};
    let vars = serde_json::from_str(vars).context("--vars is one JSON object")?;
    let p = Arc::new(Project::read(project, vars)?);
    let r = build(Arc::new(engine), p.clone(), &o, |o| {
        if verbose || !matches!(o.status, Status::Success | Status::Pass) {
            let b = o.built.as_ref();
            println!(
                "{}",
                serde_json::json!({
                    "id": o.id, "status": o.status.name(), "seconds": o.seconds, "message": o.message,
                    "failures": o.failures, "rows": b.map(|b| b.rows), "how": b.map(|b| &b.how),
                    "reason": b.map(|b| &b.reason).filter(|r| !r.is_empty()),
                })
            );
        }
    })
    .await?;
    let dir = target.unwrap_or_else(|| p.root.join("target"));
    write(&p, &r, &dir)?;
    let n = |s| r.count(s);
    println!(
        "{}",
        serde_json::json!({
            "seconds": r.seconds, "success": n(Status::Success), "error": n(Status::Error),
            "skipped": n(Status::Skipped), "pass": n(Status::Pass), "fail": n(Status::Fail),
            "warn": n(Status::Warn), "results": dir.join("run_results.json"),
        })
    );
    if r.failed() {
        bail!("the build failed");
    }
    Ok(())
}

/// Whether `name` is asked for: by itself, or by a beginning.
fn wanted(tables: &[String], name: &str) -> bool {
    let of = |t: &String| match t.strip_suffix('*') {
        Some(stem) => name.starts_with(stem),
        None => name == t,
    };
    tables.is_empty() || tables.iter().any(of)
}

async fn list_tables(engine: &Engine, asked: &[String]) -> Result<()> {
    let say = |name: &str, t: Option<iceberg::table::Table>| {
        let at = t.as_ref().and_then(|t| t.metadata_location());
        // How far ekos-cdc has come in the table, when it writes it.
        let cdc = t
            .as_ref()
            .and_then(|t| t.metadata().properties().get("ekos-cdc.progress"));
        println!(
            "{}",
            serde_json::json!({"table": name, "metadata": at, "cdc": cdc})
        );
    };
    let plain = !asked.is_empty() && asked.iter().all(|t| !t.ends_with('*'));
    if plain {
        for name in asked {
            let (ns, t) = name
                .rsplit_once('.')
                .context("a table is namespace.table")?;
            let ns = iceberg::NamespaceIdent::from_strs(ns.split('.'))?;
            let id = iceberg::TableIdent::new(ns, t.into());
            say(name, engine.catalog.find(&id).await?);
        }
        return Ok(());
    }
    for ns in engine.catalog.namespaces().await? {
        for t in engine.catalog.tables(&ns).await? {
            let name = format!("{ns}.{t}");
            if wanted(asked, &name) {
                let ns = iceberg::NamespaceIdent::from_strs(ns.split('.'))?;
                let id = iceberg::TableIdent::new(ns, t);
                say(&name, engine.catalog.find(&id).await?);
            }
        }
    }
    Ok(())
}

struct MoveArgs {
    tables: Vec<String>,
    forget: bool,
    apply: bool,
    jobs: usize,
}

async fn move_all(m: ekos_lakehouse_engine::moves::Mover, a: MoveArgs) -> Result<()> {
    use futures::StreamExt;
    let plain = !a.tables.is_empty() && a.tables.iter().all(|t| !t.ends_with('*'));
    let mut names = if plain {
        a.tables.clone()
    } else {
        m.all().await?
    };
    names.retain(|n| wanted(&a.tables, n));
    let (mut done, mut failed) = (vec![], 0);
    let mut all = futures::stream::iter(names)
        .map(|n| {
            let m = &m;
            async move {
                let r = m.table(&n, a.apply).await;
                (n, r)
            }
        })
        .buffer_unordered(a.jobs);
    while let Some((name, r)) = all.next().await {
        let line = match r {
            Ok(Some(x)) => {
                let mut v = serde_json::to_value(&x)?;
                v["table"] = name.as_str().into();
                done.push(name);
                v
            }
            Ok(None) => serde_json::json!({"table": name, "state": "absent"}),
            Err(e) => {
                failed += 1;
                serde_json::json!({"table": name, "error": format!("{e:#}")})
            }
        };
        println!("{line}");
    }
    drop(all);
    if failed > 0 {
        bail!("{failed} table(s) were not moved, and belong to the old catalog");
    }
    if a.apply && a.forget {
        for name in &done {
            m.forget(name).await?;
        }
    }
    Ok(())
}

async fn maintain_all(
    engine: Arc<Engine>,
    config: &LakeConfig,
    tables: &[String],
    p: ekos_lakehouse_engine::maintain::Policy,
    jobs: usize,
) -> Result<()> {
    use ekos_lakehouse_engine::maintain::{Maintained, Storage, maintain};
    let storage = Storage::new(config)?;
    let (free, mut runs) = (Arc::new(Semaphore::new(jobs)), JoinSet::new());
    for ns in engine.catalog.namespaces().await? {
        for t in engine.catalog.tables(&ns).await? {
            let name = format!("{ns}.{t}");
            if !wanted(tables, &name) {
                continue;
            }
            let (engine, storage) = (engine.clone(), storage.clone());
            let (free, p, ns) = (free.clone(), p.clone(), ns.clone());
            runs.spawn(async move {
                let _turn = free.acquire_owned().await;
                let id = iceberg::NamespaceIdent::from_strs(ns.split('.'));
                let r = match id {
                    Ok(ns) => {
                        let id = iceberg::TableIdent::new(ns, t);
                        maintain(engine.catalog.as_ref(), &storage, &id, &p).await
                    }
                    Err(e) => Err(e.into()),
                };
                (name, r)
            });
        }
    }
    if runs.is_empty() {
        bail!("no table has such a name");
    }
    let (mut all, mut failed) = (runs.len(), 0);
    let mut sum = Maintained::default();
    while let Some(r) = runs.join_next().await {
        let (name, r) = r?;
        match r {
            Ok(m) => {
                if m != Maintained::default() {
                    println!("{}", told(&name, &m));
                }
                sum.compacted += m.compacted;
                sum.into += m.into;
                sum.deletes_applied += m.deletes_applied;
                sum.snapshots_expired += m.snapshots_expired;
                sum.files_expired += m.files_expired;
                sum.orphans += m.orphans;
                sum.orphan_bytes += m.orphan_bytes;
            }
            Err(e) => {
                failed += 1;
                println!(
                    "{}",
                    serde_json::json!({"table": name, "error": format!("{e:#}")})
                );
            }
        }
    }
    all -= failed;
    println!("{}", told(&format!("{all} tables"), &sum));
    if failed > 0 {
        bail!("{failed} table(s) were not maintained");
    }
    Ok(())
}

fn told(name: &str, m: &ekos_lakehouse_engine::maintain::Maintained) -> serde_json::Value {
    serde_json::json!({
        "table": name, "compacted": m.compacted, "into": m.into, "deletes_applied": m.deletes_applied,
        "snapshots_expired": m.snapshots_expired, "files_expired": m.files_expired, "orphans": m.orphans,
        "orphan_bytes": m.orphan_bytes, "notes": m.notes,
    })
}

fn read_plan(p: &std::path::Path) -> Result<Plan> {
    let text = std::fs::read_to_string(p).with_context(|| p.display().to_string())?;
    serde_json::from_str(&text).with_context(|| p.display().to_string())
}

async fn mark(engine: &Engine, plan: Plan, table: &str, op: &str, run_id: String) -> Result<()> {
    let t = plan
        .tables
        .iter()
        .find(|t| format!("{}.{}", t.schema, t.table) == table)
        .with_context(|| format!("the plan has no table {table}"))?;
    let mut keys = vec![];
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if !line.is_empty() {
            // Not the key itself: it may be a person's.
            let k: String = serde_json::from_str(&line).map_err(|_| {
                anyhow::anyhow!("line {} of the keys is not a JSON string", keys.len() + 1)
            })?;
            keys.push(k);
        }
    }
    let run = Run {
        id: run_id,
        lsn: String::new(),
    };
    let w = tombstone(engine, t, &plan.settings, op, &keys, &run).await?;
    let out = Tombstoned {
        table: table.into(),
        op: op.into(),
        rows: w.rows as usize,
        snapshot_id: w.snapshot_id,
    };
    println!("{}", serde_json::to_string(&out)?);
    Ok(())
}

async fn load_all(engine: Arc<Engine>, a: LoadArgs) -> Result<()> {
    let plan = read_plan(&a.plan)?;
    let name = |t: &TablePlan| format!("{}.{}", t.schema, t.table);
    let asked = a.tables.iter().chain(&a.whole);
    if let Some(t) = asked
        .into_iter()
        .find(|w| !plan.tables.iter().any(|t| name(t) == **w))
    {
        bail!("the plan has no table {t}");
    }
    let source: Arc<dyn TableSource> = Arc::new(Cdc(Config::load(&a.source)?));
    let free = Arc::new(Semaphore::new(a.jobs));
    let mut runs = JoinSet::new();
    for t in plan.tables {
        if !a.tables.is_empty() && !a.tables.contains(&name(&t)) {
            continue;
        }
        let (engine, source) = (engine.clone(), source.clone());
        let (run, free) = (a.run.clone(), free.clone());
        let whole = a.whole.contains(&name(&t));
        runs.spawn(async move {
            let _turn = free.acquire_owned().await;
            let r = load(&engine, source, &t, &run, whole).await;
            (t, r)
        });
    }
    let mut failed = 0;
    while let Some(done) = runs.join_next().await {
        let (t, r) = done?;
        match r {
            Ok(l) => println!("{}", serde_json::to_string(&l)?),
            Err(e) => {
                failed += 1;
                let e = format!("{e:#}");
                println!(
                    "{}",
                    serde_json::json!({"schema": t.schema, "table": t.table, "run_id": a.run.id, "error": e})
                );
            }
        }
    }
    if failed > 0 {
        bail!("{failed} table(s) were not loaded");
    }
    Ok(())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("EKOS_LAKE_LOG")
                .unwrap_or_else(|_| "warn".into()),
        )
        .init();
    // Planning recurses with a statement's depth.
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(16 << 20)
        .build()?
        .block_on(async { tokio::spawn(run()).await? })
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    if let Command::Translate { project, to } = &cli.command {
        return translate(project, to);
    }
    if let Command::Parse { project } = &cli.command {
        let p = ekos_lakehouse_lake_run::Project::read(project, Default::default())?;
        let nodes = ekos_lakehouse_lake_run::nodes(&p);
        println!("{}", serde_json::to_string(&nodes)?);
        return Ok(());
    }
    let config = LakeConfig::read(&cli.config)?;
    if matches!(cli.command, Command::Serve) {
        return ekos_lakehouse_lake_endpoint::serve(&config, |address, flight, tables| {
            println!(
                "{}",
                serde_json::json!({"listening": address.to_string(), "flight": flight.map(|f| f.to_string()), "tables": tables})
            );
        })
        .await;
    }
    if let Command::Move {
        to,
        tables,
        copy_files,
        forget,
        apply,
        jobs,
    } = cli.command
    {
        let to = LakeConfig::read(&to)?;
        let m = ekos_lakehouse_engine::moves::Mover::open(&config, &to, copy_files).await?;
        let a = MoveArgs {
            tables,
            forget,
            apply,
            jobs: jobs.into(),
        };
        return move_all(m, a).await;
    }
    let engine = Engine::open(&config).await.context("open the lake")?;
    match cli.command {
        Command::Export { tables, to } => {
            for (i, t) in tables.iter().enumerate() {
                let file = to.join(format!("{i}.parquet"));
                let (rows, uuids) = ekos_lakehouse_engine::export::export(&engine, t, &file)
                    .await
                    .with_context(|| t.clone())?;
                println!(
                    "{}",
                    serde_json::json!({"table": t, "file": file, "rows": rows, "uuids": uuids})
                );
            }
            Ok(())
        }
        Command::Tables { tables } => list_tables(&engine, &tables).await,
        Command::Serve
        | Command::Translate { .. }
        | Command::Parse { .. }
        | Command::Move { .. } => Ok(()),
        Command::Maintain {
            tables,
            expire_days,
            retain_last,
            orphan_days,
            target_mb,
            jobs,
            dry_run,
        } => {
            let days = |n: u64| std::time::Duration::from_secs(n * 86_400);
            let p = ekos_lakehouse_engine::maintain::Policy {
                expire_older_than: days(expire_days),
                retain_last,
                target_bytes: target_mb << 20,
                orphans_older_than: days(orphan_days),
                dry_run,
            };
            maintain_all(Arc::new(engine), &config, &tables, p, jobs.into()).await
        }
        Command::Build {
            project,
            select,
            full_refresh,
            vars,
            threads,
            no_tests,
            verbose,
            target,
        } => {
            let o = ekos_lakehouse_lake_run::Options {
                select,
                full_refresh,
                threads: threads.into(),
                tests: !no_tests,
            };
            build_project(engine, &project, &vars, o, verbose, target).await
        }
        Command::Session => session(&engine).await,
        Command::Tombstone {
            plan,
            table,
            op,
            run_id,
        } => mark(&engine, read_plan(&plan)?, &table, &op, run_id).await,
        Command::Load {
            plan,
            source,
            tables,
            whole,
            run_id,
            lsn,
            jobs,
        } => {
            let a = LoadArgs {
                plan,
                source,
                tables,
                whole,
                run: Run { id: run_id, lsn },
                jobs: jobs.into(),
            };
            load_all(Arc::new(engine), a).await
        }
        Command::Query { sql, format } => {
            let r = answer(&engine, &sql).await?;
            match (&r, format) {
                (Response::Rows { columns, rows }, Format::Table) => {
                    print!("{}", table(columns, rows));
                }
                _ => println!("{}", serde_json::to_string(&r)?),
            }
            Ok(())
        }
    }
}
