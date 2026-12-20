//! The tests of one table as a few statements (EKOS RFC 0310 §3). Each gives `t`, the test's number, and
//! `n`, the rows dbt's own query for it would return.

use crate::project::{Project, Test, TestKind, quoted};
use anyhow::{Context, Result};

/// Statements of at most this many parts: one for each test of a large table plans for seconds.
const PARTS: usize = 8;

fn literal(v: &str) -> String {
    format!("'{}'", v.replace('\'', "''"))
}

/// The statements for `tests`, which are all of one table. A test that is a query is not among them.
pub fn statements(p: &Project, tests: &[(usize, &Test)]) -> Result<Vec<String>> {
    let Some(on) = tests.iter().find_map(|(_, t)| t.on.as_deref()) else {
        return Ok(vec![]);
    };
    let rel = p.relation_of(on)?;
    // One pass over the table for all that need no grouping.
    let mut once: Vec<(usize, String)> = vec![];
    let mut parts = vec![];
    for (i, t) in tests {
        match &t.kind {
            TestKind::NotNull { column } => {
                once.push((*i, format!("count(*) - count({})", quoted(column))));
            }
            TestKind::AcceptedValues {
                column,
                values,
                quote,
            } => {
                let c = quoted(column);
                let v: Vec<String> = values
                    .iter()
                    .map(|v| if *quote { literal(v) } else { v.clone() })
                    .collect();
                // dbt's query has a row for each value that is not in the list.
                let bad = format!("CASE WHEN {c} NOT IN ({}) THEN {c} END", v.join(", "));
                once.push((*i, format!("count(DISTINCT {bad})")));
            }
            TestKind::Unique { column } => {
                let c = quoted(column);
                parts.push(format!(
                    "SELECT {i} AS t, count(*) AS n FROM (SELECT {c} FROM {rel} WHERE {c} IS NOT NULL \
                     GROUP BY {c} HAVING count(*) > 1) AS x"
                ));
            }
            TestKind::UniqueCombination { columns } => {
                let l: Vec<String> = columns.iter().map(|c| quoted(c)).collect();
                let l = l.join(", ");
                parts.push(format!(
                    "SELECT {i} AS t, count(*) AS n FROM (SELECT {l} FROM {rel} GROUP BY {l} \
                     HAVING count(*) > 1) AS x"
                ));
            }
            TestKind::Relationships { column, to, field } => {
                let (c, f) = (quoted(column), quoted(field));
                let to = p.relation_of(to).with_context(|| t.name.clone())?;
                // Once for each row: a parent that is there twice would count its children twice, but a
                // child with no parent is one row either way.
                parts.push(format!(
                    "SELECT {i} AS t, count(*) AS n FROM {rel} AS x LEFT ANTI JOIN {to} AS p \
                     ON x.{c} = p.{f} WHERE x.{c} IS NOT NULL"
                ));
            }
            TestKind::Query { .. } => {}
        }
    }
    let mut out = vec![];
    for c in once.chunks(64) {
        let columns: Vec<String> = c.iter().map(|(i, e)| format!("{e} AS t{i}")).collect();
        out.push(format!("SELECT {} FROM {rel}", columns.join(", ")));
    }
    out.extend(parts.chunks(PARTS).map(|c| c.join(" UNION ALL ")));
    Ok(out)
}
