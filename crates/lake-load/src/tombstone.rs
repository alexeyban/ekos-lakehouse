//! Rows gone from the source, marked in bronze (RFC 0225 §2.4): a tombstone holds the key and nothing else.
//! Which keys, and whether so many may go at once, is decided by `lakehouse deletes`.

use crate::{Marks, Run, columns, now_micros, only, target};
use anyhow::{Context, Result, bail};
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, RecordBatch, StringArray, TimestampMicrosecondArray, new_null_array,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Field, Int64Type, Schema};
use datafusion::physical_plan::stream::RecordBatchStreamAdapter;
use ekos_lakehouse_bronze::plan::{PlanSettings, TablePlan};
use ekos_lakehouse_bronze::render;
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::write::{Written, append};
use ekos_lakehouse_lake_client::canon;
use ekos_lakehouse_lake_client::key::{key_expr, key_rules};
use std::collections::BTreeSet;
use std::sync::Arc;

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.to_lowercase().replace('"', "\"\""))
}

/// Append one tombstone for each of `keys`, in one snapshot. A key that is not in bronze's current state
/// fails them all: the caller's view of bronze is not this one.
pub async fn tombstone(
    engine: &Engine,
    t: &TablePlan,
    s: &PlanSettings,
    op: &str,
    keys: &[String],
    run: &Run,
) -> Result<Written> {
    let op = match op {
        "delete" => "delete",
        "purge" => "purge",
        o => bail!("`{o}` is not a tombstone's kind (delete, purge)"),
    };
    if !t.decision.mode.versioned() {
        bail!(
            "{}.{} loads in full: a deleted row leaves with the next load",
            t.schema,
            t.table
        );
    }
    let keys: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
    if keys.is_empty() {
        return Ok(Written {
            rows: 0,
            files: 0,
            snapshot_id: None,
        });
    }
    let id = target(t)?;
    let key = key_expr(canon::dialect(), &key_rules(t)?);
    let current = ekos_lakehouse_lake_sql::query(&render::current_sql(t, s))?;
    let pk: Vec<String> = t.primary_key.iter().map(|k| quoted(k)).collect();
    let asked = StringArray::from_iter_values(&keys);
    let asked = RecordBatch::try_new(
        Arc::new(Schema::new(vec![Field::new("k", DataType::Utf8, false)])),
        vec![Arc::new(asked)],
    )?;
    let sql = format!(
        "SELECT {} FROM ({current}) AS t WHERE {key} IN (SELECT k FROM ekos_given.ekos.given)",
        pk.join(", ")
    );
    let found = engine.query_with(&sql, asked).await?.collect().await?;
    let n: usize = found.iter().map(RecordBatch::num_rows).sum();
    if n != keys.len() {
        bail!(
            "{id}: {n} of the {} keys are in bronze's current state: nothing was marked; look for the \
             deletes again",
            keys.len()
        );
    }

    // Later than every row bronze holds, or the row would stay current.
    let latest = format!(
        "SELECT arrow_cast(arrow_cast(max(_ekos_loaded_at), 'Timestamp(Microsecond, Some(\"+00:00\"))'), \
         'Int64') FROM iceberg.{}.{}",
        quoted(&id.namespace().join(".")),
        quoted(id.name())
    );
    let latest = engine.query(&latest).await?.collect().await?;
    let latest = latest
        .first()
        .filter(|b| b.num_rows() > 0 && !b.column(0).is_null(0))
        .map_or(0, |b| b.column(0).as_primitive::<Int64Type>().value(0));
    let marks = Marks::new(op, now_micros().max(latest + 1), run);

    let table = engine.catalog.load(&id).await?;
    let have = table.metadata().current_schema().as_ref().clone();
    // The plan's columns must be bronze's: its schema is brought up to date by each load, before this.
    only(&have, &columns(t)?).context("load the table first")?;
    let all = Arc::new(iceberg::arrow::schema_to_arrow_schema(&have)?);
    let mut out = vec![];
    for b in &found {
        let rows = b.num_rows();
        let text = |v: &str| -> ArrayRef { Arc::new(StringArray::from(vec![v; rows])) };
        let cols = all.fields().iter().map(|f| {
            let c: ArrayRef = match f.name().as_str() {
                "_ekos_op" => text(marks.op),
                "_ekos_run_id" => text(&marks.run.id),
                "_ekos_source_lsn" => text(&marks.run.lsn),
                "_ekos_loaded_at" => Arc::new(
                    TimestampMicrosecondArray::from(vec![marks.loaded_at; rows])
                        .with_timezone("+00:00"),
                ),
                name => match b.column_by_name(name) {
                    Some(c) => c.clone(),
                    None => new_null_array(f.data_type(), rows),
                },
            };
            Ok(cast(&c, f.data_type())?)
        });
        out.push(Ok(RecordBatch::try_new(
            all.clone(),
            cols.collect::<Result<Vec<_>>>()?,
        )?));
    }
    let rows = Box::pin(RecordBatchStreamAdapter::new(
        all,
        futures::stream::iter(out),
    ));
    append(engine.catalog.as_ref(), &table, rows).await
}
