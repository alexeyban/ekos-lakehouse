//! The catalog a client sees: its role's schemas, `pg_catalog` and `information_schema`.

use crate::access::Role;
use crate::listing::{Listing, Snapshot};
use arrow_pg::datatypes::into_pg_type;
use async_trait::async_trait;
use datafusion::arrow::array::{
    ArrayRef, BooleanArray, Float64Array, Int16Array, Int32Array, RecordBatch, StringArray,
};
use datafusion::arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use datafusion::catalog::{CatalogProvider, MemTable, SchemaProvider, TableProvider};
use datafusion::datasource::{TableType, ViewTable, provider_as_source};
use datafusion::error::{DataFusionError, Result};
use datafusion::logical_expr::LogicalPlanBuilder;
use datafusion::prelude::{col, lit};
use datafusion_pg_catalog::pg_catalog::catalog_info::CatalogInfo;
use ekos_lakehouse_engine::catalog::LakeCatalog;
use ekos_lakehouse_engine::session::{CATALOG, ClientNamespace};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

const PG: &str = "pg_catalog";
const INFO: &str = "information_schema";
const PG_OID: i32 = 11;
const INFO_OID: i32 = 13_000;

/// What one role may list.
#[derive(Debug, Clone)]
pub struct Seen {
    pub role: Arc<Role>,
    pub listing: Arc<Listing>,
}

impl Seen {
    fn now(&self) -> Snapshot {
        self.listing.seen_by(&self.role.schemas)
    }
}

/// What the library's own `pg_catalog` tables (`pg_tables`, `pg_database`) are made from.
#[async_trait]
impl CatalogInfo for Seen {
    async fn catalog_names(&self) -> Result<Vec<String>, DataFusionError> {
        Ok(vec![CATALOG.into()])
    }
    async fn schema_names(&self, _: &str) -> Result<Option<Vec<String>>, DataFusionError> {
        Ok(Some(self.now().into_keys().collect()))
    }
    async fn table_names(&self, _: &str, s: &str) -> Result<Option<Vec<String>>, DataFusionError> {
        Ok(self
            .now()
            .get(s)
            .map(|s| s.tables.keys().cloned().collect()))
    }
    async fn table_schema(
        &self,
        _: &str,
        s: &str,
        t: &str,
    ) -> Result<Option<SchemaRef>, DataFusionError> {
        let now = self.now();
        let t = now.get(s).and_then(|s| s.tables.get(t));
        Ok(t.map(|t| t.columns.clone()))
    }
    async fn table_type(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<Option<TableType>, DataFusionError> {
        Ok(Some(TableType::Base))
    }
}

#[derive(Debug)]
pub struct Catalogue {
    pub seen: Seen,
    /// EKOS RFC 0318 §5.1: when set, every table of the role's schemas goes through its rule.
    pub policies: Option<Arc<crate::policy::Policies>>,
    pub lake: Arc<dyn LakeCatalog>,
    /// The library's `pg_catalog`, which it registers itself.
    pub pg: OnceLock<Arc<dyn SchemaProvider>>,
}

impl CatalogProvider for Catalogue {
    fn schema_names(&self) -> Vec<String> {
        self.seen.now().into_keys().collect()
    }
    fn schema(&self, name: &str) -> Option<Arc<dyn SchemaProvider>> {
        match name {
            PG => self.pg.get().map(|rest| {
                Arc::new(System {
                    seen: self.seen.clone(),
                    rest: Some(rest.clone()),
                }) as Arc<dyn SchemaProvider>
            }),
            INFO => Some(Arc::new(System {
                seen: self.seen.clone(),
                rest: None,
            })),
            // Asked here and not of the listing: a table made a moment ago can be read at once.
            n if self.seen.role.schemas.allow(n) => {
                let inner: Arc<dyn SchemaProvider> =
                    Arc::new(ClientNamespace(self.lake.clone(), n.into()));
                Some(match &self.policies {
                    Some(p) => Arc::new(crate::policy::GuardedNamespace {
                        inner,
                        policies: p.clone(),
                        role: self.seen.role.name.clone(),
                        schema: n.to_string(),
                    }),
                    None => inner,
                })
            }
            _ => None,
        }
    }
    fn register_schema(
        &self,
        name: &str,
        schema: Arc<dyn SchemaProvider>,
    ) -> Result<Option<Arc<dyn SchemaProvider>>> {
        if name == PG && self.pg.set(schema).is_ok() {
            return Ok(None);
        }
        Err(DataFusionError::Plan("the catalog is read-only".into()))
    }
}

/// `pg_catalog` (with the library's tables behind these) or `information_schema`.
#[derive(Debug)]
struct System {
    seen: Seen,
    rest: Option<Arc<dyn SchemaProvider>>,
}

#[async_trait]
impl SchemaProvider for System {
    fn table_names(&self) -> Vec<String> {
        vec![]
    }
    fn table_exist(&self, _: &str) -> bool {
        true
    }
    async fn table(&self, name: &str) -> Result<Option<Arc<dyn TableProvider>>> {
        let now = || self.seen.now();
        let batch = match (&self.rest, name) {
            (Some(_), "pg_namespace") => pg_namespace(&now())?,
            (Some(rest), "pg_class") => {
                let Some(like) = rest.table(name).await? else {
                    return Ok(None);
                };
                // Two columns the library leaves out.
                let list =
                    |n| Field::new_list(n, Field::new_list_field(DataType::Utf8, true), true);
                let mut fields = like.schema().fields().to_vec();
                fields.extend([list("relacl"), list("reloptions")].map(Arc::new));
                pg_class(&now(), &Arc::new(Schema::new(fields)))?
            }
            (Some(rest), "pg_attribute") => {
                let Some(like) = rest.table(name).await? else {
                    return Ok(None);
                };
                pg_attribute(&now(), &like.schema())?
            }
            (Some(_), "pg_settings") => pg_settings()?,
            (Some(rest), "pg_database") => return database(rest).await,
            (Some(rest), _) => return rest.table(name).await,
            (None, "schemata") => info_schemata(&now())?,
            (None, "tables") => info_tables(&now())?,
            (None, "columns") => info_columns(&now())?,
            (None, "views") => texts(&["table_catalog", "table_schema", "table_name"], vec![])?,
            (None, "table_constraints" | "key_column_usage" | "referential_constraints") => texts(
                &[
                    "constraint_catalog",
                    "constraint_schema",
                    "constraint_name",
                    "table_catalog",
                    "table_schema",
                    "table_name",
                    "column_name",
                    "constraint_type",
                ],
                vec![],
            )?,
            _ => return Ok(None),
        };
        let t = MemTable::try_new(batch.schema(), vec![vec![batch]])?;
        Ok(Some(Arc::new(t)))
    }
}

/// A batch of the shape `like`: the columns given, and for the others what PostgreSQL has for a plain
/// table (0, false, empty; null where it may be).
fn shaped(
    like: &SchemaRef,
    rows: usize,
    mut given: BTreeMap<&str, ArrayRef>,
) -> Result<RecordBatch> {
    let columns: Vec<ArrayRef> = like
        .fields()
        .iter()
        .map(|f| {
            if let Some(a) = given.remove(f.name().as_str()) {
                return Ok(a);
            }
            if f.is_nullable() {
                return Ok(datafusion::arrow::array::new_null_array(
                    f.data_type(),
                    rows,
                ));
            }
            Ok(match f.data_type() {
                DataType::Int16 => Arc::new(Int16Array::from(vec![0; rows])) as ArrayRef,
                DataType::Int32 => Arc::new(Int32Array::from(vec![0; rows])),
                DataType::Float64 => Arc::new(Float64Array::from(vec![-1.0; rows])),
                DataType::Boolean => Arc::new(BooleanArray::from(vec![false; rows])),
                DataType::Utf8 => Arc::new(StringArray::from(vec![""; rows])),
                t => {
                    return Err(DataFusionError::Internal(format!(
                        "no plain value for the catalog column {} of type {t}",
                        f.name()
                    )));
                }
            })
        })
        .collect::<Result<_>>()?;
    Ok(RecordBatch::try_new(like.clone(), columns)?)
}

fn ints(v: Vec<i32>) -> ArrayRef {
    Arc::new(Int32Array::from(v))
}
fn strings<S: AsRef<str>>(v: Vec<S>) -> ArrayRef {
    Arc::new(StringArray::from_iter_values(v))
}

/// The one database there is to connect to: the library adds a `postgres`.
async fn database(rest: &Arc<dyn SchemaProvider>) -> Result<Option<Arc<dyn TableProvider>>> {
    let Some(all) = rest.table("pg_database").await? else {
        return Ok(None);
    };
    let plan = LogicalPlanBuilder::scan("pg_database", provider_as_source(all), None)?
        .filter(col("datname").eq(lit(CATALOG)))?
        .build()?;
    Ok(Some(Arc::new(ViewTable::new(plan, None))))
}

fn pg_settings() -> Result<RecordBatch> {
    let rows = [
        ("max_index_keys", "32"),
        ("server_version_num", "160006"),
        ("standard_conforming_strings", "on"),
        ("TimeZone", "UTC"),
        ("server_encoding", "UTF8"),
        ("default_transaction_read_only", "on"),
    ];
    let columns = [
        "name",
        "setting",
        "unit",
        "category",
        "short_desc",
        "context",
        "vartype",
        "source",
        "min_val",
        "max_val",
        "boot_val",
        "reset_val",
    ];
    let row = |(n, v): (&str, &str)| {
        let mut r = vec![None; columns.len()];
        r[0] = s(n);
        r[1] = s(v);
        r
    };
    texts(&columns, rows.into_iter().map(row).collect())
}

fn pg_namespace(now: &Snapshot) -> Result<RecordBatch> {
    let like = Arc::new(Schema::new(vec![
        Field::new("oid", DataType::Int32, false),
        Field::new("nspname", DataType::Utf8, false),
        Field::new("nspowner", DataType::Int32, false),
        Field::new("nspacl", DataType::Utf8, true),
    ]));
    let mut all = vec![(PG_OID, PG), (INFO_OID, INFO)];
    all.extend(now.iter().map(|(n, s)| (s.oid, n.as_str())));
    let given = BTreeMap::from([
        ("oid", ints(all.iter().map(|(o, _)| *o).collect())),
        ("nspname", strings(all.iter().map(|(_, n)| *n).collect())),
        ("nspowner", ints(vec![10; all.len()])),
    ]);
    shaped(&like, all.len(), given)
}

fn pg_class(now: &Snapshot, like: &SchemaRef) -> Result<RecordBatch> {
    let t: Vec<_> = now
        .values()
        .flat_map(|s| s.tables.iter().map(move |(n, t)| (s.oid, n, t)))
        .collect();
    let n = t.len();
    let given = BTreeMap::from([
        ("oid", ints(t.iter().map(|(_, _, t)| t.oid).collect())),
        ("relname", strings(t.iter().map(|(_, n, _)| *n).collect())),
        ("relnamespace", ints(t.iter().map(|(s, _, _)| *s).collect())),
        ("relowner", ints(vec![10; n])),
        ("relam", ints(vec![2; n])),
        ("relpersistence", strings(vec!["p"; n])),
        ("relkind", strings(vec!["r"; n])),
        (
            "relnatts",
            Arc::new(Int16Array::from_iter_values(
                t.iter().map(|(_, _, t)| t.columns.fields().len() as i16),
            )) as ArrayRef,
        ),
        (
            "relispopulated",
            Arc::new(BooleanArray::from(vec![true; n])),
        ),
        ("relreplident", strings(vec!["d"; n])),
    ]);
    shaped(like, n, given)
}

/// PostgreSQL's number, length and modifier for a column's type.
fn typed(t: &DataType) -> (i32, i16, i32) {
    let oid = into_pg_type(t).map_or(25, |t| t.oid()) as i32;
    let len = match oid {
        16 => 1,
        21 => 2,
        23 | 700 | 1082 => 4,
        20 | 701 | 1083 | 1114 | 1184 => 8,
        _ => -1,
    };
    let modifier = match t {
        DataType::Decimal128(p, s) => ((i32::from(*p) << 16) | i32::from(*s as u8)) + 4,
        _ => -1,
    };
    (oid, len, modifier)
}

fn pg_attribute(now: &Snapshot, like: &SchemaRef) -> Result<RecordBatch> {
    let (mut rel, mut name, mut nums, mut nulls) = (vec![], vec![], vec![], vec![]);
    let (mut types, mut lens, mut mods, mut dims) = (vec![], vec![], vec![], vec![]);
    for t in now.values().flat_map(|s| s.tables.values()) {
        for (i, f) in t.columns.fields().iter().enumerate() {
            let (oid, len, modifier) = typed(f.data_type());
            rel.push(t.oid);
            name.push(f.name());
            nums.push(i as i16 + 1);
            nulls.push(!f.is_nullable());
            types.push(oid);
            lens.push(len);
            mods.push(modifier);
            dims.push(i32::from(matches!(f.data_type(), DataType::List(_))));
        }
    }
    let n = rel.len();
    let given = BTreeMap::from([
        ("attrelid", ints(rel)),
        ("attname", strings(name)),
        ("attnum", Arc::new(Int16Array::from(nums)) as ArrayRef),
        ("attnotnull", Arc::new(BooleanArray::from(nulls))),
        ("atttypid", ints(types)),
        ("attlen", Arc::new(Int16Array::from(lens))),
        ("atttypmod", ints(mods)),
        ("attndims", ints(dims)),
        ("attstattarget", ints(vec![-1; n])),
        ("attcacheoff", ints(vec![-1; n])),
        ("attislocal", Arc::new(BooleanArray::from(vec![true; n]))),
    ]);
    shaped(like, n, given)
}

fn texts(names: &[&str], rows: Vec<Vec<Option<String>>>) -> Result<RecordBatch> {
    let fields: Vec<Field> = names
        .iter()
        .map(|n| Field::new(*n, DataType::Utf8, true))
        .collect();
    let columns: Vec<ArrayRef> = (0..names.len())
        .map(|i| {
            let it = rows.iter().map(|r| r[i].clone());
            Arc::new(StringArray::from_iter(it)) as ArrayRef
        })
        .collect();
    Ok(RecordBatch::try_new(
        Arc::new(Schema::new(fields)),
        columns,
    )?)
}

fn s(v: &str) -> Option<String> {
    Some(v.into())
}

fn info_schemata(now: &Snapshot) -> Result<RecordBatch> {
    let names = now.keys().map(String::as_str).chain([PG, INFO]);
    texts(
        &["catalog_name", "schema_name", "schema_owner"],
        names.map(|n| vec![s(CATALOG), s(n), s("ekos")]).collect(),
    )
}

fn info_tables(now: &Snapshot) -> Result<RecordBatch> {
    texts(
        &[
            "table_catalog",
            "table_schema",
            "table_name",
            "table_type",
            "is_insertable_into",
        ],
        now.iter()
            .flat_map(|(ns, t)| t.tables.keys().map(move |t| (ns, t)))
            .map(|(ns, t)| vec![s(CATALOG), s(ns), s(t), s("BASE TABLE"), s("NO")])
            .collect(),
    )
}

/// A type's name as `information_schema` spells it.
fn sql_name(t: &DataType) -> &'static str {
    match t {
        DataType::Boolean => "boolean",
        DataType::Int8 | DataType::Int16 => "smallint",
        DataType::Int32 => "integer",
        DataType::Int64 => "bigint",
        DataType::Float32 => "real",
        DataType::Float64 => "double precision",
        DataType::Decimal128(..) => "numeric",
        DataType::Date32 => "date",
        DataType::Time64(_) => "time without time zone",
        DataType::Timestamp(_, None) => "timestamp without time zone",
        DataType::Timestamp(_, Some(_)) => "timestamp with time zone",
        DataType::Binary | DataType::LargeBinary | DataType::FixedSizeBinary(_) => "bytea",
        DataType::List(_) | DataType::LargeList(_) => "ARRAY",
        DataType::Struct(_) | DataType::Map(..) => "USER-DEFINED",
        _ => "text",
    }
}

fn info_columns(now: &Snapshot) -> Result<RecordBatch> {
    let text = texts(
        &[
            "table_catalog",
            "table_schema",
            "table_name",
            "column_name",
            "column_default",
            "is_nullable",
            "data_type",
            "udt_name",
        ],
        now.iter()
            .flat_map(|(ns, t)| t.tables.iter().map(move |(n, t)| (ns, n, t)))
            .flat_map(|(ns, n, t)| t.columns.fields().iter().map(move |f| (ns, n, f)))
            .map(|(ns, n, f)| {
                let t = f.data_type();
                let udt = into_pg_type(t).map_or("text".into(), |t| t.name().to_string());
                vec![
                    s(CATALOG),
                    s(ns),
                    s(n),
                    s(f.name()),
                    None,
                    s(if f.is_nullable() { "YES" } else { "NO" }),
                    s(sql_name(t)),
                    Some(udt),
                ]
            })
            .collect(),
    )?;
    // The numbers beside them.
    let (mut at, mut precision, mut scale) = (vec![], vec![], vec![]);
    for t in now.values().flat_map(|s| s.tables.values()) {
        for (i, f) in t.columns.fields().iter().enumerate() {
            at.push(i as i32 + 1);
            let (p, s) = match f.data_type() {
                DataType::Decimal128(p, s) => (Some(i32::from(*p)), Some(i32::from(*s))),
                DataType::Int16 => (Some(16), Some(0)),
                DataType::Int32 => (Some(32), Some(0)),
                DataType::Int64 => (Some(64), Some(0)),
                _ => (None, None),
            };
            precision.push(p);
            scale.push(s);
        }
    }
    let mut fields = text.schema().fields().to_vec();
    let mut columns = text.columns().to_vec();
    let none = vec![None::<i32>; at.len()];
    for (name, v) in [
        ("ordinal_position", at.into_iter().map(Some).collect()),
        ("numeric_precision", precision),
        ("numeric_scale", scale),
        ("character_maximum_length", none.clone()),
        ("datetime_precision", none),
    ] {
        fields.push(Arc::new(Field::new(name, DataType::Int32, true)));
        columns.push(Arc::new(Int32Array::from(v)));
    }
    Ok(RecordBatch::try_new(
        Arc::new(Schema::new(fields)),
        columns,
    )?)
}
