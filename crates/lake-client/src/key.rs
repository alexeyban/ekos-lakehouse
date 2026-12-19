//! A table's key as one canonical text: what reconciliation buckets by, the delete check compares, and
//! `ekos-lake tombstone` finds rows by. One place, or a key found by one would be missed by another.

use ekos_lakehouse_bronze::plan::TablePlan;
use ekos_lakehouse_bronze::typemap::CompareRule;
use ekos_migrate_validate::Dialect;
use ekos_migrate_validate::dialect::{ColumnRule, canon_expr};

pub fn rule(c: CompareRule) -> ColumnRule {
    match c {
        CompareRule::Text => ColumnRule::Text,
        CompareRule::Bool => ColumnRule::Bool,
        CompareRule::Int => ColumnRule::Int,
        CompareRule::Decimal(s) => ColumnRule::Decimal(s),
        CompareRule::TimestampUtc => ColumnRule::TimestampUtc,
        CompareRule::TimestampNaive => ColumnRule::TimestampNaive,
        CompareRule::Date => ColumnRule::Date,
        CompareRule::Time => ColumnRule::Time,
        CompareRule::Uuid => ColumnRule::Uuid,
        CompareRule::Bytes => ColumnRule::Bytes,
    }
}

/// The columns joined by the unit separator.
pub fn key_expr(d: Dialect, cols: &[(String, ColumnRule)]) -> String {
    let parts: Vec<String> = cols.iter().map(|(c, r)| canon_expr(d, c, *r)).collect();
    // The built-in dialects all read `chr(31)` and `||`; a registered one says how it joins text
    // (SQL Server: `+ CHAR(31) +`).
    match d {
        Dialect::Registered(c) => c.join_text(&parts),
        _ => parts.join(" || chr(31) || "),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NoKey {
    #[error("{0} has no primary key")]
    None(String),
    #[error("key column {0} is not landed")]
    NotLanded(String),
    #[error("key column {column} ({pg_type}) has no canonical form")]
    NoForm { column: String, pg_type: String },
}

/// The key columns with their compare rules, or why the key cannot be compared.
pub fn key_rules(t: &TablePlan) -> Result<Vec<(String, ColumnRule)>, NoKey> {
    if t.primary_key.is_empty() {
        return Err(NoKey::None(format!("{}.{}", t.schema, t.table)));
    }
    t.primary_key
        .iter()
        .map(|k| {
            let m = t
                .columns
                .iter()
                .find(|m| &m.column == k)
                .ok_or_else(|| NoKey::NotLanded(k.clone()))?;
            let c = m.compare.ok_or_else(|| NoKey::NoForm {
                column: k.clone(),
                pg_type: m.pg_type.clone(),
            })?;
            Ok((k.clone(), rule(c)))
        })
        .collect()
}
