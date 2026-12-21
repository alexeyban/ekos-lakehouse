//! Source tables loaded into bronze by the native engine (EKOS RFC 0308 §6). The approved plan
//! (`lakehouse.lock.json`) says what each table's columns and load mode are; ekos-cdc's readers read the
//! source; the rows become Arrow batches and one Iceberg commit a table.
//!
//! - `full`: the table's rows replace bronze's, and its columns follow the plan, in one snapshot.
//! - `incremental`: rows at or after the highest watermark already loaded are appended; with `whole`, every
//!   row of the source replaces the table's in one snapshot.
//! - `cdc`: nothing, ekos-cdc appends to the table itself (RFC 0303).
//!
//! A read that fails commits nothing.

mod source;
pub mod tombstone;
pub mod watermark;

pub use source::{Cdc, TableSource};

use anyhow::{Context, Result, bail};
use cdc_core::read::ReadRequest;
use datafusion::arrow::array::RecordBatch;
use ekos_lakehouse_bronze::mode::LoadMode;
use ekos_lakehouse_bronze::plan::{TablePlan, iceberg_name};
use ekos_lakehouse_bronze::render::META_COLUMNS;
use ekos_lakehouse_engine::schema::{self, Evolution, evolve, type_named};
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::write::{append, replace, replace_as};
use iceberg::TableIdent;
use iceberg::spec::{Schema, Type};
use serde::Serialize;
use std::sync::Arc;
use std::time::Instant;

/// One run: what every row it writes is marked with.
#[derive(Debug, Clone)]
pub struct Run {
    pub id: String,
    /// The source's position, when the caller knows it.
    pub lsn: String,
}

/// What one table's load did: counts and positions, never a row value but the watermark.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Loaded {
    pub schema: String,
    pub table: String,
    pub target: String,
    pub mode: &'static str,
    pub run_id: String,
    pub rows: u64,
    pub files: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot_id: Option<i64>,
    /// The condition an incremental load read with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub seconds: f64,
}

/// Where the table lands. Names are in lower case, as Trino writes them.
pub fn target(t: &TablePlan) -> Result<TableIdent> {
    Ok(TableIdent::from_strs([
        t.namespace.to_lowercase(),
        iceberg_name(&t.table).to_lowercase(),
    ])?)
}

/// PostgreSQL's `character(n)` columns. Their trailing spaces mean nothing there, and every cast to text drops
/// them, Trino's too: the trino profile lands them so, and reconciliation compares so. The other engines keep
/// the padding, and their readers return it.
fn unpadded(t: &TablePlan) -> Vec<String> {
    t.columns
        .iter()
        .filter(|m| m.pg_type.starts_with("character(") || m.pg_type == "bpchar")
        .map(|m| m.column.clone())
        .collect()
}

/// Bronze's columns: the plan's, then EKOS's own.
fn columns(t: &TablePlan) -> Result<Vec<(String, Type)>> {
    let mut out = vec![];
    for m in &t.columns {
        let ty = type_named(&m.iceberg_type)
            .with_context(|| format!("{}.{}.{}", t.schema, t.table, m.column))?;
        out.push((m.column.clone(), ty));
    }
    for (name, ty) in META_COLUMNS {
        out.push((name.to_string(), type_named(ty)?));
    }
    Ok(out)
}

pub(crate) fn now_micros() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as i64)
}

/// Load one table of the plan. `whole` reloads an incremental one; a full one always is, and a `cdc` one is
/// ekos-cdc's to snapshot again.
pub async fn load(
    engine: &Engine,
    source: Arc<dyn TableSource>,
    t: &TablePlan,
    run: &Run,
    whole: bool,
) -> Result<Loaded> {
    let started = Instant::now();
    let id = target(t)?;
    let cols = columns(t)?;
    let catalog = engine.catalog.as_ref();
    let mut out = Loaded {
        schema: t.schema.clone(),
        table: t.table.clone(),
        target: id.to_string(),
        mode: "full",
        run_id: run.id.clone(),
        rows: 0,
        files: 0,
        snapshot_id: None,
        from: None,
        seconds: 0.0,
    };
    let versioned = t.decision.mode.versioned();
    let table = match catalog.find(&id).await? {
        None => catalog.create(&id, schema::of(&cols)?, None).await?,
        Some(table) if versioned => {
            let want = Evolution {
                renames: t
                    .renames
                    .iter()
                    .map(|r| (r.from.clone(), r.to.clone()))
                    .collect(),
                columns: cols.clone(),
            };
            evolve(catalog, &table, &want).await?
        }
        Some(table) => table,
    };
    let mut req = ReadRequest::whole(&t.schema, &t.table);
    req.columns = t.columns.iter().map(|m| m.column.clone()).collect();
    let written = match &t.decision.mode {
        LoadMode::Cdc => {
            out.mode = "cdc";
            out.seconds = started.elapsed().as_secs_f64();
            return Ok(out);
        }
        LoadMode::Full => {
            let want = schema::of(&cols)?;
            let marks = Marks::new("load", now_micros(), run);
            let rows = source::stream(source, req, &want, marks, unpadded(t))?;
            replace_as(catalog, &table, Some(&want), rows).await?
        }
        LoadMode::Incremental { watermark, .. } => {
            out.mode = "incremental";
            let m = t
                .columns
                .iter()
                .find(|m| &m.column == watermark)
                .with_context(|| format!("the plan has no column {watermark}, its watermark"))?;
            let held = watermark::held(engine, &id, watermark, &m.iceberg_type).await?;
            req.predicate = match held.from {
                Some(v) if !whole => Some(source.at_or_after(watermark, &m.pg_type, v)?),
                _ => None,
            };
            out.from = req.predicate.clone();
            // Silver takes the latest version of a key by this time: it must move forward even when the
            // machine's clock went back.
            let at = now_micros().max(held.loaded_at.map_or(0, |l| l + 1));
            let have = table.metadata().current_schema().as_ref().clone();
            let want = only(&have, &cols)?;
            let marks = Marks::new("upsert", at, run);
            let rows = source::stream(source, req, &want, marks, unpadded(t))?;
            let rows = padded(&have, rows)?;
            if whole {
                out.mode = "whole";
                replace(catalog, &table, rows).await?
            } else {
                append(catalog, &table, rows).await?
            }
        }
    };
    out.rows = written.rows;
    out.files = written.files;
    out.snapshot_id = written.snapshot_id;
    out.seconds = started.elapsed().as_secs_f64();
    Ok(out)
}

/// The table's own fields for the plan's columns, so batches carry the table's types.
fn only(have: &Schema, cols: &[(String, Type)]) -> Result<Schema> {
    let mut fields = vec![];
    for (name, _) in cols {
        match have.field_by_name_case_insensitive(name) {
            Some(f) => fields.push(f.clone()),
            None => bail!("bronze has no column {name}"),
        }
    }
    Ok(Schema::builder().with_fields(fields).build()?)
}

/// Rows that may lack columns the table still has (the source dropped one): those are NULL.
fn padded(
    have: &Schema,
    rows: datafusion::physical_plan::SendableRecordBatchStream,
) -> Result<datafusion::physical_plan::SendableRecordBatchStream> {
    use datafusion::arrow::array::new_null_array;
    use futures::StreamExt;
    let all = Arc::new(iceberg::arrow::schema_to_arrow_schema(have)?);
    let full = all.clone();
    let rows = rows.map(move |b| {
        let b = b?;
        let cols = full
            .fields()
            .iter()
            .map(|f| match b.column_by_name(f.name()) {
                Some(c) => c.clone(),
                None => new_null_array(f.data_type(), b.num_rows()),
            });
        Ok(RecordBatch::try_new(full.clone(), cols.collect())?)
    });
    Ok(Box::pin(
        datafusion::physical_plan::stream::RecordBatchStreamAdapter::new(all, rows),
    ))
}

/// The values of EKOS's own columns for one load.
#[derive(Debug, Clone)]
pub(crate) struct Marks {
    op: &'static str,
    loaded_at: i64,
    run: Run,
}

impl Marks {
    fn new(op: &'static str, loaded_at: i64, run: &Run) -> Marks {
        Marks {
            op,
            loaded_at,
            run: run.clone(),
        }
    }
}
