//! Source facts for the bronze plan (RFC 0192 §1): the source engine's own catalog, read through
//! EKOS's read-only session (RFC 0157 for PostgreSQL, RFC 0211 for Oracle), and the Trino
//! connector's column list for the same tables. RFC 0216: each engine is a [`Source`].

use ekos_lakehouse_bronze::{
    SourceColumn, SourceEngine, SourceTable, TypeKind, UpdateTrigger, exposed,
};
use ekos_lakehouse_trino::TrinoReader;
use ekos_migrate_validate::EngineReader;
use ekos_pg_live::catalog::CatalogSource;
use std::collections::BTreeMap;

/// A connected source engine (RFC 0216 §2.1).
pub trait Source {
    fn engine(&self) -> SourceEngine;

    /// Base tables of `schemas` with columns, keys, foreign keys, update triggers, comments and
    /// the connector's column types, measured where the type map needs a measurement (only
    /// tables of at most `max_measured_rows` rows, except PostgreSQL's numerics).
    fn read_tables(
        &self,
        trino: &TrinoReader,
        trino_catalog: &str,
        schemas: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
        max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>>;

    /// [`Source::read_tables`] without Trino (EKOS RFC 0308, P4.18): each column's connector type by
    /// [`exposed`]'s rules, so a project on the native engine gets the plan Trino's profile makes.
    fn read_catalog(
        &self,
        _schemas: &[String],
        _redaction: &ekos_common::redaction::RedactionConfig,
        _max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>> {
        anyhow::bail!(
            "a {} source cannot be planned without Trino: its provider has no `read_catalog`",
            self.engine()
        )
    }

    /// The source side of a reconciliation (RFC 0156): read-only, in the engine's dialect.
    fn reader(&self) -> &dyn EngineReader;

    /// `true` when the server refuses this session's writes, as it must.
    fn writes_refused(&self) -> anyhow::Result<bool>;

    /// EKOS RFC 0260 demo: tables of `schemas` this session may not read, `(schema, table, oid)`.
    /// They are left out of [`Source::read_tables`] and refused in the plan with the reason, so
    /// one table without a grant (a customization's new table) does not stop every table's
    /// load. None by default.
    fn unreadable(&self, _schemas: &[String]) -> anyhow::Result<Vec<(String, String, u32)>> {
        Ok(vec![])
    }

    /// EKOS RFC 0227: check constraints of the form `column IN ('a', …)` in `schemas`. None by
    /// default: PostgreSQL states its value sets as enum types, which `read_tables` reads.
    fn value_lists(
        &self,
        _schemas: &[String],
        _redaction: &ekos_common::redaction::RedactionConfig,
    ) -> anyhow::Result<Vec<ekos_lakehouse_bronze::ColumnCheck>> {
        Ok(vec![])
    }
}

/// PostgreSQL, through `ekos-pg-live`'s session.
pub struct Postgres(pub ekos_pg_live::PgSource);

impl Source for Postgres {
    fn engine(&self) -> SourceEngine {
        SourceEngine::POSTGRES
    }

    fn read_tables(
        &self,
        trino: &TrinoReader,
        trino_catalog: &str,
        schemas: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
        max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>> {
        let mut tables = read(&self.0, schemas, redaction, max_measured_rows)?;
        ask_connector(&mut tables, trino, trino_catalog, schemas, false)?;
        Ok(tables)
    }

    fn read_catalog(
        &self,
        schemas: &[String],
        redaction: &ekos_common::redaction::RedactionConfig,
        max_measured_rows: i64,
    ) -> anyhow::Result<Vec<SourceTable>> {
        read(&self.0, schemas, redaction, max_measured_rows)
    }

    fn reader(&self) -> &dyn EngineReader {
        &self.0
    }

    fn writes_refused(&self) -> anyhow::Result<bool> {
        Ok(self.0.check_write_refused()?.is_safe())
    }

    fn unreadable(&self, schemas: &[String]) -> anyhow::Result<Vec<(String, String, u32)>> {
        Ok(self
            .0
            .rows(&format!(
                "SELECT n.nspname, c.relname, c.oid \
                 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname IN ({}) AND c.relkind IN ('r', 'p') AND NOT c.relispartition \
                   AND NOT has_table_privilege(c.oid, 'SELECT') \
                 ORDER BY 1, 2",
                in_list(schemas)
            ))?
            .into_iter()
            .map(|r| (r[0].clone(), r[1].clone(), r[2].parse().unwrap_or(0)))
            .collect())
    }
}

fn lit(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn in_list(schemas: &[String]) -> String {
    schemas
        .iter()
        .map(|s| lit(s))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Each column's type as the connector of `trino_catalog` gives it; `None` for a column it hides. With
/// `folded`, Trino's names are the source's in lower case (every engine but PostgreSQL).
pub(crate) fn ask_connector(
    tables: &mut [SourceTable],
    trino: &TrinoReader,
    trino_catalog: &str,
    schemas: &[String],
    folded: bool,
) -> anyhow::Result<()> {
    let name = |s: &str| {
        if folded {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    };
    let schemas: Vec<String> = schemas.iter().map(|s| name(s)).collect();
    let exposed: BTreeMap<(String, String, String), String> = trino
        .read(&format!(
            "SELECT table_schema, table_name, column_name, data_type \
             FROM \"{}\".information_schema.columns WHERE table_schema IN ({})",
            trino_catalog.replace('"', "\"\""),
            in_list(&schemas)
        ))
        .map_err(|e| anyhow::anyhow!("reading the connector's columns: {e}"))?
        .into_iter()
        .map(|r| ((r[0].clone(), r[1].clone(), r[2].clone()), r[3].clone()))
        .collect();
    for t in tables {
        let (schema, table) = (name(&t.schema), name(&t.name));
        for c in &mut t.columns {
            c.trino_type = exposed
                .get(&(schema.clone(), table.clone(), name(&c.name)))
                .cloned();
        }
    }
    Ok(())
}

/// Base tables and partitioned parents of `schemas`, with columns, keys and update triggers.
pub fn read(
    pg: &dyn CatalogSource,
    schemas: &[String],
    redaction: &ekos_common::redaction::RedactionConfig,
    max_measured_rows: i64,
) -> anyhow::Result<Vec<SourceTable>> {
    let redact = |s: &str| ekos_common::redaction::redact(s, redaction);
    let list = in_list(schemas);
    let mut tables: BTreeMap<(String, String), SourceTable> = BTreeMap::new();
    for r in pg.rows(&format!(
        "SELECT n.nspname, c.relname, GREATEST(c.reltuples, 0)::bigint, \
                COALESCE(obj_description(c.oid, 'pg_class'), ''), c.oid \
         FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname IN ({list}) AND c.relkind IN ('r', 'p') AND NOT c.relispartition \
           AND has_table_privilege(c.oid, 'SELECT') \
         ORDER BY 1, 2"
    ))? {
        tables.insert(
            (r[0].clone(), r[1].clone()),
            SourceTable {
                schema: r[0].clone(),
                oid: r[4].parse().unwrap_or(0),
                name: r[1].clone(),
                columns: vec![],
                primary_key: vec![],
                row_estimate: r[2].parse().unwrap_or(0),
                update_triggers: vec![],
                foreign_keys: vec![],
                comment: (!r[3].is_empty()).then(|| redact(&r[3])),
            },
        );
    }

    for r in pg.rows(&format!(
        "SELECT n.nspname, c.relname, a.attname, format_type(a.atttypid, a.atttypmod), \
                t.typtype, t.typcategory, \
                CASE WHEN t.typtype = 'd' THEN format_type(t.typbasetype, t.typtypmod) END, \
                CASE WHEN t.typcategory = 'A' THEN format_type(t.typelem, NULL) END, \
                a.attnotnull, COALESCE(col_description(c.oid, a.attnum), ''), \
                CASE WHEN t.typtype = 'e' THEN (SELECT string_agg(e.enumlabel, chr(31) ORDER BY e.enumsortorder) \
                     FROM pg_enum e WHERE e.enumtypid = t.oid) END, \
                a.attnum, a.atthasdef, a.attndims \
         FROM pg_attribute a \
         JOIN pg_class c ON c.oid = a.attrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_type t ON t.oid = a.atttypid \
         WHERE n.nspname IN ({list}) AND c.relkind IN ('r', 'p') AND NOT c.relispartition \
           AND a.attnum > 0 AND NOT a.attisdropped \
         ORDER BY 1, 2, a.attnum"
    ))? {
        let kind = match (r[4].as_str(), r[5].as_str()) {
            (_, "A") => TypeKind::Array {
                element: r[7].clone(),
            },
            ("e", _) => TypeKind::Enum,
            ("d", _) => TypeKind::Domain { base: r[6].clone() },
            ("b", _) => TypeKind::Base,
            _ => TypeKind::Other,
        };
        if let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) {
            let dims = r[13].parse().unwrap_or(1);
            t.columns.push(SourceColumn {
                name: r[2].clone(),
                pg_type: r[3].clone(),
                trino_type: Some(exposed::postgres(&r[3], &kind, dims)),
                kind,
                not_null: r[8] == "t",
                numeric_used: None,
                comment: (!r[9].is_empty()).then(|| redact(&r[9])),
                enum_labels: if r[10].is_empty() {
                    vec![]
                } else {
                    r[10].split('\u{1f}').map(str::to_string).collect()
                },
                pii_candidate: ekos_pg_live::pii::classify_name(&r[2])
                    .map(|c| format!("{:?}", c.class).to_lowercase()),
                infinite_values: None,
                attnum: r[11].parse().unwrap_or(0),
                has_default: r[12] == "t",
            });
        }
    }

    for r in pg.rows(&format!(
        "SELECT n.nspname, c.relname, a.attname \
         FROM pg_index i \
         JOIN pg_class c ON c.oid = i.indrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = ANY (i.indkey) \
         WHERE i.indisprimary AND n.nspname IN ({list}) \
         ORDER BY 1, 2, array_position(i.indkey::int2[], a.attnum)"
    ))? {
        if let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) {
            t.primary_key.push(r[2].clone());
        }
    }

    // Declared foreign keys, column pairs in key order.
    for r in pg.rows(&format!(
        "SELECT n.nspname, c.relname, con.conname, rn.nspname, rc.relname, \
                (SELECT string_agg(a.attname, chr(31) ORDER BY k.ord) FROM unnest(con.conkey) \
                   WITH ORDINALITY AS k(num, ord) JOIN pg_attribute a \
                   ON a.attrelid = con.conrelid AND a.attnum = k.num), \
                (SELECT string_agg(a.attname, chr(31) ORDER BY k.ord) FROM unnest(con.confkey) \
                   WITH ORDINALITY AS k(num, ord) JOIN pg_attribute a \
                   ON a.attrelid = con.confrelid AND a.attnum = k.num) \
         FROM pg_constraint con \
         JOIN pg_class c ON c.oid = con.conrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_class rc ON rc.oid = con.confrelid \
         JOIN pg_namespace rn ON rn.oid = rc.relnamespace \
         WHERE con.contype = 'f' AND n.nspname IN ({list}) AND NOT c.relispartition \
         ORDER BY 1, 2, 3"
    ))? {
        if let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) {
            let split = |s: &str| s.split('\u{1f}').map(str::to_string).collect::<Vec<_>>();
            t.foreign_keys.push(ekos_lakehouse_bronze::ForeignKey {
                name: r[2].clone(),
                columns: split(&r[5]),
                ref_schema: r[3].clone(),
                ref_table: r[4].clone(),
                ref_columns: split(&r[6]),
            });
        }
    }

    // BEFORE (2) UPDATE (16) FOR EACH ROW (1) triggers, with their function's source.
    for r in pg.rows(&format!(
        "SELECT n.nspname, c.relname, tg.tgname, p.oid::regprocedure::text, p.prosrc \
         FROM pg_trigger tg \
         JOIN pg_class c ON c.oid = tg.tgrelid \
         JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN pg_proc p ON p.oid = tg.tgfoid \
         WHERE NOT tg.tgisinternal AND tg.tgenabled <> 'D' \
           AND (tg.tgtype & 1) = 1 AND (tg.tgtype & 2) = 2 AND (tg.tgtype & 16) = 16 \
           AND n.nspname IN ({list}) \
         ORDER BY 1, 2, 3"
    ))? {
        if let Some(t) = tables.get_mut(&(r[0].clone(), r[1].clone())) {
            let assigns = assigned_new_columns(&r[4]);
            if !assigns.is_empty() {
                use sha2::{Digest, Sha256};
                t.update_triggers.push(UpdateTrigger {
                    trigger: r[2].clone(),
                    function: r[3].clone(),
                    assigns,
                    body_sha: format!("{:x}", Sha256::digest(r[4].as_bytes())),
                });
            }
        }
    }

    // Unconstrained numerics: measure the precision and scale used (RFC 0192 §2). Timestamps
    // and dates: count ±infinity, which the connector misreads (RFC 0193 finding, LedgerSMB).
    // Full scans, so only for tables small enough to be loaded in full anyway; the per-run
    // reconciliation catches what this does not measure.
    for t in tables.values_mut() {
        let qualified = format!("{}.{}", ident(&t.schema), ident(&t.name));
        for c in &mut t.columns {
            if c.pg_type == "numeric" {
                c.numeric_used = measure_numeric(pg, &qualified, &c.name)?;
            }
            let moment = c.pg_type.starts_with("timestamp") || c.pg_type == "date";
            // `timestamp with time zone[]` starts the same, and has no infinity of its own.
            if moment
                && !matches!(c.kind, TypeKind::Array { .. })
                && t.row_estimate <= max_measured_rows
            {
                let col = ident(&c.name);
                let r = pg.rows(&format!(
                    "SELECT count(*) FROM {qualified} WHERE {col} IN ('infinity', '-infinity')"
                ))?;
                c.infinite_values = r
                    .first()
                    .and_then(|r| r.first())
                    .and_then(|v| v.parse().ok());
            }
        }
    }
    Ok(tables.into_values().collect())
}

fn ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// `(precision, scale)` the data uses, or `None` when a special value (NaN, ±Infinity) has no
/// decimal landing. A full scan: only bronze-sized tables reach this.
fn measure_numeric(
    pg: &dyn CatalogSource,
    table: &str,
    column: &str,
) -> anyhow::Result<Option<(u32, u32)>> {
    let col = ident(column);
    let r = pg.rows(&format!(
        "SELECT COALESCE(max(scale({col})), 0), \
                COALESCE(max(length(trunc(abs({col}))::text)), 1), \
                count(*) FILTER (WHERE {col} IN ('NaN', 'Infinity', '-Infinity')) \
         FROM {table} WHERE {col} IS NOT NULL"
    ))?;
    let row = &r[0];
    let (scale, int_digits, specials): (u32, u32, u64) = (
        row[0].parse().unwrap_or(0),
        row[1].parse().unwrap_or(1),
        row[2].parse().unwrap_or(1),
    );
    Ok((specials == 0).then_some((int_digits + scale, scale)))
}

/// Columns a PL/pgSQL body assigns as `NEW.<col> := …` or `NEW.<col> = …` at the start of a
/// statement — or a PL/SQL body as `:NEW.<col> := …` (RFC 0216). A comparison
/// (`IF NEW.x = OLD.x`) is not an assignment: what precedes it decides. Names come back
/// lower-cased.
pub fn assigned_new_columns(body: &str) -> Vec<String> {
    let lower = body.to_ascii_lowercase();
    let b = lower.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(pos) = lower[i..].find("new.") {
        let at = i + pos;
        i = at + 4;
        // PL/SQL's bind-style `:NEW`: the colon belongs to the reference.
        let start = if at > 0 && b[at - 1] == b':' {
            at - 1
        } else {
            at
        };
        if start > 0 && (b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'_') {
            continue;
        }
        // What precedes: start, `;`, or a block keyword.
        let before = lower[..start].trim_end();
        let starts_statement = before.is_empty()
            || before.ends_with(';')
            || ["begin", "then", "else", "loop"].iter().any(|k| {
                before.ends_with(k)
                    && !before[..before.len() - k.len()]
                        .ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            });
        if !starts_statement {
            continue;
        }
        let rest = &lower[at + 4..];
        let name_len = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        if name_len == 0 {
            continue;
        }
        let after = rest[name_len..].trim_start();
        if after.starts_with(":=") || (after.starts_with('=') && !after.starts_with("=>")) {
            let name = rest[..name_len].to_string();
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagila_last_updated_assigns_last_update() {
        let body = "\nBEGIN\n    NEW.last_update = CURRENT_TIMESTAMP;\n    RETURN NEW;\nEND ";
        assert_eq!(assigned_new_columns(body), ["last_update"]);
    }

    #[test]
    fn a_plsql_trigger_assigns_through_colon_new() {
        let body =
            "BEGIN\n  :NEW.Updated := SYSDATE;\n  IF :NEW.a = :OLD.a THEN NULL; END IF;\nEND;";
        assert_eq!(assigned_new_columns(body), ["updated"]);
    }

    #[test]
    fn comparisons_and_references_are_not_assignments() {
        let body = "BEGIN IF NEW.a = OLD.a THEN NEW.b := now(); END IF; \
                    PERFORM f(NEW.c); x := NEW.d; RETURN NEW; END";
        assert_eq!(assigned_new_columns(body), ["b"]);
        assert!(assigned_new_columns("tsvector_update_trigger").is_empty());
    }
}
