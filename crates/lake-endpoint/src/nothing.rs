//! Questions about what a lakehouse does not have. Clients ask for keys, indexes, enums and policies with
//! SQL DataFusion cannot always plan. When such a question reads, in a place that decides its rows, a
//! catalog table that is empty here, its answer is known without running it: no rows.

use datafusion::sql::sqlparser::ast::{
    Expr, GroupByExpr, JoinOperator, Query, Select, SelectItem, SetExpr, SetOperator, Statement,
    TableFactor, TableWithJoins, Value, Visit, VisitMut, Visitor, VisitorMut,
};
use datafusion::sql::sqlparser::dialect::PostgreSqlDialect;
use datafusion::sql::sqlparser::parser::Parser;
use std::collections::BTreeSet;
use std::ops::ControlFlow;

/// Empty whatever the lake holds.
const EMPTY: &[&str] = &[
    "pg_attrdef",
    "pg_constraint",
    "pg_enum",
    "pg_event_trigger",
    "pg_extension",
    "pg_foreign_data_wrapper",
    "pg_foreign_server",
    "pg_foreign_table",
    "pg_index",
    "pg_indexes",
    "pg_inherits",
    "pg_matviews",
    "pg_partitioned_table",
    "pg_policies",
    "pg_policy",
    "pg_publication",
    "pg_publication_rel",
    "pg_rewrite",
    "pg_sequence",
    "pg_sequences",
    "pg_statistic_ext",
    "pg_subscription",
    "pg_trigger",
    "pg_user_mapping",
    "pg_views",
    "key_column_usage",
    "referential_constraints",
    "table_constraints",
    "views",
];

type Known = BTreeSet<String>;

fn known() -> Known {
    EMPTY.iter().map(ToString::to_string).collect()
}

fn query(q: &Query, known: &Known) -> bool {
    let mut known = known.clone();
    for c in q.with.iter().flat_map(|w| &w.cte_tables) {
        // A name given here hides the catalog's table of that name.
        let empty = query(&c.query, &known);
        let name = c.alias.name.value.to_lowercase();
        if empty {
            known.insert(name);
        } else {
            known.remove(&name);
        }
    }
    body(&q.body, &known)
}

fn body(b: &SetExpr, known: &Known) -> bool {
    match b {
        SetExpr::Select(s) => select(s, known),
        SetExpr::Query(q) => query(q, known),
        SetExpr::SetOperation {
            op, left, right, ..
        } => match op {
            SetOperator::Union => body(left, known) && body(right, known),
            SetOperator::Intersect => body(left, known) || body(right, known),
            _ => body(left, known),
        },
        _ => false,
    }
}

/// A `count(*)` over nothing is a row.
struct Aggregates(bool);

impl Visitor for Aggregates {
    type Break = ();
    fn pre_visit_expr(&mut self, e: &Expr) -> ControlFlow<()> {
        if let Expr::Function(f) = e {
            let name = f.name.to_string().to_lowercase();
            let name = name.rsplit('.').next().unwrap_or_default();
            self.0 |= matches!(name, "count" | "sum" | "min" | "max" | "avg" | "every")
                || name.ends_with("_agg")
                || name.starts_with("bool_");
        }
        ControlFlow::Continue(())
    }
}

fn select(s: &Select, known: &Known) -> bool {
    let grouped = !matches!(&s.group_by, GroupByExpr::Expressions(e, _) if e.is_empty());
    let mut a = Aggregates(false);
    let _ = s.projection.visit(&mut a);
    (grouped || !a.0) && s.from.iter().any(|t| joined(t, known))
}

fn joined(t: &TableWithJoins, known: &Known) -> bool {
    let mut empty = factor(&t.relation, known);
    for j in &t.joins {
        let right = factor(&j.relation, known);
        empty = match &j.join_operator {
            JoinOperator::Join(_)
            | JoinOperator::Inner(_)
            | JoinOperator::CrossJoin(_)
            | JoinOperator::CrossApply => empty || right,
            JoinOperator::Left(_) | JoinOperator::LeftOuter(_) | JoinOperator::OuterApply => empty,
            JoinOperator::Right(_) | JoinOperator::RightOuter(_) => right,
            JoinOperator::FullOuter(_) => empty && right,
            _ => return false,
        };
    }
    empty
}

fn factor(t: &TableFactor, known: &Known) -> bool {
    match t {
        TableFactor::Table {
            name, args: None, ..
        } => {
            let Some(n) = name.0.last().and_then(|p| p.as_ident()) else {
                return false;
            };
            let n = n.value.to_lowercase();
            known.contains(&n)
        }
        TableFactor::Derived { subquery, .. } => query(subquery, known),
        TableFactor::NestedJoin {
            table_with_joins, ..
        } => joined(table_with_joins, known),
        _ => false,
    }
}

/// The statement's columns with no rows, when that is its answer.
pub fn instead(s: &Statement) -> Option<Box<Statement>> {
    let Statement::Query(q) = s else { return None };
    if !query(q, &known()) {
        return None;
    }
    let mut first = q.body.as_ref();
    while let SetExpr::SetOperation { left, .. } = first {
        first = left;
    }
    let SetExpr::Select(s) = first else {
        return None;
    };
    let names: Option<Vec<String>> = s
        .projection
        .iter()
        .map(|p| match p {
            SelectItem::ExprWithAlias { alias, .. } => Some(alias.value.clone()),
            SelectItem::UnnamedExpr(Expr::Identifier(i)) => Some(i.value.clone()),
            SelectItem::UnnamedExpr(Expr::CompoundIdentifier(p)) => Some(p.last()?.value.clone()),
            _ => None,
        })
        .collect();
    let columns: Vec<String> = names?
        .iter()
        .map(|n| format!("NULL::text AS \"{}\"", n.replace('"', "\"\"")))
        .collect();
    let sql = format!("SELECT {} WHERE false", columns.join(", "));
    let mut v = Parser::parse_sql(&PostgreSqlDialect {}, &sql).ok()?;
    Some(Box::new(v.pop()?))
}

/// A catalog row looked up by its number: there is one at most. DataFusion wants to see that, and an
/// aggregate shows it. In a query over data this would hide PostgreSQL's error for two rows.
fn one_row(q: &mut Query) {
    let SetExpr::Select(s) = q.body.as_mut() else {
        return;
    };
    let mut a = Aggregates(false);
    let _ = s.projection.visit(&mut a);
    let grouped = !matches!(&s.group_by, GroupByExpr::Expressions(e, _) if e.is_empty());
    if a.0 || grouped || q.limit_clause.is_some() || q.order_by.is_some() {
        return;
    }
    if let [SelectItem::UnnamedExpr(e) | SelectItem::ExprWithAlias { expr: e, .. }] =
        s.projection.as_mut_slice()
    {
        let of = std::mem::replace(e, Expr::Value(Value::Null.into()));
        *e = crate::names::call("first_value", [of]);
    }
}

/// In a question about the catalog, what is null here and DataFusion has no function for: an identity
/// column's options, a list of publications.
pub struct Absent;

impl VisitorMut for Absent {
    type Break = ();
    fn pre_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
        if let Expr::Subquery(q) = e {
            if query(q, &known()) {
                *e = Expr::Value(Value::Null.into());
            } else {
                one_row(q);
            }
        }
        if let Expr::Function(f) = e {
            let name = f.name.to_string().to_lowercase();
            let name = name.rsplit('.').next().unwrap_or_default();
            if matches!(name, "json_build_object" | "array") {
                *e = Expr::Value(Value::Null.into());
            }
        }
        ControlFlow::Continue(())
    }
}

/// `'pg_catalog.array_in'::regproc` beside a column of `pg_type`, which holds the name here and not the
/// function's number. True when there was one.
pub fn function_names(s: &mut Statement) -> bool {
    struct Names(bool);
    impl VisitorMut for Names {
        type Break = ();
        fn pre_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
            if let Expr::Cast {
                expr, data_type, ..
            } = e
                && data_type.to_string().eq_ignore_ascii_case("regproc")
                && let Expr::Value(v) = expr.as_mut()
                && let Value::SingleQuotedString(n) = &mut v.value
            {
                *n = n.trim_start_matches("pg_catalog.").into();
                *e = Expr::Value(v.clone());
                self.0 = true;
            }
            ControlFlow::Continue(())
        }
    }
    let mut n = Names(false);
    let _ = s.visit(&mut n);
    n.0
}

pub fn absent(s: &mut Statement) {
    let _ = s.visit(&mut Absent);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(sql: &str) -> bool {
        let s = Parser::parse_sql(&PostgreSqlDialect {}, sql)
            .unwrap()
            .remove(0);
        instead(&s).is_some()
    }

    #[test]
    fn only_what_must_be_empty_is_answered_so() {
        for sql in [
            "SELECT conname FROM pg_catalog.pg_constraint",
            "SELECT c.oid FROM pg_class c JOIN pg_index i ON i.indrelid = c.oid",
            "SELECT x.a FROM (SELECT conkey AS a FROM pg_constraint) x JOIN pg_attribute t ON true",
            "WITH k AS (SELECT conname FROM pg_constraint) SELECT conname FROM k LEFT JOIN pg_class ON true",
            "SELECT conname, count(*) AS n FROM pg_constraint GROUP BY conname",
            "SELECT enumlabel FROM pg_type t LEFT JOIN pg_namespace n ON true JOIN pg_enum e ON true",
        ] {
            assert!(none(sql), "{sql}");
        }
        for sql in [
            "SELECT count(*) AS n FROM pg_constraint",
            "SELECT relname FROM pg_class",
            "SELECT relname FROM pg_class c LEFT JOIN pg_index i ON true",
            "SELECT relname FROM pg_index i RIGHT JOIN pg_class c ON true",
            "SELECT relname FROM pg_class UNION ALL SELECT conname FROM pg_constraint",
            "SELECT relname FROM pg_class WHERE oid IN (SELECT indrelid FROM pg_index)",
            "WITH pg_index AS (SELECT oid FROM pg_class) SELECT oid FROM pg_index AS i, pg_class",
        ] {
            assert!(!none(sql), "{sql}");
        }
    }
}
