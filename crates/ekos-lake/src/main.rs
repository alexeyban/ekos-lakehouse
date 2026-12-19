//! `ekos-lake`: the native lakehouse data plane (EKOS RFC 0308). The control plane (`ekos-lakehouse`)
//! plans and reconciles; this binary reads and writes the tables.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::text;
use ekos_lakehouse_lake_client::{Column, Request, Response};
use std::io::{BufRead, Write};
use std::path::PathBuf;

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
    let columns = df
        .schema()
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
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let r = match serde_json::from_str::<Request>(&line) {
            Ok(q) => answer(engine, &q.sql)
                .await
                .unwrap_or_else(|e| Response::Error(format!("{e:#}"))),
            Err(e) => Response::Error(format!("not a request: {e}")),
        };
        serde_json::to_writer(&mut out, &r)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = LakeConfig::read(&cli.config)?;
    let engine = Engine::open(&config).await.context("open the lake")?;
    match cli.command {
        Command::Session => session(&engine).await,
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
