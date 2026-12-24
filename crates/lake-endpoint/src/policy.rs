//! EKOS RFC 0318 §5.1 (P6.17): row filters and column masks at the SQL endpoint.
//!
//! `[endpoint] policies = "<file>"` names the document `lakehouse policies compile` writes from the catalog's approved
//! policies (`ekos_govern::compile`, its tables named as the endpoint serves them). For each role and table the one
//! rule [`ekos_govern::compile::resolve`] decides the row filter and the masks; a table with either is served through
//! [`GuardedTable`], whose scan filters the rows and puts each masked column's mask expression in its place before
//! anything above the scan — a join, an aggregate, a `CASE` — can see the clear value.
//!
//! Deny by default: once a policy file is configured, a labelled column is `null` for a role no grant names it for.
//! Without the setting nothing changes. A file that cannot be read stops the start; a later reload that fails keeps
//! the last good one and says so.

use anyhow::{Context, Result};
use async_trait::async_trait;
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use datafusion::catalog::{SchemaProvider, Session, TableProvider};
use datafusion::common::{DFSchema, ScalarValue};
use datafusion::datasource::TableType;
use datafusion::error::{DataFusionError, Result as DFResult};
use datafusion::execution::session_state::SessionState;
use datafusion::logical_expr::{Expr, TableProviderFilterPushDown, lit};
use datafusion::physical_expr::expressions::{Column, cast};
use datafusion::physical_plan::ExecutionPlan;
use datafusion::physical_plan::filter::FilterExec;
use datafusion::physical_plan::projection::ProjectionExec;
use ekos_govern::compile::{Grant, Rule, resolve};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// The endpoint's policy document: `ekos_govern::compile::Compiled`, tables as `schema.table`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Document {
    #[serde(default)]
    pub labelled: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    pub grants: Vec<Grant>,
}

/// The policies in force, reloaded with the table list.
#[derive(Debug)]
pub struct Policies {
    path: PathBuf,
    now: RwLock<Arc<Document>>,
}

impl Policies {
    pub fn read(path: &Path) -> Result<Policies> {
        let doc = load(path)?;
        Ok(Policies {
            path: path.to_path_buf(),
            now: RwLock::new(Arc::new(doc)),
        })
    }

    /// Read the file again; on failure the last good document stays.
    pub fn reload(&self) {
        match load(&self.path) {
            Ok(d) => {
                if let Ok(mut now) = self.now.write() {
                    *now = Arc::new(d);
                }
            }
            Err(e) => tracing::warn!("policies not reloaded, the last ones stay: {e:#}"),
        }
    }

    pub fn rule(&self, role: &str, schema: &str, table: &str) -> Rule {
        let doc = self.now.read().map(|d| d.clone()).unwrap_or_default();
        let key = format!("{schema}.{table}").to_lowercase();
        resolve(&doc.labelled, &doc.grants, role, &key)
    }
}

fn load(path: &Path) -> Result<Document> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("policies {}", path.display()))?;
    let mut d: Document =
        serde_json::from_str(&text).with_context(|| format!("policies {}", path.display()))?;
    // Names as the endpoint compares them.
    d.labelled = d
        .labelled
        .into_iter()
        .map(|(t, cols)| {
            let cols = cols
                .into_iter()
                .map(|(c, l)| (c.to_lowercase(), l))
                .collect();
            (t.to_lowercase(), cols)
        })
        .collect();
    for g in &mut d.grants {
        for t in &mut g.tables {
            *t = t.to_lowercase();
        }
    }
    Ok(d)
}

/// A role's schema with its tables guarded by the policies.
#[derive(Debug)]
pub struct GuardedNamespace {
    pub inner: Arc<dyn SchemaProvider>,
    pub policies: Arc<Policies>,
    pub role: String,
    pub schema: String,
}

#[async_trait]
impl SchemaProvider for GuardedNamespace {
    fn table_names(&self) -> Vec<String> {
        self.inner.table_names()
    }
    async fn table(&self, name: &str) -> DFResult<Option<Arc<dyn TableProvider>>> {
        let Some(base) = self.inner.table(name).await? else {
            return Ok(None);
        };
        let rule = self.policies.rule(&self.role, &self.schema, name);
        if rule.is_open() {
            return Ok(Some(base));
        }
        tracing::debug!(
            "{}: {}.{name} under {:?}",
            self.role,
            self.schema,
            rule.policies
        );
        Ok(Some(Arc::new(GuardedTable::new(base, rule))))
    }
    fn table_exist(&self, name: &str) -> bool {
        self.inner.table_exist(name)
    }
}

/// The type a masked column has: `hash` and `partial` are text; `null` keeps the column's type.
fn masked_type(kind: &str, original: &DataType) -> DataType {
    match kind {
        "hash" | "partial" => DataType::Utf8,
        _ => original.clone(),
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The mask's expression over the column, as SQL the session plans.
fn mask_sql(kind: &str, column: &str) -> Option<String> {
    let c = quoted(column);
    // A missing value stays missing: `concat` would turn NULL into `***`.
    let masked = match kind {
        "hash" => format!("encode(sha256(CAST({c} AS VARCHAR)), 'hex')"),
        "partial" => format!("concat(substr(CAST({c} AS VARCHAR), 1, 2), '***')"),
        _ => return None,
    };
    Some(format!(
        "CASE WHEN {c} IS NULL THEN CAST(NULL AS VARCHAR) ELSE CAST({masked} AS VARCHAR) END"
    ))
}

/// A table seen through a rule: rows filtered, masked columns replaced, at the scan.
#[derive(Debug)]
pub struct GuardedTable {
    base: Arc<dyn TableProvider>,
    rule: Rule,
    schema: SchemaRef,
}

impl GuardedTable {
    pub fn new(base: Arc<dyn TableProvider>, rule: Rule) -> GuardedTable {
        let fields: Vec<Field> = base
            .schema()
            .fields()
            .iter()
            .map(|f| match mask_of(&rule, f.name()) {
                Some(kind) => Field::new(f.name(), masked_type(kind, f.data_type()), true),
                None => f.as_ref().clone(),
            })
            .collect();
        GuardedTable {
            base,
            rule,
            schema: Arc::new(Schema::new(fields)),
        }
    }
}

fn mask_of<'a>(rule: &'a Rule, column: &str) -> Option<&'a str> {
    rule.masks.get(&column.to_lowercase()).map(String::as_str)
}

#[async_trait]
impl TableProvider for GuardedTable {
    fn schema(&self) -> SchemaRef {
        self.schema.clone()
    }
    fn table_type(&self) -> TableType {
        TableType::View
    }
    fn supports_filters_pushdown(
        &self,
        filters: &[&Expr],
    ) -> DFResult<Vec<TableProviderFilterPushDown>> {
        // A filter written over a masked column must see the mask, not the clear value: none goes below.
        Ok(vec![
            TableProviderFilterPushDown::Unsupported;
            filters.len()
        ])
    }
    async fn scan(
        &self,
        state: &dyn Session,
        projection: Option<&Vec<usize>>,
        _filters: &[Expr],
        _limit: Option<usize>,
    ) -> DFResult<Arc<dyn ExecutionPlan>> {
        let session = state
            .as_any()
            .downcast_ref::<SessionState>()
            .ok_or_else(|| DataFusionError::Internal("a guarded table needs a session".into()))?;
        let base_schema = self.base.schema();
        let df = DFSchema::try_from(base_schema.as_ref().clone())?;
        let mut plan = self.base.scan(state, None, &[], None).await?;
        if let Some(f) = &self.rule.row_filter {
            let e = session.create_logical_expr(f, &df)?;
            plan = Arc::new(FilterExec::try_new(
                session.create_physical_expr(e, &df)?,
                plan,
            )?);
        }
        let mut exprs = Vec::with_capacity(base_schema.fields().len());
        for (i, field) in base_schema.fields().iter().enumerate() {
            let name = field.name().clone();
            let expr = match mask_of(&self.rule, &name) {
                None => Arc::new(Column::new(&name, i)) as _,
                Some(kind) => {
                    let logical = match mask_sql(kind, &name) {
                        Some(sql) => session.create_logical_expr(&sql, &df)?,
                        None => lit(ScalarValue::try_from(field.data_type())?),
                    };
                    // Exactly the type the table declares, whatever the session maps `VARCHAR` to.
                    let declared = self.schema.field(i).data_type().clone();
                    cast(
                        session.create_physical_expr(logical, &df)?,
                        &base_schema,
                        declared,
                    )?
                }
            };
            exprs.push((expr, name));
        }
        plan = Arc::new(ProjectionExec::try_new(exprs, plan)?);
        if let Some(p) = projection {
            let picked: Vec<_> = p
                .iter()
                .map(|&i| {
                    let name = self.schema.field(i).name().clone();
                    (Arc::new(Column::new(&name, i)) as _, name)
                })
                .collect();
            plan = Arc::new(ProjectionExec::try_new(picked, plan)?);
        }
        Ok(plan)
    }
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
