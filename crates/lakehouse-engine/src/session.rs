//! A DataFusion session over the catalog's tables, as `iceberg.<namespace>.<table>`.

use crate::catalog::{self, LakeCatalog};
use crate::config::LakeConfig;
use crate::functions;
use anyhow::{Context, Result};
use async_trait::async_trait;
use datafusion::arrow::array::RecordBatch;
use datafusion::catalog::{
    CatalogProvider, MemTable, MemoryCatalogProvider, MemorySchemaProvider, SchemaProvider,
    TableProvider,
};
use datafusion::error::{DataFusionError, Result as DFResult};
use datafusion::execution::disk_manager::{DiskManagerBuilder, DiskManagerMode};
use datafusion::execution::runtime_env::RuntimeEnvBuilder;
use datafusion::prelude::{DataFrame, SQLOptions, SessionConfig, SessionContext};
use iceberg::table::Table;
use iceberg::{NamespaceIdent, TableIdent};
use iceberg_datafusion::IcebergStaticTableProvider;
use std::sync::Arc;

/// The catalog's name in SQL, as in the Trino profile.
pub const CATALOG: &str = "iceberg";

/// The catalog, and sessions over it.
pub struct Engine {
    pub catalog: Arc<dyn LakeCatalog>,
    ctx: SessionContext,
}

impl Engine {
    pub async fn open(c: &LakeConfig) -> Result<Engine> {
        Engine::new(catalog::open(c).await?, c)
    }

    pub fn new(catalog: Arc<dyn LakeCatalog>, c: &LakeConfig) -> Result<Engine> {
        let cfg = SessionConfig::new()
            // Without a zone, `timestamp with time zone` silently becomes a plain timestamp.
            .set_str("datafusion.execution.time_zone", "+00:00")
            // The dialect nests a call per operator of a chain, up to 100.
            .set_usize("datafusion.sql_parser.recursion_limit", 150)
            // As Trino and PostgreSQL: DataFusion puts nulls first in a descending order.
            .set_str("datafusion.sql_parser.default_null_ordering", "nulls_last")
            .set_bool("datafusion.sql_parser.map_string_types_to_utf8view", false);
        let mut rt =
            RuntimeEnvBuilder::new().with_memory_limit(c.engine.memory_limit_mb << 20, 1.0);
        if let Some(d) = &c.engine.spill_dir {
            std::fs::create_dir_all(d).with_context(|| format!("{}", d.display()))?;
            rt = rt.with_disk_manager_builder(
                DiskManagerBuilder::default()
                    .with_mode(DiskManagerMode::Directories(vec![d.clone()])),
            );
        }
        let ctx = SessionContext::new_with_config_rt(cfg, rt.build_arc()?);
        ctx.register_catalog(CATALOG, Arc::new(Root(catalog.clone())));
        functions::register(&ctx);
        crate::trino::register(&ctx);
        Ok(Engine { catalog, ctx })
    }

    /// [`Engine::query`] with `rows` under the name `given`, which no table of the catalog has.
    pub async fn query_with(&self, sql: &str, rows: RecordBatch) -> Result<DataFrame> {
        // A session of its own: two runs at once must not see each other's rows.
        let ctx = SessionContext::new_with_state(self.ctx.state());
        let given = MemTable::try_new(rows.schema(), vec![vec![rows]])?;
        let schema = Arc::new(MemorySchemaProvider::new());
        schema.register_table("given".into(), Arc::new(given))?;
        let catalog = MemoryCatalogProvider::new();
        catalog.register_schema("ekos", schema)?;
        ctx.register_catalog("ekos_given", Arc::new(catalog));
        Ok(ctx.sql_with_options(sql, queries_only()).await?)
    }

    /// Plan one query. Anything that could change a table, a file or a setting is refused on its plan:
    /// DDL, DML, `COPY … TO` (which writes any path the process can), `SET`.
    pub async fn query(&self, sql: &str) -> Result<DataFrame> {
        Ok(self.ctx.sql_with_options(sql, queries_only()).await?)
    }
}

fn queries_only() -> SQLOptions {
    SQLOptions::new()
        .with_allow_ddl(false)
        .with_allow_dml(false)
        .with_allow_statements(false)
}

/// The columns a query gives, as it will give them. A `DataFrame`'s own schema is the one before types are
/// coerced: it says `integer` for `CASE WHEN … THEN 1 ELSE 2.5 END`, whose values are decimals.
pub async fn columns(df: &DataFrame) -> Result<datafusion::arrow::datatypes::SchemaRef> {
    Ok(df.clone().create_physical_plan().await?.schema())
}

/// The table with its current snapshot naming the current schema, in memory only. iceberg-rust scans a
/// snapshot with the schema it was written with; Java, Trino and Spark use the table's current one, so a
/// column just added would be missing until the next write (RFC 0308 §4.3).
pub fn with_current_schema(t: &Table) -> Result<Table> {
    let m = t.metadata();
    let Some(cur) = m.current_snapshot() else {
        return Ok(t.clone());
    };
    if cur.schema_id() == Some(m.current_schema_id()) {
        return Ok(t.clone());
    }
    let id = cur.snapshot_id();
    let mut j = serde_json::to_value(m)?;
    for s in j["snapshots"].as_array_mut().into_iter().flatten() {
        if s["snapshot-id"] == id {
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

#[derive(Debug)]
struct Root(Arc<dyn LakeCatalog>);

/// Tables are found when a statement names them; nothing is listed, so `information_schema` stays off.
#[derive(Debug)]
struct Namespace(Arc<dyn LakeCatalog>, String);

impl CatalogProvider for Root {
    fn schema_names(&self) -> Vec<String> {
        vec![]
    }
    fn schema(&self, name: &str) -> Option<Arc<dyn SchemaProvider>> {
        Some(Arc::new(Namespace(self.0.clone(), name.into())))
    }
}

#[async_trait]
impl SchemaProvider for Namespace {
    fn table_names(&self) -> Vec<String> {
        vec![]
    }
    fn table_exist(&self, _: &str) -> bool {
        true
    }
    async fn table(&self, name: &str) -> DFResult<Option<Arc<dyn TableProvider>>> {
        let ext = |e: anyhow::Error| DataFusionError::External(e.into());
        let ns = NamespaceIdent::from_strs(self.1.split('.')).map_err(|e| ext(e.into()))?;
        let Some(t) = self
            .0
            .find(&TableIdent::new(ns, name.into()))
            .await
            .map_err(ext)?
        else {
            return Ok(None);
        };
        let t = with_current_schema(&t).map_err(ext)?;
        let p = IcebergStaticTableProvider::try_new_from_table(t)
            .await
            .map_err(|e| ext(e.into()))?;
        Ok(Some(Arc::new(p)))
    }
}
