//! Changing some of a table's rows in one snapshot (EKOS RFC 0308 §4.1): merge, history, delete.
//!
//! One query says what happens. It reads the table as [`TARGET`], whose rows carry the file and the place
//! they are in, and gives the table's columns with `_file` and `_pos`: with a place, the row is the new
//! version of the row there; without one, it is a new row. A second query, when there is one, gives the
//! places of rows that go.

use crate::catalog::LakeCatalog;
use crate::commit::Change;
use crate::session::{CATALOG, Engine, with_current_schema};
use crate::write::{Written, data_files, finish, live_files};
use anyhow::{Context, Result, bail, ensure};
use async_trait::async_trait;
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, Int64Array, RecordBatch, RecordBatchOptions, StringArray,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Field, Int64Type, Schema as ArrowSchema, SchemaRef};
use datafusion::catalog::{
    MemTable, MemoryCatalogProvider, MemorySchemaProvider, SchemaProvider, Session, TableProvider,
};
use datafusion::datasource::TableType;
use datafusion::error::{DataFusionError, Result as DFResult};
use datafusion::execution::{SendableRecordBatchStream, TaskContext};
use datafusion::physical_plan::ExecutionPlan;
use datafusion::physical_plan::stream::RecordBatchStreamAdapter;
use datafusion::physical_plan::streaming::{PartitionStream, StreamingTableExec};
use datafusion::prelude::{Expr, SessionContext};
use futures::StreamExt;
use iceberg::arrow::schema_to_arrow_schema;
use iceberg::metadata_columns::{delete_file_path_field, delete_file_pos_field};
use iceberg::spec::{
    DataContentType, DataFile, DataFileFormat, Operation, PartitionKey, Schema, Struct,
};
use iceberg::table::Table;
use iceberg::writer::file_writer::ParquetWriterBuilder;
use iceberg::writer::file_writer::location_generator::{
    DefaultFileNameGenerator, DefaultLocationGenerator,
};
use iceberg::writer::file_writer::rolling_writer::RollingFileWriterBuilder;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

/// The table being changed, in the queries of a [`Rewrite`].
pub const TARGET: &str = "ekos_given.ekos.target";
/// The rows handed over, in the queries of a [`Rewrite`].
pub const SOURCE: &str = "ekos_given.ekos.source";

const FILE: &str = "_file";
const POS: &str = "_pos";

/// How the rows that change leave their files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// Their places go to delete files; the new versions are appended.
    MergeOnRead,
    /// The table is written again without them.
    CopyOnWrite,
}

impl Strategy {
    pub fn name(self) -> &'static str {
        match self {
            Strategy::MergeOnRead => "merge_on_read",
            Strategy::CopyOnWrite => "copy_on_write",
        }
    }
}

/// What a rewrite did, and how, with the reason.
#[derive(Debug, Clone)]
pub struct Rewritten {
    pub written: Written,
    /// Rows that had an earlier version, or went.
    pub replaced: u64,
    pub added: u64,
    pub strategy: Strategy,
    pub reason: String,
}

pub struct Rewrite<'a> {
    /// The table's columns, `_file` and `_pos`.
    pub rows: &'a str,
    /// `_file` and `_pos` of rows that go.
    pub gone: Option<&'a str>,
    /// The table's columns from this snapshot on: those it has and new ones.
    pub columns: Option<Schema>,
    /// `None`: chosen by how many rows change.
    pub strategy: Option<Strategy>,
}

/// A table's rows with their places, at one snapshot.
#[derive(Debug)]
struct Placed {
    table: Table,
    /// With `_file` and `_pos` at the end.
    schema: SchemaRef,
}

impl Placed {
    fn new(table: &Table) -> Result<Placed> {
        let table = with_current_schema(table)?;
        let of = schema_to_arrow_schema(table.metadata().current_schema())?;
        let mut fields = of.fields().to_vec();
        fields.push(Arc::new(Field::new(FILE, DataType::Utf8, false)));
        fields.push(Arc::new(Field::new(POS, DataType::Int64, false)));
        Ok(Placed {
            table,
            schema: Arc::new(ArrowSchema::new(fields)),
        })
    }
}

#[async_trait]
impl TableProvider for Placed {
    fn schema(&self) -> SchemaRef {
        self.schema.clone()
    }
    fn table_type(&self) -> TableType {
        TableType::Base
    }
    async fn scan(
        &self,
        _: &dyn Session,
        projection: Option<&Vec<usize>>,
        _: &[Expr],
        limit: Option<usize>,
    ) -> DFResult<Arc<dyn ExecutionPlan>> {
        let schema = match projection {
            Some(p) => Arc::new(self.schema.project(p)?),
            None => self.schema.clone(),
        };
        let part = Arc::new(Part {
            table: self.table.clone(),
            schema: schema.clone(),
        });
        Ok(Arc::new(StreamingTableExec::try_new(
            schema,
            vec![part],
            None,
            None,
            false,
            limit,
        )?))
    }
}

#[derive(Debug)]
struct Part {
    table: Table,
    schema: SchemaRef,
}

fn ext(e: iceberg::Error) -> DataFusionError {
    DataFusionError::External(Box::new(e))
}

impl PartitionStream for Part {
    fn schema(&self) -> &SchemaRef {
        &self.schema
    }
    fn execute(&self, _: Arc<TaskContext>) -> SendableRecordBatchStream {
        let (table, schema) = (self.table.clone(), self.schema.clone());
        let out = schema.clone();
        let rows = async move {
            if table.metadata().current_snapshot().is_none() {
                return Ok(futures::stream::empty().boxed());
            }
            let mut names: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
            // `count(*)` asks for no column, and the scan needs one to count.
            if names.is_empty() {
                names.push(POS.into());
            }
            let rows = table.scan().select(names).build().map_err(ext)?;
            let rows = rows.to_arrow().await.map_err(ext)?;
            Ok::<_, DataFusionError>(
                rows.map(move |b| {
                    let b = b.map_err(ext)?;
                    // The file's name comes run-length encoded.
                    let columns: Vec<ArrayRef> = schema
                        .fields()
                        .iter()
                        .zip(b.columns())
                        .map(|(f, c)| cast(c, f.data_type()))
                        .collect::<Result<_, _>>()?;
                    let n = RecordBatchOptions::new().with_row_count(Some(b.num_rows()));
                    Ok(RecordBatch::try_new_with_options(
                        schema.clone(),
                        columns,
                        &n,
                    )?)
                })
                .boxed(),
            )
        };
        let rows = futures::stream::once(rows).flat_map(|r| match r {
            Ok(s) => s,
            Err(e) => futures::stream::once(async { Err(e) }).boxed(),
        });
        Box::pin(RecordBatchStreamAdapter::new(out, rows))
    }
}

type Place = (String, i64);

fn places(b: &RecordBatch) -> Result<Vec<Option<Place>>> {
    let column = |n: &str, t| -> Result<ArrayRef> {
        let c = b.column_by_name(n);
        Ok(cast(
            c.with_context(|| format!("the query gives no {n}"))?,
            &t,
        )?)
    };
    let (file, pos) = (column(FILE, DataType::Utf8)?, column(POS, DataType::Int64)?);
    let (file, pos) = (file.as_string::<i32>(), pos.as_primitive::<Int64Type>());
    (0..b.num_rows())
        .map(|i| match (file.is_null(i), pos.is_null(i)) {
            (true, true) => Ok(None),
            (false, false) => Ok(Some((file.value(i).to_string(), pos.value(i)))),
            _ => bail!("a row has a file and no place in it"),
        })
        .collect()
}

/// The queries' session: the lake's tables, [`TARGET`], and what the caller hands over.
fn context(
    engine: &Engine,
    table: &Table,
    given: Vec<(&str, Arc<dyn TableProvider>)>,
) -> Result<SessionContext> {
    let ctx = engine.apart();
    let schema = Arc::new(MemorySchemaProvider::new());
    schema.register_table("target".into(), Arc::new(Placed::new(table)?))?;
    for (n, t) in given {
        schema.register_table(n.into(), t)?;
    }
    let catalog = MemoryCatalogProvider::new();
    datafusion::catalog::CatalogProvider::register_schema(&catalog, "ekos", schema)?;
    ctx.register_catalog("ekos_given", Arc::new(catalog));
    Ok(ctx)
}

/// Runs `r` on `table`. `given` are tables of the caller's, as `ekos_given.ekos.<name>`.
pub async fn rewrite(
    engine: &Engine,
    table: &Table,
    given: Vec<(&str, Arc<dyn TableProvider>)>,
    r: Rewrite<'_>,
) -> Result<Rewritten> {
    let id = table.identifier();
    let ctx = context(engine, table, given)?;
    let (data, deletes) = live_files(table).await?;

    let mut hits: HashSet<Place> = HashSet::new();
    let mut take = |p: Place| -> Result<()> {
        // Trino's error for a key that is not one, in our words.
        ensure!(
            hits.insert(p),
            "{id}: two rows of the query are for one row of the table: its key is not unique"
        );
        Ok(())
    };
    let mut replaced = 0;
    if let Some(sql) = r.gone {
        let mut s = crate::parse::query(&ctx, sql)
            .await?
            .execute_stream()
            .await?;
        while let Some(b) = s.next().await {
            for p in places(&b?)? {
                take(p.context("a row that goes has no place")?)?;
                replaced += 1;
            }
        }
    }

    // The new versions and the new rows are written as they come, their places kept aside.
    let rows = crate::parse::query(&ctx, r.rows)
        .await?
        .execute_stream()
        .await?;
    let seen: Arc<Mutex<Vec<Place>>> = Arc::default();
    let new = {
        let seen = seen.clone();
        let keep: Vec<usize> = (0..rows.schema().fields().len())
            .filter(|i| !matches!(rows.schema().field(*i).name().as_str(), FILE | POS))
            .collect();
        let schema = Arc::new(rows.schema().project(&keep)?);
        let rows = rows.map(move |b| {
            let b = b?;
            let found = places(&b).map_err(|e| DataFusionError::Execution(format!("{e:#}")))?;
            seen.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(found.into_iter().flatten());
            Ok(b.project(&keep)?)
        });
        Box::pin(RecordBatchStreamAdapter::new(schema, rows)) as SendableRecordBatchStream
    };
    let after = match &r.columns {
        Some(s) => crate::schema::with(table, s.clone())?.0,
        None => table.clone(),
    };
    let (mut files, mut n) = data_files(&after, new).await?;
    let found = std::mem::take(&mut *seen.lock().unwrap_or_else(PoisonError::into_inner));
    let added = n - found.len() as u64;
    replaced += found.len() as u64;
    for p in found {
        take(p)?;
    }

    let rows = |f: &[DataFile]| f.iter().map(DataFile::record_count).sum::<u64>();
    let live = rows(&data).saturating_sub(rows(&deletes));
    let (strategy, reason) = match r.strategy {
        Some(s) => (s, "asked for".into()),
        None if table.metadata().partition_specs_iter().len() > 1 => (
            Strategy::CopyOnWrite,
            "the table has had another partition spec".into(),
        ),
        None if replaced * 3 >= live && replaced > 0 => (
            Strategy::CopyOnWrite,
            format!("{replaced} of {live} rows change: a third or more"),
        ),
        None => (
            Strategy::MergeOnRead,
            format!("{replaced} of {live} rows change"),
        ),
    };
    if replaced == 0 && files.is_empty() && r.columns.is_none() {
        return Ok(Rewritten {
            written: Written {
                rows: 0,
                files: 0,
                snapshot_id: None,
            },
            replaced: 0,
            added: 0,
            strategy,
            reason: "nothing changes".into(),
        });
    }

    let mut change = Change::new(Operation::Overwrite);
    change.schema = r.columns;
    if replaced > 0 {
        match strategy {
            Strategy::MergeOnRead => {
                let by: HashMap<&str, &DataFile> =
                    data.iter().map(|f| (f.file_path(), f)).collect();
                change.add_deletes = position_deletes(table, hits, &by).await?;
            }
            Strategy::CopyOnWrite => {
                let (f, p): (Vec<String>, Vec<i64>) = hits.into_iter().unzip();
                let out = RecordBatch::try_from_iter([
                    ("f", Arc::new(StringArray::from(f)) as ArrayRef),
                    ("p", Arc::new(Int64Array::from(p)) as ArrayRef),
                ])?;
                ctx.register_table(
                    "ekos_given.ekos.out",
                    Arc::new(MemTable::try_new(out.schema(), vec![vec![out]])?),
                )?;
                let m = after.metadata().current_schema().clone();
                let had = table.metadata().current_schema();
                let columns: Vec<String> = m
                    .as_struct()
                    .fields()
                    .iter()
                    .map(|f| {
                        let q = format!("\"{}\"", f.name.replace('"', "\"\""));
                        if had.field_by_id(f.id).is_some() {
                            format!("t.{q}")
                        } else {
                            format!("NULL AS {q}")
                        }
                    })
                    .collect();
                let sql = format!(
                    "SELECT {} FROM {TARGET} t LEFT ANTI JOIN ekos_given.ekos.out o \
                     ON t._file = o.f AND t._pos = o.p",
                    columns.join(", ")
                );
                let kept = crate::parse::query(&ctx, &sql).await?;
                let (more, k) = data_files(&after, kept.execute_stream().await?).await?;
                files.extend(more);
                n += k;
                let all = data.iter().chain(&deletes);
                change.remove = all.map(|f| f.file_path().to_string()).collect();
            }
        }
    }
    change.add_data = files;
    let written = finish(
        engine.catalog.as_ref() as &dyn LakeCatalog,
        table,
        change,
        n,
    )
    .await?;
    Ok(Rewritten {
        written,
        replaced,
        added,
        strategy,
        reason,
    })
}

/// iceberg-rust has no position-delete writer: a Parquet file of file and place with the reserved field
/// ids, in order, one per partition of the files it names.
async fn position_deletes(
    t: &Table,
    hits: HashSet<Place>,
    files: &HashMap<&str, &DataFile>,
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
    let mut groups: Vec<(Struct, Vec<Place>)> = vec![];
    let mut group_of: BTreeMap<String, usize> = BTreeMap::new();
    for h in hits {
        let g = match group_of.get(&h.0) {
            Some(g) => *g,
            None => {
                let f = files.get(h.0.as_str());
                let p = f
                    .with_context(|| format!("{} is not a live file", h.0))?
                    .partition()
                    .clone();
                let g = groups.iter().position(|g| g.0 == p).unwrap_or_else(|| {
                    groups.push((p, vec![]));
                    groups.len() - 1
                });
                group_of.insert(h.0.clone(), g);
                g
            }
        };
        groups[g].1.push(h);
    }
    let spec = t.metadata().default_partition_spec();
    let mut out = vec![];
    for (p, mut rows) in groups {
        rows.sort_unstable();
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
        let mut w = RollingFileWriterBuilder::new_with_default_file_size(
            ParquetWriterBuilder::new(crate::write::compressed(), s.clone()),
            t.file_io().clone(),
            DefaultLocationGenerator::new(t.metadata())?,
            DefaultFileNameGenerator::new(
                "ekos-deletes".into(),
                Some(uuid::Uuid::new_v4().to_string()),
                DataFileFormat::Parquet,
            ),
        )
        .build();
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

/// A table's name in a query of the engine.
pub fn name_of(t: &Table) -> String {
    let id = t.identifier();
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    format!(
        "{CATALOG}.{}.{}",
        q(&id.namespace().join(".")),
        q(id.name())
    )
}
