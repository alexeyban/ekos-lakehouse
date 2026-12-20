//! A statement as it is written. sqlparser 0.62 takes everything after `IS [NOT] DISTINCT FROM` for its right
//! side: `a IS DISTINCT FROM b AND c` becomes `a IS DISTINCT FROM (b AND c)`. With three booleans there is no
//! error, and another answer.

use crate::session::queries_only;
use datafusion::error::{DataFusionError, Result};
use datafusion::prelude::{DataFrame, SessionContext};
use datafusion::sql::parser::Statement as Parsed;
use datafusion::sql::sqlparser::ast::{
    BinaryOperator, Expr, Statement, Value, VisitMut, VisitorMut,
};
use std::ops::ControlFlow;

struct Distinct;

impl VisitorMut for Distinct {
    type Break = ();
    fn post_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
        let not = matches!(e, Expr::IsNotDistinctFrom(..));
        let (Expr::IsDistinctFrom(_, right) | Expr::IsNotDistinctFrom(_, right)) = e else {
            return ControlFlow::Continue(());
        };
        // In brackets it would be `Nested`, and stays.
        let logical = |e: &Expr| {
            matches!(
                e,
                Expr::BinaryOp {
                    op: BinaryOperator::And | BinaryOperator::Or,
                    ..
                }
            )
        };
        if !logical(right) {
            return ControlFlow::Continue(());
        }
        let taken = |e: &mut Expr| std::mem::replace(e, Expr::Value(Value::Null.into()));
        let mut tree = taken(right);
        // The first operand of the chain is what was meant.
        let mut at = &mut tree;
        while let Expr::BinaryOp { left, .. } = at {
            if !logical(left) {
                let meant = Box::new(taken(left));
                let (Expr::IsDistinctFrom(of, _) | Expr::IsNotDistinctFrom(of, _)) = &mut *e else {
                    return ControlFlow::Continue(());
                };
                let of = Box::new(taken(of));
                **left = if not {
                    Expr::IsNotDistinctFrom(of, meant)
                } else {
                    Expr::IsDistinctFrom(of, meant)
                };
                break;
            }
            at = left;
        }
        *e = tree;
        ControlFlow::Continue(())
    }
}

pub fn as_written(s: &mut Statement) {
    let _ = s.visit(&mut Distinct);
}

/// The plan of one query; anything else is refused (see [`queries_only`]).
pub(crate) async fn query(ctx: &SessionContext, sql: &str) -> Result<DataFrame> {
    let state = ctx.state();
    let dialect = state.config_options().sql_parser.dialect;
    let mut s = state.sql_to_statement(sql, &dialect)?;
    if let Parsed::Statement(s) = &mut s {
        as_written(s);
    }
    let plan = state.statement_to_plan(s).await?;
    queries_only().verify_plan(&plan)?;
    ctx.execute_logical_plan(plan)
        .await
        .map_err(|e: DataFusionError| e)
}
