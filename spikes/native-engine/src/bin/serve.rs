//! RFC 0311 probe: the Iceberg catalog over the PostgreSQL wire protocol.
//! serve <port> <namespace>...   — no sign-in, loopback only, a probe.

use anyhow::Result;
use async_trait::async_trait;
use datafusion::catalog::CatalogProvider;
use datafusion::catalog::{MemoryCatalogProvider, SchemaProvider, TableProvider};
use datafusion::error::{DataFusionError, Result as DFResult};
use datafusion_postgres::{ServerOptions, datafusion_pg_catalog::setup_pg_catalog, serve};
use iceberg::{Catalog, NamespaceIdent, TableIdent};
use iceberg_datafusion::IcebergStaticTableProvider;
use native_engine_spike::catalogs::Rest;
use native_engine_spike::data::with_current_schema;
use native_engine_spike::engine::session;
use std::sync::Arc;

#[derive(Debug)]
struct Listed(Arc<dyn Catalog>, NamespaceIdent, Vec<String>);

#[async_trait]
impl SchemaProvider for Listed {
    fn table_names(&self) -> Vec<String> {
        self.2.clone()
    }
    fn table_exist(&self, n: &str) -> bool {
        self.2.iter().any(|t| t == n)
    }
    async fn table(&self, n: &str) -> DFResult<Option<Arc<dyn TableProvider>>> {
        if !self.table_exist(n) {
            return Ok(None);
        }
        let ext = |e: anyhow::Error| DataFusionError::External(e.into());
        let t = self
            .0
            .load_table(&TableIdent::new(self.1.clone(), n.into()))
            .await
            .map_err(|e| ext(e.into()))?;
        let t = with_current_schema(&t).map_err(ext)?;
        Ok(Some(Arc::new(
            IcebergStaticTableProvider::try_new_from_table(t)
                .await
                .map_err(|e| ext(e.into()))?,
        )))
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let rest = Rest::open().await?;
    let ctx = session(rest.catalog.clone(), true)?;
    // Clients look in the session's default catalog.
    let cat = MemoryCatalogProvider::new();
    for ns in &a[2..] {
        let id = NamespaceIdent::new(ns.clone());
        let names = rest
            .catalog
            .list_tables(&id)
            .await?
            .into_iter()
            .map(|t| t.name().to_string())
            .collect();
        cat.register_schema(ns, Arc::new(Listed(rest.catalog.clone(), id, names)))?;
    }
    ctx.register_catalog("datafusion", Arc::new(cat));
    setup_pg_catalog(
        &ctx,
        "datafusion",
        datafusion_postgres::datafusion_pg_catalog::pg_catalog::context::EmptyContextProvider,
    )
    .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    // SQLAlchemy (Superset) reads a PostgreSQL version out of `version()` before anything else.
    use datafusion::arrow::datatypes::DataType;
    use datafusion::logical_expr::{ColumnarValue, Volatility, create_udf};
    use datafusion::scalar::ScalarValue;
    ctx.register_udf(create_udf(
        "version",
        vec![],
        DataType::Utf8,
        Volatility::Stable,
        Arc::new(|_| {
            Ok(ColumnarValue::Scalar(ScalarValue::Utf8(Some(
                "PostgreSQL 16.6 (EKOS native engine, DataFusion 54.2)".into(),
            ))))
        }),
    ));
    let opts = ServerOptions::new()
        .with_host("127.0.0.1".into())
        .with_port(a[1].parse()?);
    serve(Arc::new(ctx), &opts).await?;
    Ok(())
}
