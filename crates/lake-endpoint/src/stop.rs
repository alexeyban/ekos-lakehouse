//! Stopping a join. A task is stopped where it next waits, and DataFusion's joins evaluate their condition
//! over every pair of rows without waiting: a join of two large tables on `a < b` kept every worker busy
//! for minutes after its client was told it had been stopped. The condition is asked batch by batch, so
//! that is where it is looked at.

use datafusion::arrow::datatypes::{DataType, Schema};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::tree_node::{Transformed, TreeNode};
use datafusion::error::{DataFusionError, Result};
use datafusion::logical_expr::ColumnarValue;
use datafusion::physical_plan::coop::CooperativeExec;
use datafusion::physical_plan::joins::utils::JoinFilter;
use datafusion::physical_plan::joins::{
    CrossJoinExec, HashJoinExec, NestedLoopJoinExec, NestedLoopJoinExecBuilder, SortMergeJoinExec,
};
use datafusion::physical_plan::{ExecutionPlan, PhysicalExpr};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// An expression that is an error once the query is stopped.
#[derive(Debug)]
struct Until {
    of: Arc<dyn PhysicalExpr>,
    stop: CancellationToken,
}

impl PartialEq for Until {
    fn eq(&self, o: &Self) -> bool {
        self.of.eq(&o.of)
    }
}
impl Eq for Until {}
impl Hash for Until {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.of.hash(h);
    }
}
impl fmt::Display for Until {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.of.fmt(f)
    }
}

impl PhysicalExpr for Until {
    fn data_type(&self, s: &Schema) -> Result<DataType> {
        self.of.data_type(s)
    }
    fn nullable(&self, s: &Schema) -> Result<bool> {
        self.of.nullable(s)
    }
    fn evaluate(&self, b: &RecordBatch) -> Result<ColumnarValue> {
        if self.stop.is_cancelled() {
            return Err(DataFusionError::Execution("stopped".into()));
        }
        self.of.evaluate(b)
    }
    fn children(&self) -> Vec<&Arc<dyn PhysicalExpr>> {
        vec![&self.of]
    }
    fn with_new_children(
        self: Arc<Self>,
        mut c: Vec<Arc<dyn PhysicalExpr>>,
    ) -> Result<Arc<dyn PhysicalExpr>> {
        let of = c.pop().unwrap_or_else(|| self.of.clone());
        Ok(Arc::new(Until {
            of,
            stop: self.stop.clone(),
        }))
    }
    fn fmt_sql(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.of.fmt_sql(f)
    }
}

/// The plan, its joins' conditions ending with `stop`.
pub fn stoppable(
    plan: Arc<dyn ExecutionPlan>,
    stop: &CancellationToken,
) -> Result<Arc<dyn ExecutionPlan>> {
    let until = |f: &JoinFilter| {
        let of = Until {
            of: f.expression().clone(),
            stop: stop.clone(),
        };
        JoinFilter::new(
            Arc::new(of),
            f.column_indices().to_vec(),
            f.schema().clone(),
        )
    };
    // Between its batches a join's reader may not pause either; this makes it, now and then.
    let pausing = |p| Arc::new(CooperativeExec::new(p)) as Arc<dyn ExecutionPlan>;
    let out = plan.transform_up(|p| {
        if let Some(j) = p.downcast_ref::<NestedLoopJoinExec>() {
            let new = NestedLoopJoinExecBuilder::from(j).with_filter(j.filter().map(until));
            return Ok(Transformed::yes(pausing(Arc::new(new.build()?))));
        }
        if let Some(j) = p.downcast_ref::<HashJoinExec>() {
            let new = j.builder().with_filter(j.filter().map(until));
            return Ok(Transformed::yes(pausing(Arc::new(new.build()?))));
        }
        if p.is::<CrossJoinExec>() || p.is::<SortMergeJoinExec>() {
            return Ok(Transformed::yes(pausing(p)));
        }
        Ok(Transformed::no(p))
    })?;
    Ok(out.data)
}
