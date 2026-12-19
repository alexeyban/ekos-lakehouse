//! The spike's table, its rows, and reading/writing them through iceberg-rust.

use anyhow::{Context, Result};
use arrow_array::cast::AsArray;
use arrow_array::types::{Decimal128Type, Float64Type, Int64Type, TimestampMicrosecondType};
use arrow_array::{
    ArrayRef, Decimal128Array, Float64Array, Int64Array, RecordBatch, StringArray,
    TimestampMicrosecondArray,
};
use futures::TryStreamExt;
use iceberg::arrow::{RecordBatchPartitionSplitter, schema_to_arrow_schema};
use iceberg::metadata_columns::{delete_file_path_field, delete_file_pos_field};
use iceberg::spec::{
    DataContentType, DataFile, DataFileFormat, NestedField, PartitionKey, PrimitiveType, Schema,
    Struct, Type,
};
use iceberg::table::Table;
use iceberg::writer::base_writer::data_file_writer::DataFileWriterBuilder;
use iceberg::writer::base_writer::equality_delete_writer::{
    EqualityDeleteFileWriterBuilder, EqualityDeleteWriterConfig,
};
use iceberg::writer::file_writer::ParquetWriterBuilder;
use iceberg::writer::file_writer::location_generator::{
    DefaultFileNameGenerator, DefaultLocationGenerator,
};
use iceberg::writer::file_writer::rolling_writer::RollingFileWriterBuilder;
use iceberg::writer::{IcebergWriter, IcebergWriterBuilder};
use parquet::file::properties::WriterProperties;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub region: String,
    pub amount: i128,
    pub ts: i64,
    pub note: Option<String>,
    pub ratio: f64,
}

pub type Model = BTreeMap<i64, Row>;

pub fn row(id: i64, v: i64) -> Row {
    Row {
        region: ["north", "south", "east", "west"][(id % 4) as usize].into(),
        amount: (id as i128 * 137 + v as i128 * 10_001) - 250_000,
        ts: 1_700_000_000_000_000 + id * 1_000_003 + v,
        note: (id % 7 != 0).then(|| format!("row {id} v{v} żółć, \"q\"")),
        ratio: id as f64 / 8.0 + v as f64,
    }
}

pub fn schema() -> Result<Schema> {
    let f = |id, name: &str, t| Arc::new(NestedField::optional(id, name, Type::Primitive(t)));
    Ok(Schema::builder()
        .with_fields(vec![
            f(1, "id", PrimitiveType::Long),
            f(2, "region", PrimitiveType::String),
            f(
                3,
                "amount",
                PrimitiveType::Decimal {
                    precision: 12,
                    scale: 2,
                },
            ),
            f(4, "ts", PrimitiveType::Timestamp),
            f(5, "note", PrimitiveType::String),
            f(6, "ratio", PrimitiveType::Double),
        ])
        .build()?)
}

pub fn batch(rows: &[(i64, Row)]) -> Result<RecordBatch> {
    let s = Arc::new(schema_to_arrow_schema(&schema()?)?);
    let cols: Vec<ArrayRef> = vec![
        Arc::new(Int64Array::from_iter_values(rows.iter().map(|r| r.0))),
        Arc::new(StringArray::from_iter_values(
            rows.iter().map(|r| &r.1.region),
        )),
        Arc::new(
            Decimal128Array::from_iter_values(rows.iter().map(|r| r.1.amount))
                .with_precision_and_scale(12, 2)?,
        ),
        Arc::new(TimestampMicrosecondArray::from_iter_values(
            rows.iter().map(|r| r.1.ts),
        )),
        Arc::new(StringArray::from_iter(
            rows.iter().map(|r| r.1.note.as_deref()),
        )),
        Arc::new(Float64Array::from_iter_values(
            rows.iter().map(|r| r.1.ratio),
        )),
    ];
    Ok(RecordBatch::try_new(s, cols)?)
}

fn rolling(
    t: &Table,
    schema: iceberg::spec::SchemaRef,
    tag: &str,
) -> Result<
    RollingFileWriterBuilder<
        ParquetWriterBuilder,
        DefaultLocationGenerator,
        DefaultFileNameGenerator,
    >,
> {
    let props = WriterProperties::builder()
        .set_compression(parquet::basic::Compression::ZSTD(Default::default()))
        .build();
    Ok(RollingFileWriterBuilder::new_with_default_file_size(
        ParquetWriterBuilder::new(props, schema),
        t.file_io().clone(),
        DefaultLocationGenerator::new(t.metadata())?,
        DefaultFileNameGenerator::new(
            tag.into(),
            Some(uuid::Uuid::new_v4().to_string()),
            DataFileFormat::Parquet,
        ),
    ))
}

/// One data file per partition (or one, unpartitioned).
pub async fn write(t: &Table, b: RecordBatch) -> Result<Vec<DataFile>> {
    let schema = t.metadata().current_schema().clone();
    let spec = t.metadata().default_partition_spec().clone();
    let parts: Vec<(Option<PartitionKey>, RecordBatch)> = if spec.is_unpartitioned() {
        vec![(None, b)]
    } else {
        RecordBatchPartitionSplitter::try_new_with_computed_values(schema.clone(), spec)?
            .split(&b)?
            .into_iter()
            .map(|(k, b)| (Some(k), b))
            .collect()
    };
    let mut out = vec![];
    for (k, b) in parts {
        let mut w = DataFileWriterBuilder::new(rolling(t, schema.clone(), "data")?)
            .build(k)
            .await?;
        w.write(b).await?;
        out.extend(w.close().await?);
    }
    Ok(out)
}

pub async fn equality_deletes(t: &Table, keys: &RecordBatch) -> Result<Vec<DataFile>> {
    let cfg = EqualityDeleteWriterConfig::new(vec![1], t.metadata().current_schema().clone())?;
    let s = Arc::new(iceberg::arrow::arrow_schema_to_schema(
        cfg.projected_arrow_schema_ref(),
    )?);
    let mut w = EqualityDeleteFileWriterBuilder::new(rolling(t, s, "eq-delete")?, cfg)
        .build(None)
        .await?;
    w.write(keys.clone()).await?;
    Ok(w.close().await?)
}

/// iceberg-rust has no position-delete writer: a Parquet file of (file_path, pos) with the reserved
/// field ids, sorted, one per partition of the files it names.
pub async fn position_deletes(
    t: &Table,
    hits: &[(String, i64)],
    files: &HashMap<String, DataFile>,
) -> Result<Vec<DataFile>> {
    let s = Arc::new(
        Schema::builder()
            .with_fields(vec![
                delete_file_path_field().clone(),
                delete_file_pos_field().clone(),
            ])
            .build()?,
    );
    let arrow = Arc::new(schema_to_arrow_schema(&s)?);
    let mut groups: Vec<(Struct, Vec<(String, i64)>)> = vec![];
    for h in hits {
        let p = files
            .get(&h.0)
            .with_context(|| format!("{} is not a live file", h.0))?
            .partition()
            .clone();
        match groups.iter_mut().find(|g| g.0 == p) {
            Some(g) => g.1.push(h.clone()),
            None => groups.push((p, vec![h.clone()])),
        }
    }
    let spec = t.metadata().default_partition_spec();
    let mut out = vec![];
    for (p, mut rows) in groups {
        rows.sort();
        let b = RecordBatch::try_new(
            arrow.clone(),
            vec![
                Arc::new(StringArray::from_iter_values(rows.iter().map(|r| &r.0))),
                Arc::new(Int64Array::from_iter_values(rows.iter().map(|r| r.1))),
            ],
        )?;
        let key = (!spec.is_unpartitioned()).then(|| {
            PartitionKey::new(
                spec.as_ref().clone(),
                t.metadata().current_schema().clone(),
                p.clone(),
            )
        });
        let mut w = rolling(t, s.clone(), "pos-delete")?.build();
        w.write(&key, &b).await?;
        for mut f in w.close().await? {
            f.content(DataContentType::PositionDeletes)
                .partition(p.clone())
                .partition_spec_id(spec.spec_id());
            out.push(f.build().map_err(|e| anyhow::anyhow!("{e}"))?);
        }
    }
    Ok(out)
}

/// iceberg-rust scans the current snapshot with the schema that snapshot was written with; Java, Trino
/// and Spark use the table's current one. Until the next write, a column just added (or renamed, or
/// widened) is not there. The same table with its current snapshot naming the current schema, in
/// memory only.
pub fn with_current_schema(t: &Table) -> Result<Table> {
    let m = t.metadata();
    let Some(cur) = m.current_snapshot_id() else {
        return Ok(t.clone());
    };
    let mut j = serde_json::to_value(m)?;
    for s in j["snapshots"].as_array_mut().into_iter().flatten() {
        if s["snapshot-id"] == cur {
            s["schema-id"] = m.current_schema_id().into();
        }
    }
    Ok(Table::builder()
        .file_io(t.file_io().clone())
        .identifier(t.identifier().clone())
        .metadata(serde_json::from_value::<iceberg::spec::TableMetadata>(j)?)
        .metadata_location(t.metadata_location_result()?)
        .runtime(iceberg::Runtime::try_current()?)
        .build()?)
}

/// Live data files and delete files of the current snapshot, by path.
pub async fn live(t: &Table) -> Result<(HashMap<String, DataFile>, HashMap<String, DataFile>)> {
    let (mut data, mut deletes) = (HashMap::new(), HashMap::new());
    if let Some(s) = t.metadata().current_snapshot() {
        for mf in t.manifest_list_reader(s).load().await?.consume_entries() {
            for e in t.manifest_reader().read(&mf).await?.entries() {
                if e.is_alive() {
                    let m = if e.content_type() == DataContentType::Data {
                        &mut data
                    } else {
                        &mut deletes
                    };
                    m.insert(e.file_path().to_string(), e.data_file.clone());
                }
            }
        }
    }
    Ok((data, deletes))
}

/// Current rows as iceberg-rust reads them (delete files applied), with file and position.
pub async fn scan(t: &Table) -> Result<Vec<(i64, Row, String, i64)>> {
    if t.metadata().current_snapshot().is_none() {
        return Ok(vec![]);
    }
    let bs: Vec<RecordBatch> = t
        .scan()
        .select([
            "id", "region", "amount", "ts", "note", "ratio", "_file", "_pos",
        ])
        .build()?
        .to_arrow()
        .await?
        .try_collect()
        .await?;
    let mut out = vec![];
    for b in bs {
        let files = arrow_cast_string(b.column(6))?;
        let (id, am, ts) = (
            b.column(0).as_primitive::<Int64Type>(),
            b.column(2).as_primitive::<Decimal128Type>(),
            b.column(3).as_primitive::<TimestampMicrosecondType>(),
        );
        let (region, note) = (
            arrow_cast_string(b.column(1))?,
            arrow_cast_string(b.column(4))?,
        );
        let (ratio, pos) = (
            b.column(5).as_primitive::<Float64Type>(),
            b.column(7).as_primitive::<Int64Type>(),
        );
        for i in 0..b.num_rows() {
            out.push((
                id.value(i),
                Row {
                    region: region[i].clone().unwrap_or_default(),
                    amount: am.value(i),
                    ts: ts.value(i),
                    note: note[i].clone(),
                    ratio: ratio.value(i),
                },
                files[i].clone().unwrap_or_default(),
                pos.value(i),
            ));
        }
    }
    Ok(out)
}

fn arrow_cast_string(a: &ArrayRef) -> Result<Vec<Option<String>>> {
    let a = arrow_cast::cast(a, &arrow_schema::DataType::Utf8)?;
    Ok(a.as_string::<i32>()
        .iter()
        .map(|v| v.map(String::from))
        .collect())
}
