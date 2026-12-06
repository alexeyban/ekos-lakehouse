//! The synthetic bronze plan a corpus project is translated against: every PostgreSQL table its
//! jobs read and no job writes, with the columns the jobs read from it. A real run plans from the
//! source database's catalog; the corpus has none, so this is the plan the translator would get
//! if the source held exactly what the jobs use.

use ekos_lakehouse_bronze::plan::{Plan, PlanSettings, plan};
use ekos_lakehouse_bronze::{SourceColumn, SourceTable, TypeKind};
use ekos_lakehouse_etl_expr::KType;
use std::collections::{BTreeMap, BTreeSet};

/// (schema, table), lower case; `public` when the job names none.
pub type TableKey = (String, String);

#[derive(Default)]
pub struct Reads {
    pub written: BTreeSet<TableKey>,
    pub read: BTreeMap<TableKey, Vec<(String, KType)>>,
}

pub fn key(schema: Option<&str>, table: &str) -> TableKey {
    (
        schema.unwrap_or("public").to_lowercase(),
        table.to_lowercase(),
    )
}

impl Reads {
    pub fn add_read(&mut self, k: TableKey, cols: impl IntoIterator<Item = (String, KType)>) {
        let have = self.read.entry(k).or_default();
        for (name, ty) in cols {
            if !have.iter().any(|(c, _)| c.eq_ignore_ascii_case(&name)) {
                have.push((name.to_lowercase(), ty));
            }
        }
    }

    pub fn plan(self) -> Plan {
        let tables: Vec<SourceTable> = self
            .read
            .into_iter()
            .filter(|(k, _)| !self.written.contains(k))
            .map(|((schema, name), cols)| table(schema, name, &cols))
            .collect();
        plan(&tables, &PlanSettings::default())
    }
}

fn pg_type(t: KType) -> (&'static str, &'static str) {
    match t {
        KType::Integer => ("bigint", "bigint"),
        KType::Number => ("double precision", "double"),
        KType::BigNumber => ("numeric(38,10)", "decimal(38,10)"),
        KType::Timestamp => ("timestamp", "timestamp(6)"),
        KType::Date => ("date", "date"),
        KType::Boolean => ("boolean", "boolean"),
        _ => ("text", "varchar"),
    }
}

fn table(schema: String, name: String, cols: &[(String, KType)]) -> SourceTable {
    SourceTable {
        schema,
        oid: 0,
        name,
        primary_key: cols
            .first()
            .map(|(c, _)| vec![c.clone()])
            .unwrap_or_default(),
        columns: cols
            .iter()
            .map(|(c, t)| {
                let (pg, trino) = pg_type(*t);
                SourceColumn {
                    name: c.clone(),
                    pg_type: pg.into(),
                    kind: TypeKind::Base,
                    not_null: false,
                    trino_type: Some(trino.into()),
                    numeric_used: None,
                    comment: None,
                    enum_labels: vec![],
                    pii_candidate: None,
                    infinite_values: None,
                    attnum: 0,
                    has_default: false,
                }
            })
            .collect(),
        row_estimate: 10,
        update_triggers: vec![],
        foreign_keys: vec![],
        comment: None,
    }
}
