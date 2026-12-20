//! Writing a query's rows: appended, or as the table's whole content (EKOS RFC 0308 §4.1).

use crate::catalog::LakeCatalog;
use crate::commit::{Change, commit};
use anyhow::{Context, Result, bail};
use datafusion::arrow::array::RecordBatch;
use datafusion::arrow::compute::{CastOptions, cast_with_options};
use datafusion::arrow::datatypes::{DataType, SchemaRef};
use datafusion::parquet::basic::Compression;
use datafusion::parquet::file::properties::WriterProperties;
use datafusion::physical_plan::SendableRecordBatchStream;
use futures::StreamExt;
use iceberg::arrow::{RecordBatchPartitionSplitter, schema_to_arrow_schema};
use iceberg::spec::{
    DataContentType, DataFile, DataFileFormat, ListType, NestedField, Operation, PartitionKey,
    PrimitiveType, Schema, Type,
};
use iceberg::table::Table;
use iceberg::writer::base_writer::data_file_writer::DataFileWriterBuilder;
use iceberg::writer::file_writer::ParquetWriterBuilder;
use iceberg::writer::file_writer::location_generator::{
    DefaultFileNameGenerator, DefaultLocationGenerator,
};
use iceberg::writer::file_writer::rolling_writer::RollingFileWriterBuilder;
use iceberg::writer::{IcebergWriter, IcebergWriterBuilder};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// What a write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub rows: u64,
    pub files: usize,
    /// `None`: nothing to commit (an append of no rows).
    pub snapshot_id: Option<i64>,
}

fn iceberg_type(t: &DataType) -> Result<Type> {
    Ok(Type::Primitive(match t {
        DataType::Boolean => PrimitiveType::Boolean,
        DataType::Int8 | DataType::Int16 | DataType::Int32 => PrimitiveType::Int,
        DataType::Int64 => PrimitiveType::Long,
        DataType::Float32 => PrimitiveType::Float,
        DataType::Float64 => PrimitiveType::Double,
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => PrimitiveType::String,
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => PrimitiveType::Binary,
        // Bytes of a fixed length come from nowhere else: no source type is landed as them.
        DataType::FixedSizeBinary(16) => PrimitiveType::Uuid,
        DataType::Date32 => PrimitiveType::Date,
        DataType::Time64(_) => PrimitiveType::Time,
        DataType::Timestamp(_, None) => PrimitiveType::Timestamp,
        DataType::Timestamp(_, Some(_)) => PrimitiveType::Timestamptz,
        DataType::Decimal128(p, s) if *s >= 0 => PrimitiveType::Decimal {
            precision: u32::from(*p),
            scale: s.unsigned_abs().into(),
        },
        DataType::List(e) | DataType::LargeList(e) => {
            let e = NestedField::list_element(0, iceberg_type(e.data_type())?, false);
            return Ok(Type::List(ListType::new(e.into())));
        }
        o => bail!("no Iceberg type for {o}: cast the column"),
    }))
}

/// The Iceberg schema of a query's columns: all optional, as `CREATE TABLE AS` makes them.
pub fn schema_of(s: &SchemaRef) -> Result<Schema> {
    let mut columns = vec![];
    for f in s.fields() {
        let t = iceberg_type(f.data_type()).with_context(|| format!("column {}", f.name()))?;
        columns.push((f.name().clone(), t));
    }
    crate::schema::of(&columns)
}

pub(crate) fn compressed() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .build()
}

/// Writes the stream's rows as data files of `t`, in its columns' order and types. A value the column
/// cannot hold is an error, never a NULL.
pub(crate) async fn data_files(
    t: &Table,
    mut rows: SendableRecordBatchStream,
) -> Result<(Vec<DataFile>, u64)> {
    let schema = t.metadata().current_schema().clone();
    let spec = t.metadata().default_partition_spec().clone();
    let target: SchemaRef = Arc::new(schema_to_arrow_schema(&schema)?);
    let from: Vec<usize> = target
        .fields()
        .iter()
        .map(|f| {
            let i = rows.schema().index_of(f.name());
            i.with_context(|| format!("{}: the query has no column {}", t.identifier(), f.name()))
        })
        .collect::<Result<_>>()?;
    if rows.schema().fields().len() != from.len() {
        bail!("{}: the query has columns the table lacks", t.identifier());
    }
    let builder = DataFileWriterBuilder::new(RollingFileWriterBuilder::new_with_default_file_size(
        ParquetWriterBuilder::new(compressed(), schema.clone()),
        t.file_io().clone(),
        DefaultLocationGenerator::new(t.metadata())?,
        DefaultFileNameGenerator::new(
            "ekos".into(),
            Some(uuid::Uuid::new_v4().to_string()),
            DataFileFormat::Parquet,
        ),
    ));
    let splitter = (!spec.is_unpartitioned())
        .then(|| RecordBatchPartitionSplitter::try_new_with_computed_values(schema, spec))
        .transpose()?;
    let strict = CastOptions {
        safe: false,
        ..Default::default()
    };
    let mut writers: HashMap<String, Box<dyn IcebergWriter>> = HashMap::new();
    let mut n = 0;
    while let Some(b) = rows.next().await {
        let b = b?;
        if b.num_rows() == 0 {
            continue;
        }
        n += b.num_rows() as u64;
        let mut cols = vec![];
        for (f, i) in target.fields().iter().zip(&from) {
            let c = b.column(*i);
            cols.push(
                cast_with_options(c, f.data_type(), &strict)
                    .with_context(|| format!("column {}", f.name()))?,
            );
        }
        let b = RecordBatch::try_new(target.clone(), cols)?;
        let parts: Vec<(Option<PartitionKey>, RecordBatch)> = match &splitter {
            None => vec![(None, b)],
            Some(s) => s
                .split(&b)?
                .into_iter()
                .map(|(k, b)| (Some(k), b))
                .collect(),
        };
        for (key, b) in parts {
            let at = key.as_ref().map(PartitionKey::to_path).unwrap_or_default();
            if !writers.contains_key(&at) {
                writers.insert(at.clone(), Box::new(builder.build(key).await?));
            }
            if let Some(w) = writers.get_mut(&at) {
                w.write(b).await?;
            }
        }
    }
    let mut files = vec![];
    for mut w in writers.into_values() {
        files.extend(w.close().await?);
    }
    Ok((files, n))
}

/// Live data and delete files of the current snapshot.
pub async fn live_files(t: &Table) -> Result<(Vec<DataFile>, Vec<DataFile>)> {
    let (mut data, mut deletes) = (vec![], vec![]);
    if let Some(s) = t.metadata().current_snapshot() {
        let list = t.manifest_list_reader(s).load().await?;
        for mf in list.entries() {
            for e in t.manifest_reader().read(mf).await?.entries() {
                if !e.is_alive() {
                    continue;
                }
                if e.content_type() == DataContentType::Data {
                    data.push(e.data_file.clone());
                } else {
                    deletes.push(e.data_file.clone());
                }
            }
        }
    }
    Ok((data, deletes))
}

pub(crate) async fn finish(
    catalog: &dyn LakeCatalog,
    t: &Table,
    change: Change,
    rows: u64,
) -> Result<Written> {
    let paths: Vec<String> = change
        .add_data
        .iter()
        .map(|f| f.file_path().to_string())
        .collect();
    match commit(catalog, t, change).await {
        Ok(now) => Ok(Written {
            rows,
            files: paths.len(),
            snapshot_id: now.metadata().current_snapshot_id(),
        }),
        // The files stay when the outcome is unknown: the commit may hold them. `maintain` removes
        // what no snapshot names.
        Err(e) => Err(e.context(format!(
            "{}: {} data file(s) written and not committed",
            t.identifier(),
            paths.len()
        ))),
    }
}

/// Append the rows. No rows make no snapshot.
pub async fn append(
    catalog: &dyn LakeCatalog,
    t: &Table,
    rows: SendableRecordBatchStream,
) -> Result<Written> {
    let (files, n) = data_files(t, rows).await?;
    if files.is_empty() {
        return Ok(Written {
            rows: 0,
            files: 0,
            snapshot_id: None,
        });
    }
    let mut change = Change::new(Operation::Append);
    change.add_data = files;
    finish(catalog, t, change, n).await
}

/// The rows become the table's whole content, in one snapshot: readers see the old rows or the new ones,
/// and the history stays.
pub async fn replace(
    catalog: &dyn LakeCatalog,
    t: &Table,
    rows: SendableRecordBatchStream,
) -> Result<Written> {
    replace_as(catalog, t, None, rows).await
}

/// [`replace`], the table's columns becoming `columns` in the same snapshot: a reader never sees new
/// columns with old rows.
pub async fn replace_as(
    catalog: &dyn LakeCatalog,
    t: &Table,
    columns: Option<&Schema>,
    rows: SendableRecordBatchStream,
) -> Result<Written> {
    let schema = match columns {
        Some(c) => crate::schema::next(t, c)?,
        None => None,
    };
    let (data, deletes) = live_files(t).await?;
    let (files, n) = match &schema {
        Some(s) => data_files(&crate::schema::with(t, s.clone())?.0, rows).await?,
        None => data_files(t, rows).await?,
    };
    let mut change = Change::new(Operation::Overwrite);
    change.schema = schema;
    change.add_data = files;
    change.remove = data
        .iter()
        .chain(&deletes)
        .map(|f| f.file_path().to_string())
        .collect::<HashSet<_>>();
    finish(catalog, t, change, n).await
}
