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
    run: Run,
    jobs: usize,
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
    if let Some(t) = a
        .tables
        .iter()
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
        runs.spawn(async move {
            let _turn = free.acquire_owned().await;
            let r = load(&engine, source, &t, &run).await;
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
    let config = LakeConfig::read(&cli.config)?;
    if matches!(cli.command, Command::Serve) {
        return ekos_lakehouse_lake_endpoint::serve(&config, |address, tables| {
            println!(
                "{}",
                serde_json::json!({"listening": address.to_string(), "tables": tables})
            );
        })
        .await;
    }
    let engine = Engine::open(&config).await.context("open the lake")?;
    match cli.command {
        Command::Serve => Ok(()),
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
            run_id,
            lsn,
            jobs,
        } => {
            let a = LoadArgs {
                plan,
                source,
                tables,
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
