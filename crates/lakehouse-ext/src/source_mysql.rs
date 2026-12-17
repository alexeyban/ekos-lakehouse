//! EKOS RFC 0323 §6: a MySQL or MariaDB source, read through `ekos-plugin-mysql`'s read-only
//! session: one `START TRANSACTION READ ONLY`, always rolled back, in UTC, with statement and lock
//! time limits; the user's grants are the proof that it cannot write.
//!
//! The `[[databases]]` entry's owners are databases, which this source calls schemas. Names keep
//! MySQL's spelling; Trino folds every identifier, so the generated SQL reads the same tables
//! through the connector. A table has no object id in MySQL: its `oid` is a stable hash of its
//! name, used only to tell tables apart.

use crate::source::Source;
use ekos_lakehouse_bronze::{
    ForeignKey, SourceColumn, SourceEngine, SourceTable, TypeKind, UpdateTrigger,
};
use ekos_lakehouse_trino::TrinoReader;
use ekos_migrate_validate::EngineReader;
use ekos_plugin_mysql::MySqlConnection;
use ekos_plugin_mysql::reader::MySqlReader;
use std::collections::BTreeMap;

/// The name the update proof of a server-maintained column carries.
pub const ON_UPDATE: &str = "ON UPDATE CURRENT_TIMESTAMP";

pub struct MySql {
    reader: MySqlReader,
}

/// `name` as a MySQL string literal (no backslash escapes needed: a name holds none we accept).
fn lit(name: &str) -> String {
    format!("'{}'", name.replace('\\', "\\\\").replace('\'', "''"))
}

/// A stable 32-bit id for `schema.table` (FNV-1a).
pub fn table_oid(schema: &str, table: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in schema.bytes().chain([0]).chain(table.bytes()) {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

impl MySql {
    /// Connect as a project's `[[databases]]` entry (`kind = "mysql"`).
    pub fn connect(db: &ekos_compiler_core::config::DatabaseConfig) -> anyhow::Result<Self> {
        let conn = MySqlConnection::parse(&db.connect, &db.user, &db.password_env)
            .map_err(|e| anyhow::anyhow!("{}: {e}", db.name))?;
        let reader = MySqlReader::connect(&conn).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self { reader })
    }

    fn rows(&self, sql: &str) -> anyhow::Result<Vec<Vec<String>>> {
        self.reader.query(sql).map_err(|e| anyhow::anyhow!("{e}"))
    }

    fn read_databases(
        &self,
        databases: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
    ) -> anyhow::Result<Vec<SourceTable>> {
        let list = databases
            .iter()
            .map(|s| lit(s))
            .collect::<Vec<_>>()
            .join(", ");
        let redact = |s: &str| ekos_common::redaction::redact(s, redaction);
        let mut tables: BTreeMap<(String, String), SourceTable> = BTreeMap::new();
        // Base tables, with InnoDB's row estimate and the table comment.
        for r in self.rows(&format!(
            "SELECT TABLE_SCHEMA, TABLE_NAME, COALESCE(TABLE_ROWS, -1), TABLE_COMMENT \
             FROM information_schema.TABLES WHERE TABLE_SCHEMA IN ({list}) \
             AND TABLE_TYPE IN ('BASE TABLE', 'SYSTEM VERSIONED')"
        ))? {
            tables.insert(
                (r[0].clone(), r[1].clone()),
                SourceTable {
                    schema: r[0].clone(),
                    name: r[1].clone(),
                    oid: table_oid(&r[0], &r[1]),
                    columns: vec![],
                    primary_key: vec![],
                    row_estimate: r[2].parse().unwrap_or(-1),
                    update_triggers: vec![],
                    foreign_keys: vec![],
                    comment: (!r[3].is_empty()).then(|| redact(&r[3])),
                },
            );
        }
        self.read_columns(&list, &mut tables, redaction)?;
        // Primary keys, in key order.
        for r in self.rows(&format!(
            "SELECT TABLE_SCHEMA, TABLE_NAME, COLUMN_NAME FROM information_schema.STATISTICS \
             WHERE TABLE_SCHEMA IN ({list}) AND INDEX_NAME = 'PRIMARY' \
             ORDER BY TABLE_SCHEMA, TABLE_NAME, SEQ_IN_INDEX"
        ))? {
            if let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) {
                t.primary_key.push(r[2].clone());
            }
        }
        self.read_foreign_keys(&list, &mut tables)?;
        Ok(tables.into_values().collect())
    }

    /// Columns: `COLUMN_TYPE` as MySQL spells it, an `ENUM` / `SET` list as labels, comments.
    fn read_columns(
        &self,
        list: &str,
        tables: &mut BTreeMap<(String, String), SourceTable>,
        redaction: &ekos_common::redaction::RedactionConfig,
    ) -> anyhow::Result<()> {
        for r in self.rows(&format!(
            "SELECT TABLE_SCHEMA, TABLE_NAME, COLUMN_NAME, ORDINAL_POSITION, COLUMN_TYPE, \
                    IS_NULLABLE, CASE WHEN COLUMN_DEFAULT IS NOT NULL OR EXTRA <> '' THEN 'Y' \
                    ELSE 'N' END, COLUMN_COMMENT, EXTRA \
             FROM information_schema.COLUMNS WHERE TABLE_SCHEMA IN ({list}) \
             ORDER BY TABLE_SCHEMA, TABLE_NAME, ORDINAL_POSITION"
        ))? {
            let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) else {
                continue;
            };
            // `ON UPDATE CURRENT_TIMESTAMP`: the server sets the column on every update — the
            // proof a trigger gives on other engines (`mode::by_trigger`).
            if r[8]
                .to_ascii_lowercase()
                .contains("on update current_timestamp")
            {
                use sha2::{Digest, Sha256};
                t.update_triggers.push(UpdateTrigger {
                    trigger: ON_UPDATE.into(),
                    function: String::new(),
                    assigns: vec![r[2].clone()],
                    body_sha: format!(
                        "{:x}",
                        Sha256::digest(format!("{} {}", r[4], r[8]).as_bytes())
                    ),
                });
            }
            let column_type = r[4].clone();
            let lower = column_type.to_ascii_lowercase();
            let labels = if lower.starts_with("enum(") || lower.starts_with("set(") {
                ekos_plugin_mysql::catalog::values_of(&column_type)
            } else {
                vec![]
            };
            t.columns.push(SourceColumn {
                name: r[2].clone(),
                pg_type: column_type,
                kind: TypeKind::Base,
                not_null: r[5] == "NO",
                trino_type: None,
                numeric_used: None,
                comment: (!r[7].is_empty())
                    .then(|| ekos_common::redaction::redact(&r[7], redaction)),
                enum_labels: labels,
                pii_candidate: ekos_common::pii::classify_name(&r[2].to_lowercase())
                    .map(|c| format!("{:?}", c.class).to_lowercase()),
                infinite_values: None,
                attnum: r[3].parse().unwrap_or(0),
                has_default: r[6] == "Y",
            });
        }
        Ok(())
    }

    /// Declared foreign keys, column pairs in key order.
    fn read_foreign_keys(
        &self,
        list: &str,
        tables: &mut BTreeMap<(String, String), SourceTable>,
    ) -> anyhow::Result<()> {
        let mut fks: BTreeMap<(String, String, String), ForeignKey> = BTreeMap::new();
        for r in self.rows(&format!(
            "SELECT TABLE_SCHEMA, TABLE_NAME, CONSTRAINT_NAME, REFERENCED_TABLE_SCHEMA, \
                    REFERENCED_TABLE_NAME, COLUMN_NAME, REFERENCED_COLUMN_NAME \
             FROM information_schema.KEY_COLUMN_USAGE \
             WHERE TABLE_SCHEMA IN ({list}) AND REFERENCED_TABLE_NAME IS NOT NULL \
             ORDER BY TABLE_SCHEMA, TABLE_NAME, CONSTRAINT_NAME, ORDINAL_POSITION"
        ))? {
            let fk = fks
                .entry((r[0].clone(), r[1].clone(), r[2].clone()))
                .or_insert_with(|| ForeignKey {
                    name: r[2].clone(),
                    columns: vec![],
                    ref_schema: r[3].clone(),
                    ref_table: r[4].clone(),
                    ref_columns: vec![],
                });
            fk.columns.push(r[5].clone());
            fk.ref_columns.push(r[6].clone());
        }
        for ((schema, table, _), fk) in fks {
            if let Some(t) = tables.get_mut(&(schema, table)) {
                t.foreign_keys.push(fk);
            }
        }
        Ok(())
    }
}

impl Source for MySql {
    fn engine(&self) -> SourceEngine {
        SourceEngine::MYSQL
    }

    fn read_tables(
        &self,
        trino: &TrinoReader,
        trino_catalog: &str,
        schemas: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
        _max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>> {
        let mut tables = self.read_databases(schemas, redaction)?;
        // What the connector exposes. Trino folds names to lower case.
        let list = schemas
            .iter()
            .map(|s| format!("'{}'", s.to_lowercase().replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(", ");
        let rows = trino
            .read(&format!(
                "SELECT table_schema, table_name, column_name, data_type \
                 FROM \"{}\".information_schema.columns WHERE table_schema IN ({list})",
                trino_catalog.replace('"', "\"\"")
            ))
            .map_err(|e| anyhow::anyhow!("reading the connector's columns: {e}"))?;
        let exposed: BTreeMap<(String, String, String), String> = rows
            .into_iter()
            .map(|r| ((r[0].clone(), r[1].clone(), r[2].clone()), r[3].clone()))
            .collect();
        for t in &mut tables {
            let (schema, table) = (t.schema.to_lowercase(), t.name.to_lowercase());
            for c in &mut t.columns {
                c.trino_type = exposed
                    .get(&(schema.clone(), table.clone(), c.name.to_lowercase()))
                    .cloned();
            }
        }
        Ok(tables)
    }

    fn reader(&self) -> &dyn EngineReader {
        &self.reader
    }

    /// The user's grants allow reading only (`SHOW GRANTS`; EKOS RFC 0323's write check).
    fn writes_refused(&self) -> anyhow::Result<bool> {
        let grants: Vec<String> = self
            .reader
            .session()
            .rows("SHOW GRANTS")
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .into_iter()
            .filter_map(|r| r.into_iter().next().flatten())
            .collect();
        let verdict = ekos_plugin_mysql::catalog::write_check_result(&grants);
        Ok(verdict["result"] == "refused_by_server")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_ids_are_stable_and_distinct() {
        assert_eq!(table_oid("sakila", "film"), table_oid("sakila", "film"));
        assert_ne!(table_oid("sakila", "film"), table_oid("sakila", "actor"));
        assert_ne!(table_oid("a", "b.c"), table_oid("a.b", "c"));
        assert_eq!(lit("it's"), "'it''s'");
    }
}
