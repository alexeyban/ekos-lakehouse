//! DataFusion over the Iceberg catalog: tables resolved on first use, identifiers folded as Trino
//! folds them, and the few functions generated SQL uses that DataFusion lacks.

use crate::catalogs::{Outcome, Rest};
use crate::commit::{Change, stage};
use crate::data::{live, with_current_schema};
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, BinaryArray, Int64Array, RecordBatch, StringArray,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, SchemaRef};
use datafusion::catalog::{CatalogProvider, SchemaProvider, TableProvider};
use datafusion::error::{DataFusionError, Result as DFResult};
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::logical_expr::{ColumnarValue, Volatility, create_udf};
use datafusion::prelude::{DataFrame, SessionConfig, SessionContext};
use futures::StreamExt;
use iceberg::spec::{DataFileFormat, NestedField, Operation, PrimitiveType, Schema, Type};
use iceberg::writer::base_writer::data_file_writer::DataFileWriterBuilder;
use iceberg::writer::file_writer::ParquetWriterBuilder;
use iceberg::writer::file_writer::location_generator::{
    DefaultFileNameGenerator, DefaultLocationGenerator,
};
use iceberg::writer::file_writer::rolling_writer::RollingFileWriterBuilder;
use iceberg::writer::{IcebergWriter, IcebergWriterBuilder};
use iceberg::{Catalog, NamespaceIdent, TableCreation, TableIdent};
use iceberg_datafusion::IcebergStaticTableProvider;
use std::sync::Arc;

#[derive(Debug)]
struct Cat(Arc<dyn Catalog>);

#[derive(Debug)]
struct Ns(Arc<dyn Catalog>, NamespaceIdent);

impl CatalogProvider for Cat {
    fn schema_names(&self) -> Vec<String> {
        vec![]
    }
    fn schema(&self, name: &str) -> Option<Arc<dyn SchemaProvider>> {
        Some(Arc::new(Ns(
            self.0.clone(),
            NamespaceIdent::new(name.into()),
        )))
    }
}

#[async_trait]
impl SchemaProvider for Ns {
    fn table_names(&self) -> Vec<String> {
        vec![]
    }
    fn table_exist(&self, _: &str) -> bool {
        true
    }
    async fn table(&self, name: &str) -> DFResult<Option<Arc<dyn TableProvider>>> {
        let ext = |e: anyhow::Error| DataFusionError::External(e.into());
        let id = TableIdent::new(self.1.clone(), name.into());
        let t = match self.0.load_table(&id).await {
            Ok(t) => with_current_schema(&t).map_err(ext)?,
            Err(_) => return Ok(None),
        };
        let p = IcebergStaticTableProvider::try_new_from_table(t)
            .await
            .map_err(|e| ext(e.into()))?;
        Ok(Some(Arc::new(p)))
    }
}

/// Trino folds every identifier, quoted ones too; DataFusion folds only unquoted ones. The same
/// statement with its quoted identifiers in lower case.
pub fn fold(sql: &str) -> Result<String> {
    // `SPIKE_DIALECT=1`: the product's dialect (RFC 0308 §5) in place of folding alone.
    if std::env::var_os("SPIKE_DIALECT").is_some() {
        return Ok(ekos_lakehouse_lake_sql::query(sql)?);
    }
    use datafusion::sql::sqlparser::dialect::GenericDialect;
    use datafusion::sql::sqlparser::tokenizer::{Token, Tokenizer};
    Ok(Tokenizer::new(&GenericDialect {}, sql)
        .tokenize()?
        .into_iter()
        .map(|t| match t {
            Token::Word(mut w) if w.quote_style == Some('"') => {
                w.value = w.value.to_lowercase();
                Token::Word(w).to_string()
            }
            t => t.to_string(),
        })
        .collect())
}

fn unary(
    f: impl Fn(&ArrayRef) -> DFResult<ArrayRef> + Send + Sync + 'static,
) -> Arc<dyn Fn(&[ColumnarValue]) -> DFResult<ColumnarValue> + Send + Sync> {
    Arc::new(move |a| {
        let a = ColumnarValue::values_to_arrays(a)?;
        Ok(ColumnarValue::Array(f(&a[0])?))
    })
}

fn functions(ctx: &SessionContext) {
    use DataType::{Binary, Int64, Utf8};
    let im = Volatility::Immutable;
    ctx.register_udf(create_udf(
        "to_utf8",
        vec![Utf8],
        Binary,
        im,
        unary(|a| Ok(cast(a, &Binary)?)),
    ));
    ctx.register_udf(create_udf(
        "to_hex",
        vec![Binary],
        Utf8,
        im,
        unary(|a| {
            let it = a
                .as_binary::<i32>()
                .iter()
                .map(|v| v.map(|b| b.iter().map(|x| format!("{x:02X}")).collect::<String>()));
            Ok(Arc::new(StringArray::from_iter(it)))
        }),
    ));
    ctx.register_udf(create_udf(
        "hmac_sha256",
        vec![Binary, Binary],
        Binary,
        im,
        Arc::new(|a| {
            use hmac::Mac;
            let a = ColumnarValue::values_to_arrays(a)?;
            let (m, k) = (a[0].as_binary::<i32>(), a[1].as_binary::<i32>());
            let out: Vec<Option<Vec<u8>>> = m
                .iter()
                .zip(k.iter())
                .map(|(m, k)| {
                    let (m, k) = (m?, k?);
                    let mut h = hmac::Hmac::<sha2::Sha256>::new_from_slice(k).ok()?;
                    h.update(m);
                    Some(h.finalize().into_bytes().to_vec())
                })
                .collect();
            Ok(ColumnarValue::Array(Arc::new(BinaryArray::from_iter(out))))
        }),
    ));
    // The first 15 hex digits of a hash as an integer (RFC 0155): DataFusion reads no hexadecimal.
    ctx.register_udf(create_udf(
        "ekos_prefix60",
        vec![Utf8],
        Int64,
        im,
        unary(|a| {
            let it = a
                .as_string::<i32>()
                .iter()
                .map(|v| v.and_then(|s| i64::from_str_radix(s.get(..15)?, 16).ok()));
            Ok(Arc::new(Int64Array::from_iter(it)))
        }),
    ));
}

pub fn session(catalog: Arc<dyn Catalog>, adapted: bool) -> Result<SessionContext> {
    let cfg = SessionConfig::new()
        .with_create_default_catalog_and_schema(true)
        .with_information_schema(true)
        // Without a zone, `timestamp with time zone` silently becomes a plain timestamp.
        .set_str("datafusion.execution.time_zone", "+00:00")
        // Trino and PostgreSQL sort nulls last in both directions; DataFusion puts them first on DESC.
        .set_str("datafusion.sql_parser.default_null_ordering", "nulls_last")
        .set_bool("datafusion.sql_parser.map_string_types_to_utf8view", false);
    let rt = RuntimeEnvBuilder::new()
        .with_memory_limit(4 << 30, 1.0)
        .build_arc()?;
    let ctx = SessionContext::new_with_config_rt(cfg, rt);
    ctx.register_catalog("iceberg", Arc::new(Cat(catalog)));
    if adapted {
        functions(&ctx);
        ekos_lakehouse_engine::trino::register(&ctx);
    }
    Ok(ctx)
}

fn iceberg_type(t: &DataType) -> Result<PrimitiveType> {
    Ok(match t {
        DataType::Boolean => PrimitiveType::Boolean,
        DataType::Int8 | DataType::Int16 | DataType::Int32 => PrimitiveType::Int,
        DataType::Int64 | DataType::UInt32 => PrimitiveType::Long,
        DataType::Float32 => PrimitiveType::Float,
        DataType::Float64 => PrimitiveType::Double,
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => PrimitiveType::String,
        DataType::Binary | DataType::LargeBinary | DataType::BinaryView => PrimitiveType::Binary,
        DataType::Date32 => PrimitiveType::Date,
        DataType::Timestamp(_, None) => PrimitiveType::Timestamp,
        DataType::Timestamp(_, Some(_)) => PrimitiveType::Timestamptz,
        DataType::Decimal128(p, s) if *s >= 0 => PrimitiveType::Decimal {
            precision: *p as u32,
            scale: *s as u32,
        },
        o => bail!("no Iceberg type for {o}"),
    })
}

fn to_schema(s: &SchemaRef) -> Result<Schema> {
    let f = s.fields().iter().enumerate().map(|(i, f)| {
        let t = iceberg_type(f.data_type()).with_context(|| f.name().clone())?;
        Ok(Arc::new(NestedField::optional(
            i as i32 + 1,
            f.name(),
            Type::Primitive(t),
        )))
    });
    Ok(Schema::builder()
        .with_fields(f.collect::<Result<Vec<_>>>()?)
        .build()?)
}

/// The `table` materialisation: the query's rows become the table's whole content in one snapshot.
pub async fn materialise(rest: &Rest, df: DataFrame, id: &TableIdent) -> Result<u64> {
    let cat = &rest.catalog;
    let schema = to_schema(&df.clone().create_physical_plan().await?.schema())?;
    let t = if cat.table_exists(id).await? {
        let t = cat.load_table(id).await?;
        if iceberg::arrow::schema_to_arrow_schema(t.metadata().current_schema())?
            != iceberg::arrow::schema_to_arrow_schema(&schema)?
        {
            bail!("{id}: the table has another schema (the spike does not evolve a model)");
        }
        t
    } else {
        cat.create_table(
            id.namespace(),
            TableCreation::builder()
                .name(id.name().into())
                .schema(schema)
                .build(),
        )
        .await?
    };
    let target: SchemaRef = Arc::new(iceberg::arrow::schema_to_arrow_schema(
        t.metadata().current_schema(),
    )?);
    let names = DefaultFileNameGenerator::new(
        "ekos".into(),
        Some(uuid::Uuid::new_v4().to_string()),
        DataFileFormat::Parquet,
    );
    let props = parquet::file::properties::WriterProperties::builder()
        .set_compression(parquet::basic::Compression::ZSTD(Default::default()))
        .build();
    let roll = RollingFileWriterBuilder::new_with_default_file_size(
        ParquetWriterBuilder::new(props, t.metadata().current_schema().clone()),
        t.file_io().clone(),
        DefaultLocationGenerator::new(t.metadata())?,
        names,
    );
    let mut w = DataFileWriterBuilder::new(roll).build(None).await?;
    let mut s = df.execute_stream().await?;
    let mut rows = 0;
    while let Some(b) = s.next().await {
        let b = b?;
        if b.num_rows() == 0 {
            continue;
        }
        rows += b.num_rows() as u64;
        let cols = b
            .columns()
            .iter()
            .zip(target.fields())
            .map(|(c, f)| cast(c, f.data_type()));
        w.write(RecordBatch::try_new(
            target.clone(),
            cols.collect::<Result<Vec<_>, _>>()?,
        )?)
        .await?;
    }
    let mut ch = Change::new(Operation::Overwrite);
    ch.add_data = w.close().await?;
    let (d, x) = live(&t).await?;
    ch.remove = d.into_keys().chain(x.into_keys()).collect();
    match rest.commit(id, stage(&t, ch).await?).await? {
        Outcome::Committed => Ok(rows),
        Outcome::Conflict(e) => bail!("{id}: {e}"),
    }
}

/// Every value as text, `NULL` as an empty string: what an `EngineReader` returns.
pub async fn text_rows(ctx: &SessionContext, sql: &str) -> Result<Vec<Vec<String>>> {
    let mut out = vec![];
    for b in ctx.sql(sql).await?.collect().await? {
        let cols: Vec<ArrayRef> = b
            .columns()
            .iter()
            .map(|c| cast(c, &DataType::Utf8))
            .collect::<Result<_, _>>()?;
        for i in 0..b.num_rows() {
            out.push(
                cols.iter()
                    .map(|c| {
                        if c.is_null(i) {
                            String::new()
                        } else {
                            c.as_string::<i32>().value(i).into()
                        }
                    })
                    .collect(),
            );
        }
    }
    Ok(out)
}
