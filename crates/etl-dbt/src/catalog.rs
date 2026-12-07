//! What a transformation's tables are in the lakehouse: a silver model of a lakehouse source,
//! the gold model another transformation of the package writes, or unknown (RFC 0204).

use ekos_lakehouse_bronze::plan::{Plan, TablePlan};
use ekos_lakehouse_etl_expr::KType;
use ekos_lakehouse_etl_rel::{Catalog, Connection, Field, TableRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A table as the package names it: (database, schema, table), lower-cased.
pub type TableKey = (String, String, String);

/// What a table resolves to.
#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    /// A silver model of the plan: its dbt name and fields.
    Silver {
        model: String,
        fields: Vec<Field>,
    },
    /// A gold model this package writes.
    Gold {
        model: String,
        fields: Vec<Field>,
    },
    Unknown(String),
}

/// The Kettle type of an Iceberg column type in Trino's spelling.
pub fn ktype_of_iceberg(t: &str) -> KType {
    let t = t.trim().to_ascii_lowercase();
    if t.starts_with("varchar") || t.starts_with("char") || t == "uuid" || t == "json" {
        KType::String
    } else if matches!(t.as_str(), "bigint" | "integer" | "smallint" | "tinyint") {
        KType::Integer
    } else if matches!(t.as_str(), "double" | "real") {
        KType::Number
    } else if t.starts_with("decimal") {
        KType::BigNumber
    } else if t.starts_with("timestamp") {
        KType::Timestamp
    } else if t == "date" {
        KType::Date
    } else if t == "boolean" {
        KType::Boolean
    } else if t == "varbinary" {
        KType::Binary
    } else {
        KType::Unknown
    }
}

/// The label of the project's own source.
pub const OWN: &str = "the project's source";

/// How a connection is bound to a lakehouse source (EKOS RFC 0280 §2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMatch {
    /// The Kettle or Talend connection's name, case ignored.
    Name(String),
    /// Any connection to this engine (bronze's name: `postgres`, `mysql`, …) and, when given,
    /// this database, case ignored.
    Engine {
        engine: String,
        database: Option<String>,
    },
}

/// A lakehouse source a connection resolves to: its plan (lock file).
#[derive(Debug, Clone)]
pub struct Binding<'a> {
    /// How the source is named in messages: the project's own, or the configured entry.
    pub label: String,
    pub matches: ConnectionMatch,
    pub plan: &'a Plan,
}

/// Every lakehouse source a translation may read (EKOS RFC 0280 §2).
#[derive(Debug, Clone, Default)]
pub struct SourceMap<'a> {
    pub bindings: Vec<Binding<'a>>,
}

/// A source owned by the translator's settings: a connection bound to another lakehouse
/// project's plan (`[[extensions.lakehouse.etl-sources]]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraSource {
    pub label: String,
    pub matches: ConnectionMatch,
    pub plan: Plan,
}

impl<'a> SourceMap<'a> {
    /// The project's own source: any connection to the plan's engine (and `source-database`,
    /// when set). A PostgreSQL project resolves as before RFC 0280.
    pub fn from_plan(plan: &'a Plan, source_database: Option<&str>) -> Self {
        Self {
            bindings: vec![Binding {
                label: OWN.into(),
                matches: ConnectionMatch::Engine {
                    engine: plan.settings.source_engine.as_str().to_string(),
                    database: source_database.map(str::to_string),
                },
                plan,
            }],
        }
    }

    /// The configured sources first (a name binding wins), then the project's own.
    pub fn with_extras(
        extras: &'a [ExtraSource],
        plan: &'a Plan,
        source_database: Option<&str>,
    ) -> Self {
        let mut m = Self {
            bindings: extras
                .iter()
                .map(|e| Binding {
                    label: e.label.clone(),
                    matches: e.matches.clone(),
                    plan: &e.plan,
                })
                .collect(),
        };
        m.bindings
            .extend(Self::from_plan(plan, source_database).bindings);
        m
    }

    /// Silver model names two sources would both produce: `(model, first source, second)`.
    pub fn collisions(&self) -> Vec<(String, String, String)> {
        let mut seen: BTreeMap<String, &str> = BTreeMap::new();
        let mut out = Vec::new();
        for b in &self.bindings {
            let mut own = std::collections::BTreeSet::new();
            for t in &b.plan.tables {
                let m = ekos_lakehouse_silver::model_name(t);
                if !own.insert(m.clone()) {
                    continue;
                }
                match seen.get(&m) {
                    Some(first) if *first != b.label => {
                        out.push((m, first.to_string(), b.label.clone()))
                    }
                    Some(_) => {}
                    None => {
                        seen.insert(m, &b.label);
                    }
                }
            }
        }
        out
    }

    /// The source a connection reads: the first name binding, else the only engine binding.
    pub fn binding_for(&self, c: &Connection) -> Result<&Binding<'a>, String> {
        let engine = c.engine();
        if let Some(b) = self.bindings.iter().find(
            |b| matches!(&b.matches, ConnectionMatch::Name(n) if n.eq_ignore_ascii_case(&c.name)),
        ) {
            let landed = b.plan.settings.source_engine.as_str();
            if engine.lakehouse() != Some(landed) {
                return Err(format!(
                    "connection `{}` is {}, but `{}` is landed from {landed}",
                    c.name,
                    engine.label(),
                    b.label
                ));
            }
            return Ok(b);
        }
        let by_engine: Vec<&Binding> = self
            .bindings
            .iter()
            .filter(|b| match &b.matches {
                ConnectionMatch::Engine {
                    engine: e,
                    database,
                } => {
                    engine.lakehouse() == Some(e.as_str())
                        && match (database, &c.database) {
                            (Some(want), Some(db)) => want.eq_ignore_ascii_case(db),
                            (Some(_), None) => false,
                            (None, _) => true,
                        }
                }
                ConnectionMatch::Name(_) => false,
            })
            .collect();
        match by_engine.as_slice() {
            [one] => Ok(one),
            [] => Err(format!(
                "connection `{}` ({} {}) is not mapped to a lakehouse source",
                c.name,
                engine.label(),
                c.database.as_deref().unwrap_or("?")
            )),
            many => Err(format!(
                "connection `{}` matches more than one lakehouse source ({}); bind it by name",
                c.name,
                many.iter()
                    .map(|b| b.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }
}

/// The question a refused source read asks the reviewer, or `None` when the refusal is not about
/// where the data is.
pub fn source_question(reason: &str) -> Option<String> {
    if reason.contains("is not mapped to a lakehouse source")
        || reason.contains("more than one lakehouse source")
        || reason.contains("is landed from")
    {
        Some(format!(
            "{reason} — which lakehouse source holds this connection? Bind it in \
             `[[extensions.lakehouse.etl-sources]]`"
        ))
    } else if reason.contains("not the lakehouse source")
        || reason.contains("not a table of the lakehouse plan")
    {
        Some(format!("{reason} — which lakehouse table holds this data?"))
    } else {
        None
    }
}

/// The one question a source that compares text without case raises (EKOS RFC 0280 §3).
pub fn collation_question(c: &Connection) -> String {
    format!(
        "connection `{}` ({}): is its collation case-sensitive? If not, text keys that differ only \
         in case match there and not in the lakehouse",
        c.name,
        c.engine().label()
    )
}

/// Resolves tables against the lakehouse sources and the package's own outputs.
#[derive(Debug, Clone)]
pub struct Resolver<'a> {
    pub sources: SourceMap<'a>,
    /// Tables the package writes: key → (gold model, fields).
    pub written: BTreeMap<TableKey, (String, Vec<Field>)>,
}

/// The key a table is known by in the package.
pub fn key(t: &TableRef) -> TableKey {
    let db = t
        .connection
        .as_ref()
        .and_then(|c| c.database.clone())
        .unwrap_or_default()
        .to_lowercase();
    let schema = t
        .schema
        .clone()
        .unwrap_or_else(|| "public".into())
        .to_lowercase();
    (db, schema, t.table.to_lowercase())
}

impl Resolver<'_> {
    /// Whether `c` reads a lakehouse source.
    pub fn is_source(&self, c: Option<&Connection>) -> bool {
        c.is_some_and(|c| self.sources.binding_for(c).is_ok())
    }

    fn plan_table<'p>(plan: &'p Plan, t: &TableRef) -> Option<&'p TablePlan> {
        let schema = t.schema.clone().unwrap_or_else(|| "public".into());
        plan.tables.iter().find(|p| {
            p.schema.eq_ignore_ascii_case(&schema) && p.table.eq_ignore_ascii_case(&t.table)
        })
    }

    pub fn resolve(&self, t: &TableRef) -> Resolution {
        if let Some((model, fields)) = self.written.get(&key(t)) {
            return Resolution::Gold {
                model: model.clone(),
                fields: fields.clone(),
            };
        }
        let Some(conn) = t.connection.as_ref() else {
            return Resolution::Unknown(format!(
                "`{}` is read through no connection, which is not the lakehouse source",
                t.table
            ));
        };
        let binding = match self.sources.binding_for(conn) {
            Ok(b) => b,
            Err(why) => return Resolution::Unknown(why),
        };
        match Self::plan_table(binding.plan, t) {
            Some(p) => Resolution::Silver {
                model: ekos_lakehouse_silver::model_name(p),
                fields: p
                    .columns
                    .iter()
                    .filter(|m| !m.iceberg_type.is_empty())
                    .map(|m| Field::new(&m.column, ktype_of_iceberg(&m.iceberg_type)))
                    .collect(),
            },
            None => Resolution::Unknown(format!(
                "`{}.{}` is not a table of the lakehouse plan{} (refused, or not in the configured schemas)",
                t.schema.as_deref().unwrap_or("public"),
                t.table,
                if binding.label == OWN {
                    String::new()
                } else {
                    format!(" of `{}`", binding.label)
                }
            )),
        }
    }
}

impl Catalog for Resolver<'_> {
    fn columns(&self, table: &TableRef) -> Option<Vec<Field>> {
        match self.resolve(table) {
            Resolution::Silver { fields, .. } | Resolution::Gold { fields, .. } => Some(fields),
            Resolution::Unknown(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_lakehouse_bronze::plan::{PlanSettings, plan};
    use ekos_lakehouse_bronze::{SourceColumn, SourceEngine, SourceTable, TypeKind};

    fn source(engine: &str, tables: &[(&str, &str)]) -> Plan {
        let tables: Vec<SourceTable> = tables
            .iter()
            .map(|(schema, name)| SourceTable {
                schema: schema.to_string(),
                oid: 0,
                name: name.to_string(),
                primary_key: vec!["id".into()],
                columns: vec![SourceColumn {
                    name: "id".into(),
                    pg_type: "bigint".into(),
                    kind: TypeKind::Base,
                    not_null: true,
                    trino_type: Some("bigint".into()),
                    numeric_used: None,
                    comment: None,
                    enum_labels: vec![],
                    pii_candidate: None,
                    infinite_values: None,
                    attnum: 1,
                    has_default: false,
                }],
                row_estimate: 10,
                update_triggers: vec![],
                foreign_keys: vec![],
                comment: None,
            })
            .collect();
        let mut p = plan(&tables, &PlanSettings::default());
        p.settings.source_engine = SourceEngine::new(engine).unwrap();
        p
    }

    fn conn(name: &str, db_type: &str, db: Option<&str>) -> Connection {
        Connection {
            name: name.into(),
            db_type: db_type.into(),
            database: db.map(str::to_string),
            ..Connection::default()
        }
    }

    fn table(c: &Connection, schema: &str, t: &str) -> TableRef {
        TableRef {
            connection: Some(c.clone()),
            schema: Some(schema.into()),
            table: t.into(),
        }
    }

    fn resolver<'a>(m: SourceMap<'a>) -> Resolver<'a> {
        Resolver {
            sources: m,
            written: BTreeMap::new(),
        }
    }

    #[test]
    fn a_postgres_project_resolves_as_before() {
        let p = source("postgres", &[("public", "orders")]);
        let r = resolver(SourceMap::from_plan(&p, Some("shop")));
        let pg = conn("src", "POSTGRESQL", Some("shop"));
        assert!(matches!(
            r.resolve(&table(&pg, "public", "orders")),
            Resolution::Silver { .. }
        ));
        let other_db = conn("src", "POSTGRESQL", Some("crm"));
        assert!(matches!(
            r.resolve(&table(&other_db, "public", "orders")),
            Resolution::Unknown(_)
        ));
        let missing = r.resolve(&table(&pg, "public", "nope"));
        assert_eq!(
            missing,
            Resolution::Unknown(
                "`public.nope` is not a table of the lakehouse plan (refused, or not in the configured schemas)".into()
            )
        );
        let my = conn("ORI", "MYSQL", Some("${ORI_DBNAME}"));
        assert_eq!(
            r.resolve(&table(&my, "public", "orders")),
            Resolution::Unknown(
                "connection `ORI` (MySQL ${ORI_DBNAME}) is not mapped to a lakehouse source".into()
            )
        );
    }

    #[test]
    fn an_oracle_project_resolves_its_oracle_connections() {
        let p = source("oracle", &[("compiere", "c_order")]);
        let r = resolver(SourceMap::from_plan(&p, None));
        let ora = conn("compiere", "ORACLE", Some("XE"));
        assert!(matches!(
            r.resolve(&table(&ora, "compiere", "c_order")),
            Resolution::Silver { .. }
        ));
    }

    #[test]
    fn a_name_binding_beats_an_engine_binding() {
        let own = source("mysql", &[("public", "a")]);
        let extra = vec![ExtraSource {
            label: "marlo_src".into(),
            matches: ConnectionMatch::Name("ori".into()),
            plan: source("mysql", &[("public", "b")]),
        }];
        let r = resolver(SourceMap::with_extras(&extra, &own, None));
        let ori = conn("ORI", "MYSQL", None);
        assert!(matches!(
            r.resolve(&table(&ori, "public", "b")),
            Resolution::Silver { .. }
        ));
        // Not in the bound plan, though the project's own source has it: no fallback.
        assert_eq!(
            r.resolve(&table(&ori, "public", "a")),
            Resolution::Unknown(
                "`public.a` is not a table of the lakehouse plan of `marlo_src` (refused, or not in the configured schemas)".into()
            )
        );
        let des = conn("DES", "MYSQL", None);
        assert!(matches!(
            r.resolve(&table(&des, "public", "a")),
            Resolution::Silver { .. }
        ));
    }

    #[test]
    fn a_name_binding_to_another_engine_is_refused() {
        let own = source("postgres", &[]);
        let extra = vec![ExtraSource {
            label: "ORI".into(),
            matches: ConnectionMatch::Name("ORI".into()),
            plan: source("oracle", &[("public", "b")]),
        }];
        let r = resolver(SourceMap::with_extras(&extra, &own, None));
        assert_eq!(
            r.resolve(&table(&conn("ORI", "MYSQL", None), "public", "b")),
            Resolution::Unknown(
                "connection `ORI` is MySQL, but `ORI` is landed from oracle".into()
            )
        );
    }

    #[test]
    fn two_engine_bindings_that_both_match_resolve_to_neither() {
        let own = source("mysql", &[("public", "a")]);
        let extra = vec![ExtraSource {
            label: "other".into(),
            matches: ConnectionMatch::Engine {
                engine: "mysql".into(),
                database: None,
            },
            plan: source("mysql", &[("public", "x")]),
        }];
        let r = resolver(SourceMap::with_extras(&extra, &own, None));
        let c = conn("c", "MYSQL", None);
        let Resolution::Unknown(why) = r.resolve(&table(&c, "public", "a")) else {
            panic!("resolved")
        };
        assert!(
            why.contains("other") && why.contains("the project's source"),
            "{why}"
        );
    }

    #[test]
    fn two_sources_landing_one_model_name_collide() {
        let own = source("postgres", &[("public", "orders")]);
        let extra = vec![ExtraSource {
            label: "marlo_src".into(),
            matches: ConnectionMatch::Name("ORI".into()),
            plan: source("mysql", &[("public", "orders"), ("public", "users")]),
        }];
        let m = SourceMap::with_extras(&extra, &own, None);
        assert_eq!(
            m.collisions(),
            vec![(
                "public__orders".to_string(),
                "marlo_src".to_string(),
                "the project's source".to_string()
            )]
        );
    }

    #[test]
    fn iceberg_types_map_back() {
        assert_eq!(ktype_of_iceberg("decimal(12,2)"), KType::BigNumber);
        assert_eq!(
            ktype_of_iceberg("timestamp(6) with time zone"),
            KType::Timestamp
        );
        assert_eq!(ktype_of_iceberg("varchar"), KType::String);
        assert_eq!(ktype_of_iceberg("array(varchar)"), KType::Unknown);
    }
}
