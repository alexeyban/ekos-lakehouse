//! (EKOS RFC 0282: moved from `corpus-eval`, shared with `pentaho verify`.)
//! The synthetic bronze plans a corpus project is translated against: one lakehouse source per
//! engine the jobs read (EKOS RFC 0280), each holding every table its jobs read through that
//! engine and no job writes, with the columns the jobs read from it. A real run plans from the
//! source database's catalog; the corpus has none, so this is the plan the translator would get
//! if the source held exactly what the jobs use.

use crate::catalog::{ConnectionMatch, ExtraSource};
use ekos_lakehouse_bronze::plan::{Plan, PlanSettings, plan};
use ekos_lakehouse_bronze::{SourceColumn, SourceEngine, SourceTable, TypeKind};
use ekos_lakehouse_etl_expr::KType;
use std::collections::{BTreeMap, BTreeSet};

/// (schema, table), lower case; `public` when the job names none.
pub type TableKey = (String, String);

#[derive(Default)]
pub struct Reads {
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
}

/// Tables read per lakehouse engine (`postgres`, `mysql`, …).
#[derive(Default)]
pub struct Sources {
    pub written: BTreeSet<TableKey>,
    pub read: BTreeMap<String, Reads>,
}

/// The plans a project is translated against.
pub struct Synth {
    /// The project's own source: PostgreSQL.
    pub own: Plan,
    /// One per other engine, bound by engine.
    pub extras: Vec<ExtraSource>,
    /// Every table of every source, for the silver models `dbt parse` needs.
    pub union: Plan,
}

impl Sources {
    pub fn add_read(
        &mut self,
        engine: &str,
        k: TableKey,
        cols: impl IntoIterator<Item = (String, KType)>,
    ) {
        // A name folded from code with a run-time hole (`{{"…"}}`): no catalog holds it.
        if k.0.contains("{{") || k.1.contains("{{") {
            return;
        }
        self.read
            .entry(engine.to_string())
            .or_default()
            .add_read(k, cols);
    }

    /// A table two engines both hold stays with the first (PostgreSQL, then by name): one
    /// silver model name per table, as `etl-sources` requires.
    pub fn plans(mut self) -> Synth {
        let mut taken: BTreeSet<TableKey> = self.written.clone();
        let mut engines: Vec<String> = self.read.keys().cloned().collect();
        engines.sort_by_key(|e| (e != "postgres", e.clone()));
        let mut own = plan(&[], &PlanSettings::default());
        let mut extras = Vec::new();
        let mut all: Vec<SourceTable> = Vec::new();
        for e in engines {
            let reads = self.read.remove(&e).unwrap_or_default();
            let tables: Vec<SourceTable> = reads
                .read
                .into_iter()
                .filter(|(k, _)| taken.insert(k.clone()))
                .map(|((schema, name), cols)| table(schema, name, &cols))
                .collect();
            all.extend(tables.iter().cloned());
            let mut p = plan(&tables, &PlanSettings::default());
            if e == "postgres" {
                own = p;
                continue;
            }
            p.settings.source_engine = SourceEngine::new(e.clone()).expect("engine name");
            extras.push(ExtraSource {
                label: format!("synthetic {e} source"),
                matches: ConnectionMatch::Engine {
                    engine: e,
                    database: None,
                },
                plan: p,
            });
        }
        Synth {
            own,
            extras,
            union: plan(&all, &PlanSettings::default()),
        }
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
