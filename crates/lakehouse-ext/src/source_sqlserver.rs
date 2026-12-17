//! EKOS RFC 0322: a SQL Server source, read through `ekos-plugin-sqlserver`'s read-only session
//! (RFC 0252 §3.5): every statement inside a transaction that is always rolled back, lock and
//! command timeouts, and the login's rights as the proof that it cannot write.
//!
//! Names keep SQL Server's spelling (`Sales.SalesOrderHeader`): reconciliation reads the source
//! directly and quotes them as written (`[Sales].[SalesOrderHeader]`); Trino folds every
//! identifier, so the generated SQL reads the same tables through the connector. A user-defined
//! alias type (`dbo.Name`) is read as its base type.

use crate::source::Source;
use ekos_lakehouse_bronze::typemap_sqlserver::{SEVENTH_DIGIT_UNUSED, SEVENTH_DIGIT_USED};
use ekos_lakehouse_bronze::{ForeignKey, SourceColumn, SourceEngine, SourceTable, TypeKind};
use ekos_lakehouse_trino::TrinoReader;
use ekos_migrate_validate::{EngineReader, ReadError};
use ekos_plugin_sqlserver::SqlServerConnection;
use ekos_plugin_sqlserver::reader::SqlServerReader;
use std::collections::BTreeMap;

pub struct SqlServer {
    reader: SqlServerReader,
    /// The `[[databases]]` entry's `owners`: the schemas the write check covers.
    schemas: Vec<String>,
}

/// `name` as a T-SQL string literal.
fn lit(name: &str) -> String {
    format!("N'{}'", name.replace('\'', "''"))
}

/// `name` as a T-SQL identifier.
fn q(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

/// The type as SQL Server's DDL spells it, from `sys.columns`: `nvarchar(50)`, `varbinary(max)`,
/// `decimal(19,4)`, `datetime2(7)`; other types bare.
pub fn render_type(name: &str, max_length: i64, precision: i64, scale: i64) -> String {
    let t = name.to_ascii_lowercase();
    let len = |bytes_per_char: i64| {
        if max_length < 0 {
            "max".to_string()
        } else {
            (max_length / bytes_per_char).to_string()
        }
    };
    match t.as_str() {
        "char" | "varchar" | "binary" | "varbinary" => format!("{t}({})", len(1)),
        "nchar" | "nvarchar" => format!("{t}({})", len(2)),
        "decimal" | "numeric" => format!("{t}({precision},{scale})"),
        "datetime2" | "time" | "datetimeoffset" => format!("{t}({scale})"),
        _ => t,
    }
}

impl SqlServer {
    /// Connect as a project's `[[databases]]` entry (`kind = "sqlserver"`): `host[:port]/database`,
    /// user and password variable.
    pub fn connect(
        db: &ekos_compiler_core::config::DatabaseConfig,
        purpose: &str,
    ) -> anyhow::Result<Self> {
        let conn = SqlServerConnection::parse(&db.connect, &db.user, &db.password_env)
            .map_err(|e| anyhow::anyhow!("{}: {e}", db.name))?;
        let reader =
            SqlServerReader::connect(&conn, purpose).map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self {
            reader,
            schemas: db.owners.clone(),
        })
    }

    fn rows(&self, sql: &str) -> anyhow::Result<Vec<Vec<String>>> {
        self.reader.query(sql).map_err(|e| anyhow::anyhow!("{e}"))
    }

    fn read_schemas(
        &self,
        schemas: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
        max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>> {
        let list = schemas
            .iter()
            .map(|s| lit(s))
            .collect::<Vec<_>>()
            .join(", ");
        let redact = |s: &str| ekos_common::redaction::redact(s, redaction);
        let mut tables: BTreeMap<(String, String), SourceTable> = BTreeMap::new();
        // Base tables of the schemas, with the row count of their heap or clustered index.
        for r in self.rows(&format!(
            "SELECT s.name, t.name, t.object_id, COALESCE(p.n, -1) \
             FROM sys.tables t JOIN sys.schemas s ON s.schema_id = t.schema_id \
             LEFT JOIN (SELECT object_id, SUM(rows) AS n FROM sys.partitions \
                        WHERE index_id IN (0, 1) GROUP BY object_id) p ON p.object_id = t.object_id \
             WHERE s.name IN ({list}) AND t.is_ms_shipped = 0"
        ))? {
            tables.insert(
                (r[0].clone(), r[1].clone()),
                SourceTable {
                    schema: r[0].clone(),
                    name: r[1].clone(),
                    oid: r[2].parse::<i64>().unwrap_or(0) as u32,
                    columns: vec![],
                    primary_key: vec![],
                    row_estimate: r[3].parse().unwrap_or(-1),
                    update_triggers: vec![],
                    foreign_keys: vec![],
                    comment: None,
                },
            );
        }
        // Columns; an alias type as its base type (`sys.types` of the system type id).
        for r in self.rows(&format!(
            "SELECT s.name, t.name, c.name, c.column_id, COALESCE(bt.name, ty.name), \
                    c.max_length, c.precision, c.scale, c.is_nullable, \
                    CASE WHEN c.default_object_id <> 0 OR c.is_identity = 1 OR c.is_computed = 1 \
                         THEN 'Y' ELSE 'N' END \
             FROM sys.columns c JOIN sys.tables t ON t.object_id = c.object_id \
             JOIN sys.schemas s ON s.schema_id = t.schema_id \
             JOIN sys.types ty ON ty.user_type_id = c.user_type_id \
             LEFT JOIN sys.types bt ON ty.is_user_defined = 1 AND ty.is_assembly_type = 0 \
                  AND bt.user_type_id = ty.system_type_id \
             WHERE s.name IN ({list}) AND t.is_ms_shipped = 0 \
             ORDER BY s.name, t.name, c.column_id"
        ))? {
            let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) else {
                continue;
            };
            let n = |i: usize| r[i].trim().parse::<i64>().unwrap_or(0);
            t.columns.push(SourceColumn {
                name: r[2].clone(),
                pg_type: render_type(&r[4], n(5), n(6), n(7)),
                kind: TypeKind::Base,
                not_null: r[8] == "false" || r[8] == "0",
                trino_type: None,
                numeric_used: None,
                comment: None,
                enum_labels: vec![],
                pii_candidate: ekos_common::pii::classify_name(&r[2].to_lowercase())
                    .map(|c| format!("{:?}", c.class).to_lowercase()),
                infinite_values: None,
                attnum: r[3].parse().unwrap_or(0),
                has_default: r[9] == "Y",
            });
        }
        // Primary keys, in key order.
        for r in self.rows(&format!(
            "SELECT s.name, t.name, c.name FROM sys.indexes i \
             JOIN sys.tables t ON t.object_id = i.object_id \
             JOIN sys.schemas s ON s.schema_id = t.schema_id \
             JOIN sys.index_columns ic ON ic.object_id = i.object_id AND ic.index_id = i.index_id \
             JOIN sys.columns c ON c.object_id = ic.object_id AND c.column_id = ic.column_id \
             WHERE s.name IN ({list}) AND i.is_primary_key = 1 AND ic.key_ordinal > 0 \
             ORDER BY s.name, t.name, ic.key_ordinal"
        ))? {
            if let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) {
                t.primary_key.push(r[2].clone());
            }
        }
        self.read_foreign_keys(&list, &mut tables)?;
        // `MS_Description` extended properties: the table's (minor id 0) and its columns'.
        for r in self.rows(&format!(
            "SELECT s.name, t.name, COALESCE(c.name, ''), CAST(ep.value AS nvarchar(4000)) \
             FROM sys.extended_properties ep JOIN sys.tables t ON t.object_id = ep.major_id \
             JOIN sys.schemas s ON s.schema_id = t.schema_id \
             LEFT JOIN sys.columns c ON c.object_id = ep.major_id AND c.column_id = ep.minor_id \
             WHERE ep.class = 1 AND ep.name = N'MS_Description' AND s.name IN ({list})"
        ))? {
            let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) else {
                continue;
            };
            if r[2].is_empty() {
                t.comment = Some(redact(&r[3]));
            } else if let Some(c) = t.columns.iter_mut().find(|c| c.name == r[2]) {
                c.comment = Some(redact(&r[3]));
            }
        }
        for t in tables.values_mut() {
            if (0..=max_measured_rows).contains(&t.row_estimate) {
                self.measure_seventh_digit(t)?;
            }
        }
        Ok(tables.into_values().collect())
    }

    /// Declared foreign keys, column pairs in key order.
    fn read_foreign_keys(
        &self,
        list: &str,
        tables: &mut BTreeMap<(String, String), SourceTable>,
    ) -> anyhow::Result<()> {
        let mut fks: BTreeMap<(String, String, String), ForeignKey> = BTreeMap::new();
        for r in self.rows(&format!(
            "SELECT s.name, t.name, fk.name, rs.name, rt.name, pc.name, rc.name \
             FROM sys.foreign_keys fk \
             JOIN sys.tables t ON t.object_id = fk.parent_object_id \
             JOIN sys.schemas s ON s.schema_id = t.schema_id \
             JOIN sys.tables rt ON rt.object_id = fk.referenced_object_id \
             JOIN sys.schemas rs ON rs.schema_id = rt.schema_id \
             JOIN sys.foreign_key_columns fkc ON fkc.constraint_object_id = fk.object_id \
             JOIN sys.columns pc ON pc.object_id = fkc.parent_object_id \
                  AND pc.column_id = fkc.parent_column_id \
             JOIN sys.columns rc ON rc.object_id = fkc.referenced_object_id \
                  AND rc.column_id = fkc.referenced_column_id \
             WHERE s.name IN ({list}) \
             ORDER BY s.name, t.name, fk.name, fkc.constraint_column_id"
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

    /// Whether any value of a precision-7 date-time column uses the seventh (100 ns) digit, for
    /// every such column of `t` in one scan (`typemap_sqlserver::SEVENTH_DIGIT_*`).
    fn measure_seventh_digit(&self, t: &mut SourceTable) -> anyhow::Result<()> {
        let cols: Vec<usize> = t
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                ["datetime2(7)", "time(7)", "datetimeoffset(7)"].contains(&c.pg_type.as_str())
            })
            .map(|(i, _)| i)
            .collect();
        if cols.is_empty() {
            return Ok(());
        }
        let select: Vec<String> = cols
            .iter()
            .map(|&i| {
                let c = q(&t.columns[i].name);
                format!("MAX(CASE WHEN DATEPART(NANOSECOND, {c}) % 1000 <> 0 THEN 1 ELSE 0 END)")
            })
            .collect();
        let rows = self.rows(&format!(
            "SELECT {} FROM {}.{}",
            select.join(", "),
            q(&t.schema),
            q(&t.name)
        ))?;
        let Some(row) = rows.into_iter().next() else {
            return Ok(());
        };
        for (k, &i) in cols.iter().enumerate() {
            t.columns[i].numeric_used = Some(if row[k] == "1" {
                SEVENTH_DIGIT_USED
            } else {
                SEVENTH_DIGIT_UNUSED
            });
        }
        Ok(())
    }
}

impl Source for SqlServer {
    fn engine(&self) -> SourceEngine {
        SourceEngine::SQLSERVER
    }

    fn read_tables(
        &self,
        trino: &TrinoReader,
        trino_catalog: &str,
        schemas: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
        max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>> {
        let mut tables = self.read_schemas(schemas, redaction, max_measured_rows)?;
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

    /// The login may not change any table of the schemas, nor any schema (RFC 0252 §3.5's write
    /// check: SQL Server has no read-only session flag, so its rights are the proof).
    fn writes_refused(&self) -> anyhow::Result<bool> {
        let row = self
            .reader
            .session()
            .rows(&ekos_plugin_sqlserver::catalog::write_check(&self.schemas))
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .into_iter()
            .next()
            .unwrap_or_default();
        let verdict = ekos_plugin_sqlserver::catalog::write_check_result(&row);
        Ok(verdict["result"] == "refused_by_server")
    }
}

/// The reader's dialect and errors, for reconciliation (RFC 0156).
impl SqlServer {
    pub fn label(&self) -> &str {
        self.reader.label()
    }

    pub fn query(&self, sql: &str) -> Result<Vec<Vec<String>>, ReadError> {
        self.reader.query(sql)
    }
}

#[cfg(test)]
mod tests {
    use super::render_type;

    #[test]
    fn types_render_as_sql_server_spells_them() {
        assert_eq!(render_type("nvarchar", 100, 0, 0), "nvarchar(50)");
        assert_eq!(render_type("nvarchar", -1, 0, 0), "nvarchar(max)");
        assert_eq!(render_type("varbinary", -1, 0, 0), "varbinary(max)");
        assert_eq!(render_type("decimal", 9, 19, 4), "decimal(19,4)");
        assert_eq!(render_type("datetime2", 8, 27, 7), "datetime2(7)");
        assert_eq!(render_type("money", 8, 19, 4), "money");
        assert_eq!(render_type("hierarchyid", 892, 0, 0), "hierarchyid");
    }
}
