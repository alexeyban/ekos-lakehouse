//! Casts that lose something, kept as they are written. DataFusion 54.2 moves a cast from a column to the
//! literal it is compared with: `CAST(amount AS INTEGER) = 3` becomes `amount = 3.00`, which 3.40 is not.
//! The rows are gone without a word. A function in the cast's place is left alone.
//! Fixed upstream in DataFusion 56.0.0 (apache/datafusion#23095); drop this on the move to it.

use datafusion::arrow::compute::{CastOptions, cast_with_options};
use datafusion::arrow::datatypes::{DataType, TimeUnit};
use datafusion::common::DFSchema;
use datafusion::common::tree_node::Transformed;
use datafusion::config::ConfigOptions;
use datafusion::error::Result;
use datafusion::logical_expr::expr_rewriter::FunctionRewrite;
use datafusion::logical_expr::{
    ColumnarValue, Expr, ExprSchemable, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature,
    Volatility,
};
use datafusion::optimizer::analyzer::function_rewrite::ApplyFunctionRewrites;
use datafusion::prelude::SessionContext;
use std::sync::Arc;

pub type Rewrite = Arc<dyn FunctionRewrite + Send + Sync>;

#[derive(Debug, PartialEq, Eq, Hash)]
struct CastTo {
    to: DataType,
    /// `TRY_CAST`: what does not fit is null.
    safe: bool,
    signature: Signature,
}

impl ScalarUDFImpl for CastTo {
    fn name(&self) -> &str {
        "ekos_cast_to"
    }
    fn signature(&self) -> &Signature {
        &self.signature
    }
    fn return_type(&self, _: &[DataType]) -> Result<DataType> {
        Ok(self.to.clone())
    }
    fn invoke_with_args(&self, a: ScalarFunctionArgs) -> Result<ColumnarValue> {
        let how = CastOptions {
            safe: self.safe,
            ..Default::default()
        };
        let v = a.args[0].clone().into_array(a.number_rows)?;
        let v = cast_with_options(&v, &self.to, &how)?;
        Ok(ColumnarValue::Array(v))
    }
}

/// Two values of `from` may become one of `to`, among the types DataFusion does this with.
fn loses(from: &DataType, to: &DataType) -> bool {
    use DataType::{Decimal128, Timestamp};
    let fine = |u: &TimeUnit| match u {
        TimeUnit::Second => 0,
        TimeUnit::Millisecond => 3,
        TimeUnit::Microsecond => 6,
        TimeUnit::Nanosecond => 9,
    };
    match (from, to) {
        (Decimal128(_, s), Decimal128(_, t)) => t < s,
        (Decimal128(_, s), t) => *s > 0 && t.is_integer(),
        (Timestamp(a, _), Timestamp(b, _)) => fine(b) < fine(a),
        _ => false,
    }
}

#[derive(Debug)]
struct Kept;

impl FunctionRewrite for Kept {
    fn name(&self) -> &str {
        "ekos_kept_casts"
    }
    fn rewrite(&self, e: Expr, s: &DFSchema, _: &ConfigOptions) -> Result<Transformed<Expr>> {
        let (inner, to, safe) = match &e {
            Expr::Cast(c) => (&c.expr, c.field.data_type(), false),
            Expr::TryCast(c) => (&c.expr, c.field.data_type(), true),
            _ => return Ok(Transformed::no(e)),
        };
        if !loses(&inner.get_type(s)?, to) {
            return Ok(Transformed::no(e));
        }
        let f = ScalarUDF::new_from_impl(CastTo {
            to: to.clone(),
            safe,
            signature: Signature::any(1, Volatility::Immutable),
        });
        Ok(Transformed::yes(f.call(vec![inner.as_ref().clone()])))
    }
}

/// Adds the rule, after `first`, which see a cast before it does. It runs when every type is settled.
pub fn register(ctx: &SessionContext, mut first: Vec<Rewrite>) {
    first.push(Arc::new(Kept));
    ctx.add_analyzer_rule(Arc::new(ApplyFunctionRewrites::new(first)));
}
