//! A DataFusion session over the catalog's tables, as `iceberg.<namespace>.<table>`.

use crate::catalog::{self, LakeCatalog};
use crate::config::LakeConfig;
use crate::functions;
use anyhow::{Context, Result};
use async_trait::async_trait;
use datafusion::arrow::array::RecordBatch;
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use datafusion::catalog::{
    CatalogProvider, CatalogProviderList, MemTable, MemoryCatalogProvider,
    MemoryCatalogProviderList, MemorySchemaProvider, SchemaProvider, Session, TableProvider,
};
use datafusion::common::Column;
use datafusion::datasource::{TableType, ViewTable, provider_as_source};
use datafusion::error::{DataFusionError, Result as DFResult};
use datafusion::execution::disk_manager::{DiskManagerBuilder, DiskManagerMode};
use datafusion::execution::runtime_env::{RuntimeEnv, RuntimeEnvBuilder};
use datafusion::execution::session_state::SessionStateBuilder;
use datafusion::logical_expr::{LogicalPlanBuilder, Operator, TableProviderFilterPushDown};
use datafusion::physical_plan::ExecutionPlan;
use datafusion::prelude::{DataFrame, Expr, SQLOptions, SessionConfig, SessionContext};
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
            // As Trino. DataFusion's own default is PostgreSQL's: nulls first in a descending order.
            .set_str("datafusion.sql_parser.default_null_ordering", "nulls_last")
            .set_bool("datafusion.sql_parser.map_string_types_to_utf8view", false);
        let rt = runtime(c, c.engine.memory_limit_mb)?;
        let ctx = SessionContext::new_with_config_rt(cfg, rt);
        ctx.register_catalog(CATALOG, Arc::new(Root(catalog.clone())));
        functions::register(&ctx);
        crate::trino::register(&ctx);
        crate::casts::register(&ctx, vec![]);
        Ok(Engine { catalog, ctx })
    }

    /// A session of its own over the same tables: what is registered in it, no other query sees.
    pub(crate) fn apart(&self) -> SessionContext {
        let state = self.ctx.state();
        // The list of catalogs is shared between copies of a state.
        let list = Arc::new(MemoryCatalogProviderList::new());
        for n in state.catalog_list().catalog_names() {
            if let Some(c) = state.catalog_list().catalog(&n) {
                list.register_catalog(n, c);
            }
        }
        let state = SessionStateBuilder::new_from_existing(state).with_catalog_list(list);
        SessionContext::new_with_state(state.build())
    }

    /// [`Engine::query`] with tables of the caller's, as `ekos_given.ekos.<name>`.
    pub async fn query_given(
        &self,
        sql: &str,
        given: Vec<(&str, Arc<dyn TableProvider>)>,
    ) -> Result<DataFrame> {
        let ctx = self.apart();
        let schema = Arc::new(MemorySchemaProvider::new());
        for (n, t) in given {
            schema.register_table(n.into(), t)?;
        }
        let catalog = MemoryCatalogProvider::new();
        catalog.register_schema("ekos", schema)?;
        ctx.register_catalog("ekos_given", Arc::new(catalog));
        Ok(crate::parse::query(&ctx, sql).await?)
    }

    /// [`Engine::query`] with `rows` under the name `given`, which no table of the catalog has.
    pub async fn query_with(&self, sql: &str, rows: RecordBatch) -> Result<DataFrame> {
        // A session of its own: two runs at once must not see each other's rows.
        let ctx = self.apart();
        let given = MemTable::try_new(rows.schema(), vec![vec![rows]])?;
        let schema = Arc::new(MemorySchemaProvider::new());
        schema.register_table("given".into(), Arc::new(given))?;
        let catalog = MemoryCatalogProvider::new();
        catalog.register_schema("ekos", schema)?;
        ctx.register_catalog("ekos_given", Arc::new(catalog));
        Ok(crate::parse::query(&ctx, sql).await?)
    }

    /// Plan one query. Anything that could change a table, a file or a setting is refused on its plan:
    /// DDL, DML, `COPY … TO` (which writes any path the process can), `SET`.
    pub async fn query(&self, sql: &str) -> Result<DataFrame> {
        Ok(crate::parse::query(&self.ctx, sql).await?)
    }
}

/// Memory and spilling for one set of queries.
pub fn runtime(c: &LakeConfig, memory_limit_mb: usize) -> Result<Arc<RuntimeEnv>> {
    let mut rt = RuntimeEnvBuilder::new().with_memory_limit(memory_limit_mb << 20, 1.0);
    if let Some(d) = &c.engine.spill_dir {
        std::fs::create_dir_all(d).with_context(|| format!("{}", d.display()))?;
        rt = rt.with_disk_manager_builder(
            DiskManagerBuilder::default().with_mode(DiskManagerMode::Directories(vec![d.clone()])),
        );
    }
    Ok(rt.build_arc()?)
}

/// What a plan may hold: no DDL, no DML, no `COPY`, no statement.
pub fn queries_only() -> SQLOptions {
    SQLOptions::new()
        .with_allow_ddl(false)
        .with_allow_dml(false)
        .with_allow_statements(false)
}

/// The columns a query gives, as it will give them. A `DataFrame`'s own schema is the one before types are
/// coerced: it says `integer` for `CASE WHEN … THEN 1 ELSE 2.5 END`, whose values are decimals.
pub async fn columns(df: &DataFrame) -> Result<SchemaRef> {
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

/// A namespace's tables, each read from the catalog when a statement names it, for clients of the SQL
/// endpoint: an Iceberg `uuid` is its text. As sixteen bytes it would never equal the text a person
/// compares it with, and DataFusion would not say so.
#[derive(Debug)]
pub struct ClientNamespace(pub Arc<dyn LakeCatalog>, pub String);

#[async_trait]
impl SchemaProvider for ClientNamespace {
    fn table_names(&self) -> Vec<String> {
        vec![]
    }
    fn table_exist(&self, _: &str) -> bool {
        true
    }
    async fn table(&self, name: &str) -> DFResult<Option<Arc<dyn TableProvider>>> {
        let Some(t) = open_table(&self.0, &self.1, name).await? else {
            return Ok(None);
        };
        let uuids: Vec<String> = uuid_columns(&t);
        let p = provider(t).await?;
        if uuids.is_empty() {
            return Ok(Some(p));
        }
        let text = crate::trino::text_of();
        let columns: Vec<Expr> = p
            .schema()
            .fields()
            .iter()
            .map(|f| {
                let c = Expr::Column(Column::from_name(f.name()));
                if uuids.contains(f.name()) {
                    text.call(vec![c]).alias(f.name())
                } else {
                    c
                }
            })
            .collect();
        let plan = LogicalPlanBuilder::scan(name, provider_as_source(p), None)?
            .project(columns)?
            .build()?;
        Ok(Some(Arc::new(ViewTable::new(plan, None))))
    }
}

/// The top-level columns that are Iceberg `uuid`s.
fn uuid_columns(t: &Table) -> Vec<String> {
    use iceberg::spec::{PrimitiveType, Type};
    let s = t.metadata().current_schema();
    s.as_struct()
        .fields()
        .iter()
        .filter(|f| matches!(*f.field_type, Type::Primitive(PrimitiveType::Uuid)))
        .map(|f| f.name.clone())
        .collect()
}

/// A table's columns as [`ClientNamespace`] gives them.
pub fn client_schema(t: &Table) -> Result<SchemaRef> {
    let uuids = uuid_columns(t);
    let s = iceberg::arrow::schema_to_arrow_schema(t.metadata().current_schema())?;
    let fields: Vec<Field> = s
        .fields()
        .iter()
        .map(|f| {
            let f = f.as_ref().clone();
            if uuids.contains(f.name()) {
                f.with_data_type(DataType::Utf8)
            } else {
                f
            }
        })
        .collect();
    Ok(Arc::new(Schema::new(fields)))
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
        match open_table(&self.0, &self.1, name).await? {
            Some(t) => Ok(Some(provider(t).await?)),
            None => Ok(None),
        }
    }
}

fn ext(e: anyhow::Error) -> DataFusionError {
    DataFusionError::External(e.into())
}

async fn open_table(c: &Arc<dyn LakeCatalog>, ns: &str, name: &str) -> DFResult<Option<Table>> {
    let ns = NamespaceIdent::from_strs(ns.split('.')).map_err(|e| ext(e.into()))?;
    let found = c.find(&TableIdent::new(ns, name.into())).await;
    let found = found.map_err(ext)?;
    found
        .map(|t| with_current_schema(&t).map_err(ext))
        .transpose()
}

async fn provider(t: Table) -> DFResult<Arc<dyn TableProvider>> {
    let p = IcebergStaticTableProvider::try_new_from_table(t).await;
    Ok(Arc::new(Scanned(p.map_err(|e| ext(e.into()))?)))
}

/// An Iceberg table whose scan is given only the conditions it reads rightly. iceberg-datafusion 0.11
/// takes `CAST(c AS t) = v` for `c = v`, and `NOT (a AND f(b))` for `NOT a`: the scan then leaves out rows
/// that match, and filtering again after it does not bring them back.
/// Reported and fixed upstream, not released yet: apache/datafusion-iceberg#36 (casts) and #44 (`NOT`), in
/// the crate that moved there after 0.11.0. Drop this wrapper on a release with both.
#[derive(Debug)]
struct Scanned(IcebergStaticTableProvider);

#[async_trait]
impl TableProvider for Scanned {
    fn schema(&self) -> SchemaRef {
        self.0.schema()
    }
    fn table_type(&self) -> TableType {
        self.0.table_type()
    }
    async fn scan(
        &self,
        state: &dyn Session,
        projection: Option<&Vec<usize>>,
        filters: &[Expr],
        limit: Option<usize>,
    ) -> DFResult<Arc<dyn ExecutionPlan>> {
        let sound: Vec<Expr> = filters
            .iter()
            .filter(|f| read_rightly(f))
            .cloned()
            .collect();
        self.0.scan(state, projection, &sound, limit).await
    }
    fn supports_filters_pushdown(
        &self,
        filters: &[&Expr],
    ) -> DFResult<Vec<TableProviderFilterPushDown>> {
        Ok(vec![TableProviderFilterPushDown::Inexact; filters.len()])
    }
}

/// Columns compared with literals, joined by `AND` and `OR`; nothing else is sure.
fn read_rightly(e: &Expr) -> bool {
    let plain = |e: &Expr| matches!(e, Expr::Column(_) | Expr::Literal(..));
    match e {
        Expr::BinaryExpr(b) if matches!(b.op, Operator::And | Operator::Or) => {
            read_rightly(&b.left) && read_rightly(&b.right)
        }
        Expr::BinaryExpr(b) => plain(&b.left) && plain(&b.right),
        Expr::Not(e) | Expr::IsNull(e) | Expr::IsNotNull(e) => matches!(**e, Expr::Column(_)),
        Expr::InList(l) => plain(&l.expr) && l.list.iter().all(plain),
        Expr::Like(l) => plain(&l.expr) && plain(&l.pattern),
        Expr::Column(_) => true,
        _ => false,
    }
}
