//! A table's rows in one local Parquet file, for a reader that does not know the table's storage.

use crate::session::Engine;
use anyhow::{Context, Result};
use datafusion::arrow::datatypes::DataType;
use datafusion::parquet::arrow::ArrowWriter;
use futures::StreamExt;
use std::path::Path;

/// Writes the table as it is now. Returns its rows, and its `uuid` columns: Parquet written from Arrow has
/// those as 16 bytes.
pub async fn export(engine: &Engine, table: &str, to: &Path) -> Result<(u64, Vec<String>)> {
    let (ns, name) = table
        .rsplit_once('.')
        .context("a table is namespace.table")?;
    let q = |n: &str| n.replace('"', "\"\"");
    let sql = format!("SELECT * FROM iceberg.\"{}\".\"{}\"", q(ns), q(name));
    let mut rows = engine.query(&sql).await?.execute_stream().await?;
    let schema = rows.schema();
    let uuids = schema.fields().iter();
    let uuids = uuids.filter(|f| *f.data_type() == DataType::FixedSizeBinary(16));
    let uuids = uuids.map(|f| f.name().clone()).collect();
    let file = std::fs::File::create(to).with_context(|| to.display().to_string())?;
    let mut w = ArrowWriter::try_new(file, schema, Some(crate::write::compressed()))?;
    let mut n = 0;
    while let Some(b) = rows.next().await {
        let b = b?;
        n += b.num_rows() as u64;
        w.write(&b)?;
    }
    w.close()?;
    Ok((n, uuids))
}
