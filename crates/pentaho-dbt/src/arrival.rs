//! EKOS RFC 0289: the order rows reach a Kettle Dimension lookup/update in.
//!
//! Kettle overwrites a type 1 dimension row with each later repeat of its key, so the row it keeps
//! is the last to arrive. SQL has no arrival order: "last" means something only when the
//! transformation states an order (a Sort rows step, or a source query's `ORDER BY`) and every
//! step between it and the dimension keeps it. Anything else is reported with its reason.

use ekos_lakehouse_etl_rel::{Ir, NodeId, Op, SourceQuery, SqlEngine};
use ekos_lakehouse_kettle_expr::{Expr, quote_ident as q};
use serde::{Deserialize, Serialize};

/// One order field, as the dimension step's input names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderKey {
    pub field: String,
    pub ascending: bool,
    /// Where nulls arrive: first, or last.
    pub nulls_first: bool,
}

/// The order a dimension step's rows arrive in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arrival {
    /// Ordered by `keys`; `source` says where the order was stated.
    Ordered { keys: Vec<OrderKey>, source: String },
    /// No order the translation can stand by, with why.
    Unordered { why: String },
}

/// What the translation report records for a dimension (EKOS RFC 0289 §3.1).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ArrivalReport {
    /// The stage model: every row the dimension step received.
    pub stage: String,
    /// The business key, as the stage's columns.
    pub keys: Vec<String>,
    /// SQL order items over the stage's columns putting the last arrival first; empty when the
    /// transformation states no order.
    pub order: Vec<String>,
    /// Where the order was stated, or why there is none.
    pub source: String,
    /// The type 1 columns: their value is the last repeat's.
    pub columns: Vec<String>,
}

/// The stage column carrying the `n`th order field (from 1).
pub fn order_column(n: usize) -> String {
    format!("ekos_order_{n}")
}

fn unordered(why: String) -> Arrival {
    Arrival::Unordered { why }
}

/// Walks up the main input from `input` (the dimension step's input) to the step that states the
/// order, then back down checking each step keeps it. `copies` is a step's copy count, `None` when
/// it is not a number (a variable).
pub fn arrival(ir: &Ir, input: NodeId, copies: &dyn Fn(&str) -> Option<u32>) -> Arrival {
    let mut path = Vec::new();
    let mut cur = input;
    let (mut keys, source) = loop {
        let n = ir.node(cur);
        match copies(&n.step) {
            Some(0 | 1) => {}
            Some(c) => {
                return unordered(format!(
                    "the step `{}` runs in {c} copies, which interleave its rows",
                    n.step
                ));
            }
            None => {
                return unordered(format!(
                    "the step `{}` runs in a number of copies set at run time",
                    n.step
                ));
            }
        }
        match &n.op {
            Op::Sort { keys } => {
                // Kettle's Sort rows: null is the smallest value.
                let k = keys
                    .iter()
                    .map(|k| OrderKey {
                        field: k.field.clone(),
                        ascending: k.ascending,
                        nulls_first: k.ascending,
                    })
                    .collect();
                break (k, format!("the Sort rows step `{}`", n.step));
            }
            Op::Source {
                query: SourceQuery::Sql { text, tables, .. },
            } => {
                let engine = tables
                    .first()
                    .and_then(|t| t.connection.as_ref())
                    .map(|c| c.engine());
                let fields: Vec<&str> = n.schema.iter().map(|f| f.name.as_str()).collect();
                match source_order(text, engine.as_ref(), &fields) {
                    Ok(k) => break (k, format!("the ORDER BY of the step `{}`", n.step)),
                    Err(why) => return unordered(format!("the step `{}`: {why}", n.step)),
                }
            }
            Op::Source { .. } => {
                return unordered(format!(
                    "the step `{}` reads a file: its line order is not carried to the stage",
                    n.step
                ));
            }
            Op::Filter { .. }
            | Op::Project { .. }
            | Op::Lookup { .. }
            | Op::Window { .. }
            | Op::Distinct { .. }
            | Op::Unnest { .. } => {
                let Some(up) = n.inputs.first() else {
                    return unordered(format!("the step `{}` has no input", n.step));
                };
                path.push(cur);
                cur = *up;
            }
            _ => {
                return unordered(format!(
                    "the step `{}` ({}) does not keep the order of its input",
                    n.step, n.step_type
                ));
            }
        }
    };
    if keys.is_empty() {
        return unordered("the order names no field".into());
    }
    for id in path.iter().rev() {
        let n = ir.node(*id);
        if let Op::Project { items } = &n.op {
            for k in &mut keys {
                let renamed = items.iter().find_map(|(name, e)| match e {
                    Expr::Col { name: from } if from.eq_ignore_ascii_case(&k.field) => {
                        Some(name.clone())
                    }
                    _ => None,
                });
                match renamed {
                    Some(r) => k.field = r,
                    None => {
                        return unordered(format!(
                            "the order field `{}` is not carried past the step `{}`",
                            k.field, n.step
                        ));
                    }
                }
            }
        }
    }
    let end = ir.node(input);
    for k in &mut keys {
        match end
            .schema
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(&k.field))
        {
            Some(f) => k.field = f.name.clone(),
            None => {
                return unordered(format!(
                    "the order field `{}` does not reach the dimension step",
                    k.field
                ));
            }
        }
    }
    Arrival::Ordered { keys, source }
}

/// A source query's top-level `ORDER BY` of plain column names, as the source's fields; nulls
/// placed as the engine places them unless the query says.
fn source_order(
    text: &str,
    engine: Option<&SqlEngine>,
    fields: &[&str],
) -> Result<Vec<OrderKey>, String> {
    use sqlparser::ast::{Expr as SqlExpr, Statement};
    let dialect: Box<dyn sqlparser::dialect::Dialect> = match engine {
        Some(SqlEngine::MySql) => Box::new(sqlparser::dialect::MySqlDialect {}),
        Some(SqlEngine::SqlServer) => Box::new(sqlparser::dialect::MsSqlDialect {}),
        _ => Box::new(sqlparser::dialect::GenericDialect {}),
    };
    let stmts = sqlparser::parser::Parser::parse_sql(dialect.as_ref(), text)
        .map_err(|_| "its query could not be read for an order".to_string())?;
    let [Statement::Query(query)] = stmts.as_slice() else {
        return Err("its query is not one SELECT".into());
    };
    let Some(order) = &query.order_by else {
        return Err("its query states no order".into());
    };
    // Default null placement when ascending: PostgreSQL, Oracle and Snowflake sort nulls last;
    // MySQL, SQL Server and H2 first.
    let nulls_last_ascending = match engine {
        Some(SqlEngine::MySql | SqlEngine::SqlServer | SqlEngine::H2) => false,
        Some(SqlEngine::Postgres | SqlEngine::Oracle | SqlEngine::Snowflake) => true,
        _ => return Err("its engine's null placement is not known".into()),
    };
    order
        .exprs
        .iter()
        .map(|o| {
            let name = match &o.expr {
                SqlExpr::Identifier(i) => i.value.clone(),
                SqlExpr::CompoundIdentifier(parts) => {
                    parts.last().map(|i| i.value.clone()).unwrap_or_default()
                }
                other => return Err(format!("its order `{other}` is not a column")),
            };
            let field = fields
                .iter()
                .find(|f| f.eq_ignore_ascii_case(&name))
                .ok_or_else(|| format!("its order column `{name}` is not one of its fields"))?;
            let ascending = o.asc.unwrap_or(true);
            let nulls_first = o.nulls_first.unwrap_or(if ascending {
                !nulls_last_ascending
            } else {
                nulls_last_ascending
            });
            Ok(OrderKey {
                field: (*field).to_string(),
                ascending,
                nulls_first,
            })
        })
        .collect()
}

/// The order items putting the last arrival first, over the stage's `ekos_order_<n>` columns.
pub fn last_first(keys: &[OrderKey]) -> Vec<String> {
    keys.iter()
        .enumerate()
        .map(|(i, k)| {
            format!(
                "{} {} NULLS {}",
                q(&order_column(i + 1)),
                if k.ascending { "DESC" } else { "ASC" },
                // Reversed: what arrived first comes last.
                if k.nulls_first { "LAST" } else { "FIRST" }
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_by_is_read_with_the_engines_null_placement() {
        let k = source_order(
            "SELECT id, name FROM t ORDER BY t.ID, name DESC NULLS FIRST",
            Some(&SqlEngine::Postgres),
            &["id", "name"],
        )
        .unwrap();
        assert_eq!(
            k,
            vec![
                OrderKey {
                    field: "id".into(),
                    ascending: true,
                    nulls_first: false
                },
                OrderKey {
                    field: "name".into(),
                    ascending: false,
                    nulls_first: true
                },
            ]
        );
        let m = source_order(
            "SELECT id FROM t ORDER BY id",
            Some(&SqlEngine::MySql),
            &["id"],
        )
        .unwrap();
        assert!(m[0].nulls_first);
    }

    #[test]
    fn no_order_and_unreadable_orders_say_why() {
        let e = |sql: &str| source_order(sql, Some(&SqlEngine::MySql), &["id"]).unwrap_err();
        assert_eq!(
            e("select * from stg_capdev_levels"),
            "its query states no order"
        );
        assert!(e("SELECT id FROM t ORDER BY 1").contains("is not a column"));
        assert!(e("SELECT id FROM t ORDER BY other").contains("not one of its fields"));
        assert!(
            source_order("SELECT id FROM t ORDER BY id", None, &["id"])
                .unwrap_err()
                .contains("null placement")
        );
    }

    #[test]
    fn last_first_reverses_the_order_and_its_nulls() {
        let k = [
            OrderKey {
                field: "a".into(),
                ascending: true,
                nulls_first: true,
            },
            OrderKey {
                field: "b".into(),
                ascending: false,
                nulls_first: true,
            },
        ];
        assert_eq!(
            last_first(&k),
            vec![
                "\"ekos_order_1\" DESC NULLS LAST".to_string(),
                "\"ekos_order_2\" ASC NULLS LAST".to_string()
            ]
        );
    }
}
