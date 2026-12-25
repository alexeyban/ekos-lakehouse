//! The client of the spike's cluster.
//!
//! `serve <scheduler>`: one JSON object a line on standard input, one answer a line:
//!   {"register": "name", "files": ["s3://…"]}      a table over Parquet files
//!   {"sql": "SELECT …", "out": "/path/file.parquet"}  a query, its rows written there
//!   {"sql": "SELECT …", "table": "ns.name", "mode": "replace" | "append"}
//!       P8.3, design 2: the cluster computes, this one process writes the rows as data files and commits
//!       them to the Iceberg table (`lakehouse-engine`'s own write), which it creates when it is missing
//!   {"iceberg": "ns.name", "as": "name"}
//!       an Iceberg table as a table of the session: the data files of its current snapshot, found here,
//!       read by the executors. Refused when the snapshot has delete files
//! The last two need `LAKE_CONFIG`, a `lake.toml`.
//!
//! `tiers <scheduler> <results.json> <s3 prefix> <ekos-lake> <lake.toml>`: V1–V3 of EKOS RFC 0156 for every
//! model of a run, the cluster reading what it built and `ekos-lake` what it built, then a planted change in
//! one row on the cluster's side, which V3 has to find.

use anyhow::{Context, Result, anyhow, bail, ensure};
use ballista::prelude::SessionContextExt;
use datafusion::arrow::datatypes::{DataType, SchemaRef};
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::prelude::{ParquetReadOptions, SessionContext};
use ekos_lakehouse_engine::catalog::LakeCatalog;
use ekos_lakehouse_engine::{session, write};
use ekos_lakehouse_lake_client::config::LakeConfig;
use ekos_lakehouse_lake_client::{NativeReader, canon};
use ekos_migrate_validate::EngineReader;
use ekos_migrate_validate::dialect::{ColumnRule, Dialect, canon_expr};
use ekos_migrate_validate::reader::ReadError;
use ekos_migrate_validate::tiers::{TierOutcome, UnitPlan, run_v1, run_v2, run_v3};
use iceberg::TableIdent;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::Arc;
use tokio::runtime::Runtime;

fn connect(rt: &Runtime, url: &str) -> Result<SessionContext> {
    let mut config = distributed_spike::config();
    let endpoint = std::env::var("S3_ENDPOINT").unwrap_or_else(|_| "http://ln-rustfs:9000".into());
    for (k, v) in [
        ("s3.endpoint", endpoint.as_str()),
        ("s3.allow_http", "true"),
        ("s3.region", "us-east-1"),
    ] {
        config.options_mut().set(k, v)?;
    }
    // Ballista 54.1 replaces a state's scalar and aggregate functions with its own list when it makes the
    // state a remote one (`upgrade_for_ballista`), so the engine's are added to the session after it.
    let state = ballista_core::object_store::session_state_with_s3_support(config)?;
    let ctx = rt.block_on(SessionContext::remote_with_state(url, state))?;
    distributed_spike::add(&ctx);
    Ok(ctx)
}

async fn register(ctx: &SessionContext, name: &str, files: &[String]) -> Result<SchemaRef> {
    if let [one] = files {
        ctx.register_parquet(name, one, ParquetReadOptions::default())
            .await?;
    } else {
        let all = ctx
            .read_parquet(files.to_vec(), ParquetReadOptions::default())
            .await?;
        ctx.register_table(name, all.into_view())?;
    }
    Ok(Arc::new(ctx.table(name).await?.schema().as_arrow().clone()))
}

async fn run(ctx: &SessionContext, sql: &str, out: &str) -> Result<usize> {
    let rows = ctx.sql(sql).await?;
    let schema = Arc::new(rows.schema().as_arrow().clone());
    let batches = rows.collect().await?;
    let mut w = ArrowWriter::try_new(std::fs::File::create(out)?, schema, None)?;
    for b in &batches {
        w.write(b)?;
    }
    w.close()?;
    Ok(batches.iter().map(|b| b.num_rows()).sum())
}

async fn lake() -> Result<Arc<dyn LakeCatalog>> {
    let path = std::env::var("LAKE_CONFIG").context("LAKE_CONFIG")?;
    ekos_lakehouse_engine::catalog::open(&LakeConfig::read(Path::new(&path))?).await
}

fn ident(name: &str) -> Result<TableIdent> {
    let (ns, t) = name.split_once('.').context("namespace.table")?;
    Ok(TableIdent::from_strs([ns, t])?)
}

async fn write(ctx: &SessionContext, sql: &str, table: &str, mode: &str) -> Result<Value> {
    let (catalog, id) = (lake().await?, ident(table)?);
    let rows = ctx.sql(sql).await?;
    let columns = write::schema_of(&session::columns(&rows).await?)?;
    let t = match catalog.find(&id).await? {
        Some(t) => t,
        None => catalog.create(&id, columns.clone(), None).await?,
    };
    let stream = rows.execute_stream().await?;
    let w = match mode {
        "append" => write::append(catalog.as_ref(), &t, stream).await?,
        "replace" => write::replace_as(catalog.as_ref(), &t, Some(&columns), stream).await?,
        other => bail!("{other}: replace or append"),
    };
    Ok(json!({"rows": w.rows, "files": w.files, "snapshot": w.snapshot_id}))
}

async fn read_iceberg(ctx: &SessionContext, table: &str, name: &str) -> Result<Value> {
    let t = lake().await?.load(&ident(table)?).await?;
    let (data, deletes) = write::live_files(&t).await?;
    ensure!(
        deletes.is_empty(),
        "{table}: {} delete file(s); its data files alone are not its rows",
        deletes.len()
    );
    ensure!(!data.is_empty(), "{table}: no data file");
    let files: Vec<String> = data.iter().map(|f| f.file_path().to_string()).collect();
    register(ctx, name, &files).await?;
    Ok(json!({"registered": name, "files": files.len()}))
}

fn serve(rt: &Runtime, ctx: &SessionContext) -> Result<()> {
    let out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let ask: Value = serde_json::from_str(&line?)?;
        let answer = rt.block_on(async {
            if let Some(name) = ask["register"].as_str() {
                let files: Vec<String> = serde_json::from_value(ask["files"].clone())?;
                register(ctx, name, &files)
                    .await
                    .map(|_| json!({"registered": name}))
            } else if let Some(table) = ask["iceberg"].as_str() {
                read_iceberg(ctx, table, ask["as"].as_str().context("as")?).await
            } else if let Some(table) = ask["table"].as_str() {
                let sql = ask["sql"].as_str().context("sql")?;
                write(ctx, sql, table, ask["mode"].as_str().unwrap_or("replace")).await
            } else {
                let (sql, to) = (
                    ask["sql"].as_str().context("sql")?,
                    ask["out"].as_str().context("out")?,
                );
                run(ctx, sql, to).await.map(|n| json!({"rows": n}))
            }
        });
        let answer = answer.unwrap_or_else(|e| json!({"error": format!("{e:#}")}));
        writeln!(out.lock(), "{answer}")?;
        out.lock().flush()?;
    }
    Ok(())
}

/// The cluster as a reader of reconciliation: the same dialect as `ekos-lake`, the same text for a value.
struct Cluster<'a> {
    rt: &'a Runtime,
    ctx: &'a SessionContext,
}

impl EngineReader for Cluster<'_> {
    fn dialect(&self) -> Dialect {
        canon::dialect()
    }
    fn label(&self) -> &str {
        "ballista"
    }
    fn query(&self, sql: &str) -> std::result::Result<Vec<Vec<String>>, ReadError> {
        let failed = |e: String| ReadError::Query {
            engine: "ballista".into(),
            message: e,
        };
        let batches = self
            .rt
            .block_on(async { self.ctx.sql(sql).await?.collect().await })
            .map_err(|e| failed(e.to_string()))?;
        let rows =
            ekos_lakehouse_engine::text::rows(&batches).map_err(|e| failed(e.to_string()))?;
        Ok(rows
            .into_iter()
            .map(|r| r.into_iter().map(Option::unwrap_or_default).collect())
            .collect())
    }
}

/// The canonical form of a column's type; none for a type that has none (a float, a list).
fn rule(t: &DataType) -> Option<ColumnRule> {
    Some(match t {
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => ColumnRule::Text,
        DataType::Boolean => ColumnRule::Bool,
        DataType::Int8 | DataType::Int16 | DataType::Int32 | DataType::Int64 => ColumnRule::Int,
        DataType::Decimal128(_, s) => ColumnRule::Decimal(u32::try_from(*s).ok()?),
        DataType::Timestamp(_, Some(_)) => ColumnRule::TimestampUtc,
        DataType::Timestamp(_, None) => ColumnRule::TimestampNaive,
        DataType::Date32 => ColumnRule::Date,
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => ColumnRule::Bytes,
        _ => return None,
    })
}

fn said(tier: &str, r: std::result::Result<TierOutcome, ReadError>) -> Vec<String> {
    match r {
        Ok(o) => o
            .divergences
            .iter()
            .take(4)
            .map(|d| format!("{tier} {}: {}", d.locus, d.detail))
            .collect(),
        Err(e) => vec![format!("{tier} could not be read: {e}")],
    }
}

fn tiers(rt: &Runtime, ctx: &SessionContext, args: &[String]) -> Result<()> {
    let [results, prefix, program, lake] = args else {
        bail!("tiers <scheduler> <results.json> <s3 prefix> <ekos-lake> <lake.toml>")
    };
    let native =
        NativeReader::start(Path::new(program), Path::new(lake)).map_err(|e| anyhow!("{e}"))?;
    let cluster = Cluster { rt, ctx };
    let d = canon::dialect();
    let Dialect::Registered(c) = d else {
        bail!("the native dialect is a registered one")
    };
    let models: Vec<Value> = serde_json::from_reader(std::fs::File::open(results)?)?;
    let (mut equal, mut caught, mut compared) = (0, 0, 0);
    for m in models.iter().filter(|m| m["rows"].is_number()) {
        let (name, table) = (
            m["model"].as_str().context("model")?,
            m["table"].as_str().context("table")?,
        );
        let ours = format!("m_{}", name.to_lowercase());
        let schema = rt.block_on(register(ctx, &ours, &[format!("{prefix}/{name}.parquet")]))?;
        let (mut columns, mut without) = (vec![], vec![]);
        for f in schema.fields() {
            match rule(f.data_type()) {
                Some(r) => columns.push((f.name().clone(), r)),
                None => without.push(format!("{} {}", f.name(), f.data_type())),
            }
        }
        let exprs: Vec<String> = columns.iter().map(|(n, r)| canon_expr(d, n, *r)).collect();
        let (schema_name, table_name) = table.split_once('.').context("schema.table")?;
        let mut u = UnitPlan {
            unit: name.into(),
            source_table: ours.clone(),
            target_table: format!("iceberg.\"{schema_name}\".\"{table_name}\""),
            source_pk: c.join_text(&exprs),
            target_pk: c.join_text(&exprs),
            source_columns: exprs.clone(),
            target_columns: exprs,
            buckets: 64,
            digest_columns: false,
        };
        let names: Vec<String> = columns.iter().map(|(n, _)| n.clone()).collect();
        let mut differences = said("V1", run_v1(&u, &cluster, &native));
        differences.extend(said("V2", run_v2(&u, &cluster, &native, &names)));
        differences.extend(said("V3", run_v3(&u, &cluster, &native)));
        // The planted change: one row's last column, on the cluster's side.
        let first = cluster.query(&format!(
            "SELECT min({}) FROM {}",
            u.source_pk, u.source_table
        ));
        let key = first
            .ok()
            .and_then(|r| r.into_iter().next())
            .and_then(|r| r.into_iter().next());
        let control = match (key, u.source_columns.last_mut()) {
            (Some(key), Some(last)) if m["rows"].as_u64() > Some(0) => {
                *last = format!(
                    "(CASE WHEN {} = '{}' THEN {last} || 'x' ELSE {last} END)",
                    u.source_pk,
                    key.replace('\'', "''")
                );
                Some(
                    run_v3(&u, &cluster, &native)
                        .map(|o| !o.divergences.is_empty())
                        .unwrap_or(false),
                )
            }
            _ => None,
        };
        compared += 1;
        equal += usize::from(differences.is_empty());
        caught += usize::from(control == Some(true));
        if !differences.is_empty() || control == Some(false) || !without.is_empty() {
            println!(
                "{}",
                json!({"model": name, "differences": differences, "control": control, "no_canonical_form": without})
            );
        }
    }
    let with_rows = models
        .iter()
        .filter(|m| m["rows"].as_u64() > Some(0))
        .count();
    println!(
        "{}",
        json!({"compared": compared, "equal": equal, "with_rows": with_rows, "control_caught": caught})
    );
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rt = Runtime::new()?;
    let (mode, url) = (
        args.first().context("serve | tiers")?,
        args.get(1).context("the scheduler's URL")?,
    );
    let ctx = connect(&rt, url)?;
    match mode.as_str() {
        "serve" => serve(&rt, &ctx),
        "tiers" => tiers(&rt, &ctx, &args[2..]),
        other => bail!("{other}: serve or tiers"),
    }
}
