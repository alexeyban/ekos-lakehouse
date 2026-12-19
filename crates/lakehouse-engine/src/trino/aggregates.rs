//! `sum` and `avg` with Trino's result types: `sum` of integers is a `bigint` that overflows with an error,
//! `sum(decimal(p, s))` is `decimal(38, s)`, `avg(decimal(p, s))` is `decimal(p, s)` rounded half up.

use super::arithmetic::{divide, fits};
use super::untyped;
use datafusion::arrow::array::{Array, ArrayRef, AsArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{
    DataType, Decimal128Type, Field, FieldRef, Float64Type, Int64Type, i256,
};
use datafusion::error::{DataFusionError, Result};
use datafusion::logical_expr::function::{AccumulatorArgs, StateFieldsArgs};
use datafusion::logical_expr::{
    Accumulator, AggregateUDF, AggregateUDFImpl, Signature, Volatility,
};
use datafusion::scalar::ScalarValue;
use std::sync::Arc;

#[derive(Debug, PartialEq, Eq, Hash)]
struct Total {
    avg: bool,
    signature: Signature,
}

/// What the running total is kept in.
fn kept_as(out: &DataType, input: &DataType) -> DataType {
    match (out, input) {
        (DataType::Float64 | DataType::Float32, _) => DataType::Float64,
        (_, DataType::Decimal128(_, s)) => DataType::Decimal128(38, *s),
        _ => DataType::Decimal128(38, 0),
    }
}

impl AggregateUDFImpl for Total {
    fn name(&self) -> &str {
        if self.avg { "ekos_avg" } else { "ekos_sum" }
    }

    fn signature(&self) -> &Signature {
        &self.signature
    }

    fn return_type(&self, t: &[DataType]) -> Result<DataType> {
        Ok(match (&t[0], self.avg) {
            (DataType::Decimal128(p, s), true) => DataType::Decimal128(*p, *s),
            (DataType::Decimal128(_, s), false) => DataType::Decimal128(38, *s),
            (DataType::Float32, _) => DataType::Float32,
            (DataType::Float64, _) => DataType::Float64,
            (t, true) if t.is_integer() => DataType::Float64,
            (t, false) if t.is_integer() => DataType::Int64,
            (t, _) => return untyped(format!("cannot add up {t}")),
        })
    }

    fn accumulator(&self, a: AccumulatorArgs) -> Result<Box<dyn Accumulator>> {
        let input = a.expr_fields[0].data_type();
        if a.is_distinct {
            return untyped("a DISTINCT sum or average: select the distinct values first");
        }
        let out = a.return_field.data_type().clone();
        Ok(Box::new(Running {
            kept: kept_as(&out, input),
            out,
            avg: self.avg,
            exact: 0,
            float: 0.0,
            count: 0,
        }))
    }

    fn state_fields(&self, a: StateFieldsArgs) -> Result<Vec<FieldRef>> {
        let kept = kept_as(a.return_field.data_type(), a.input_fields[0].data_type());
        Ok(vec![
            Arc::new(Field::new(format!("{}_total", a.name), kept, true)),
            Arc::new(Field::new(
                format!("{}_count", a.name),
                DataType::Int64,
                true,
            )),
        ])
    }
}

#[derive(Debug)]
struct Running {
    kept: DataType,
    out: DataType,
    avg: bool,
    exact: i128,
    float: f64,
    count: i64,
}

impl Running {
    fn add(&mut self, a: &ArrayRef, sign: i128) -> Result<()> {
        let a = cast(a, &self.kept)?;
        match self.kept {
            DataType::Float64 => {
                for v in a.as_primitive::<Float64Type>().iter().flatten() {
                    self.float += v * sign as f64;
                }
            }
            _ => {
                for v in a.as_primitive::<Decimal128Type>().iter().flatten() {
                    self.exact = self
                        .exact
                        .checked_add(sign * v)
                        .ok_or_else(|| self.overflow())?;
                }
            }
        }
        Ok(())
    }

    fn overflow(&self) -> DataFusionError {
        DataFusionError::Execution(format!("{} overflow in a sum", self.out))
    }
}

impl Accumulator for Running {
    fn update_batch(&mut self, v: &[ArrayRef]) -> Result<()> {
        self.count += (v[0].len() - v[0].null_count()) as i64;
        self.add(&v[0], 1)
    }

    fn retract_batch(&mut self, v: &[ArrayRef]) -> Result<()> {
        self.count -= (v[0].len() - v[0].null_count()) as i64;
        self.add(&v[0], -1)
    }

    /// Exact totals only: taking a float out again would leave its rounding behind.
    fn supports_retract_batch(&self) -> bool {
        self.kept != DataType::Float64
    }

    fn merge_batch(&mut self, s: &[ArrayRef]) -> Result<()> {
        let counts = s[1].as_primitive::<Int64Type>();
        self.count += counts.iter().flatten().sum::<i64>();
        self.add(&s[0], 1)
    }

    fn state(&mut self) -> Result<Vec<ScalarValue>> {
        let total = match &self.kept {
            DataType::Float64 => ScalarValue::Float64(Some(self.float)),
            DataType::Decimal128(p, s) => {
                let v = fits(i256::from_i128(self.exact), *p).ok_or_else(|| self.overflow())?;
                ScalarValue::Decimal128(Some(v), *p, *s)
            }
            t => return untyped(format!("internal: a total kept as {t}")),
        };
        Ok(vec![total, ScalarValue::Int64(Some(self.count))])
    }

    fn evaluate(&mut self) -> Result<ScalarValue> {
        if self.count == 0 {
            return ScalarValue::try_from(&self.out);
        }
        let n = self.count as f64;
        Ok(match &self.out {
            DataType::Decimal128(p, s) => {
                let total = i256::from_i128(self.exact);
                let v = if self.avg {
                    divide(total, i256::from_i128(i128::from(self.count)))
                } else {
                    Some(total)
                };
                let v = v.and_then(|v| fits(v, *p)).ok_or_else(|| self.overflow())?;
                ScalarValue::Decimal128(Some(v), *p, *s)
            }
            DataType::Int64 => ScalarValue::Int64(Some(
                i64::try_from(self.exact).map_err(|_| self.overflow())?,
            )),
            t => {
                let v = if self.avg { self.float / n } else { self.float };
                if *t == DataType::Float32 {
                    ScalarValue::Float32(Some(v as f32))
                } else {
                    ScalarValue::Float64(Some(v))
                }
            }
        })
    }

    fn size(&self) -> usize {
        std::mem::size_of_val(self)
    }
}

pub fn functions() -> Vec<AggregateUDF> {
    [false, true]
        .map(|avg| {
            AggregateUDF::new_from_impl(Total {
                avg,
                signature: Signature::any(1, Volatility::Immutable),
            })
        })
        .into()
}
