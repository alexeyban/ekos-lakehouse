//! Where DataFusion answers, and PostgreSQL gives another answer or an error. Each was found by asking
//! both the same question over the same rows (`tools/endpoint/ask.py`).

use crate::functions::{fail, function, returning};
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, Float64Array, IntervalMonthDayNanoArray, StringArray,
    TimestampMicrosecondArray, timezone::Tz,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::compute::kernels::numeric;
use datafusion::arrow::datatypes::{
    DataType, Field, Float64Type, IntervalMonthDayNano, IntervalMonthDayNanoType, IntervalUnit,
    TimeUnit, TimestampMicrosecondType,
};
use datafusion::common::DFSchema;
use datafusion::common::tree_node::Transformed;
use datafusion::config::ConfigOptions;
use datafusion::error::Result;
use datafusion::execution::FunctionRegistry;
use datafusion::logical_expr::expr::{AggregateFunction, Cast, WindowFunction};
use datafusion::logical_expr::expr_rewriter::FunctionRewrite;
use datafusion::logical_expr::planner::{ExprPlanner, PlannerResult, RawBinaryExpr};
use datafusion::logical_expr::{Expr, ExprSchemable, ScalarUDF, WindowFunctionDefinition};
use datafusion::prelude::SessionContext;
use datafusion::sql::sqlparser::ast::BinaryOperator;
use std::sync::Arc;

const MONTH_DAY_NANO: DataType = DataType::Interval(IntervalUnit::MonthDayNano);
const MICROS: DataType = DataType::Timestamp(TimeUnit::Microsecond, None);

type Kernel = fn(
    &dyn datafusion::arrow::array::Datum,
    &dyn datafusion::arrow::array::Datum,
) -> Result<ArrayRef, datafusion::arrow::error::ArrowError>;

/// Integers as PostgreSQL adds them: the wider type of the two, and out of it is an error. DataFusion
/// wraps around: `9223372036854775807 + 1` is a negative number there.
fn integers(name: &str, k: Kernel) -> Arc<ScalarUDF> {
    let wider = |t: &[DataType]| {
        Ok(if t.iter().all(|t| *t == DataType::Int16) {
            DataType::Int16
        } else if t.contains(&DataType::Int64) {
            DataType::Int64
        } else {
            DataType::Int32
        })
    };
    returning(name, wider, move |a, _| {
        let types: Vec<DataType> = a.iter().map(|a| a.data_type().clone()).collect();
        let t = wider(&types)?;
        let (l, r) = (cast(&a[0], &t)?, cast(&a[1], &t)?);
        k(&l, &r).or_else(|_| {
            let t = match t {
                DataType::Int64 => "bigint",
                DataType::Int32 => "integer",
                _ => "smallint",
            };
            fail(format!("{t} out of range"))
        })
    })
}

fn divide(a: &[ArrayRef], _: usize) -> Result<ArrayRef> {
    let (l, r) = (
        cast(&a[0], &DataType::Float64)?,
        cast(&a[1], &DataType::Float64)?,
    );
    let (l, r) = (
        l.as_primitive::<Float64Type>(),
        r.as_primitive::<Float64Type>(),
    );
    let out: Result<Float64Array> = l
        .iter()
        .zip(r)
        .map(|p| match p {
            (Some(_), Some(0.0)) => fail("division by zero"),
            (Some(l), Some(r)) => Ok(Some(l / r)),
            _ => Ok(None),
        })
        .collect();
    Ok(Arc::new(out?))
}

/// An interval a number of times. What is left of a month goes to days, and of a day to the time.
fn times(a: &[ArrayRef], _: usize) -> Result<ArrayRef> {
    let i = cast(&a[0], &MONTH_DAY_NANO)?;
    let n = cast(&a[1], &DataType::Float64)?;
    let (i, n) = (
        i.as_primitive::<IntervalMonthDayNanoType>(),
        n.as_primitive::<Float64Type>(),
    );
    const DAY: f64 = 86_400e9;
    let out: IntervalMonthDayNanoArray = i
        .iter()
        .zip(n)
        .map(|p| {
            let (i, n) = (p.0?, p.1?);
            let months = f64::from(i.months) * n;
            let days = f64::from(i.days) * n + months.fract() * 30.0;
            let nanos = i.nanoseconds as f64 * n + (days.fract() * DAY);
            Some(IntervalMonthDayNano::new(
                months.trunc() as i32,
                days.trunc() as i32,
                // PostgreSQL keeps microseconds.
                (nanos / 1e3).round() as i64 * 1000,
            ))
        })
        .collect();
    Ok(Arc::new(out))
}

#[derive(Debug)]
pub struct Arithmetic {
    add: Arc<ScalarUDF>,
    sub: Arc<ScalarUDF>,
    mul: Arc<ScalarUDF>,
    div: Arc<ScalarUDF>,
    times: Arc<ScalarUDF>,
}

impl ExprPlanner for Arithmetic {
    fn plan_binary_op(
        &self,
        e: RawBinaryExpr,
        schema: &DFSchema,
    ) -> Result<PlannerResult<RawBinaryExpr>> {
        let (Ok(l), Ok(r)) = (e.left.get_type(schema), e.right.get_type(schema)) else {
            return Ok(PlannerResult::Original(e));
        };
        let call = |f: &ScalarUDF, l, r| Ok(PlannerResult::Planned(f.call(vec![l, r])));
        let interval = |t: &DataType| matches!(t, DataType::Interval(_));
        let moment = |e: Expr| Expr::Cast(Cast::new(Box::new(e), MICROS));
        match e.op {
            BinaryOperator::Plus if l.is_signed_integer() && r.is_signed_integer() => {
                call(&self.add, e.left, e.right)
            }
            BinaryOperator::Minus if l.is_signed_integer() && r.is_signed_integer() => {
                call(&self.sub, e.left, e.right)
            }
            BinaryOperator::Multiply if l.is_signed_integer() && r.is_signed_integer() => {
                call(&self.mul, e.left, e.right)
            }
            BinaryOperator::Divide
                if (l.is_floating() && r.is_numeric()) || (r.is_floating() && l.is_numeric()) =>
            {
                call(&self.div, e.left, e.right)
            }
            // Four digits more than the dividend's is what DataFusion gives: 0.3333 for `1 / 3.0`.
            BinaryOperator::Divide if l.is_decimal() || (r.is_decimal() && l.is_integer()) => {
                let scale = match l {
                    DataType::Decimal128(_, s) => s.max(12),
                    _ => 12,
                };
                let to = DataType::Decimal128(38, scale);
                let left = Expr::Cast(Cast::new(Box::new(e.left), to));
                Ok(PlannerResult::Original(RawBinaryExpr { left, ..e }))
            }
            BinaryOperator::Multiply if interval(&l) && r.is_numeric() => {
                call(&self.times, e.left, e.right)
            }
            BinaryOperator::Multiply if interval(&r) && l.is_numeric() => {
                call(&self.times, e.right, e.left)
            }
            // A day and an interval are a moment; DataFusion keeps the day and drops the hours.
            BinaryOperator::Plus | BinaryOperator::Minus
                if l == DataType::Date32 && interval(&r) =>
            {
                let left = moment(e.left);
                Ok(PlannerResult::Original(RawBinaryExpr { left, ..e }))
            }
            BinaryOperator::Plus if interval(&l) && r == DataType::Date32 => {
                let right = moment(e.right);
                Ok(PlannerResult::Original(RawBinaryExpr { right, ..e }))
            }
            _ => Ok(PlannerResult::Original(e)),
        }
    }
}

/// `sum` of `bigint` is a `numeric`. DataFusion adds in 64 bits and wraps around.
#[derive(Debug)]
struct Sums;

impl FunctionRewrite for Sums {
    fn name(&self) -> &str {
        "ekos_postgres_sums"
    }
    fn rewrite(&self, e: Expr, s: &DFSchema, _: &ConfigOptions) -> Result<Transformed<Expr>> {
        let wide = |args: &mut [Expr]| -> Result<bool> {
            let [a] = args else { return Ok(false) };
            if !matches!(a.get_type(s)?, DataType::Int64 | DataType::UInt64) {
                return Ok(false);
            }
            let to = DataType::Decimal128(20, 0);
            *a = Expr::Cast(Cast::new(Box::new(std::mem::take(a)), to));
            Ok(true)
        };
        match e {
            Expr::AggregateFunction(AggregateFunction { func, mut params }) => {
                let done = func.name() == "sum" && wide(&mut params.args)?;
                let e = Expr::AggregateFunction(AggregateFunction { func, params });
                Ok(Transformed::new_transformed(e, done))
            }
            Expr::WindowFunction(w) => {
                let WindowFunction { fun, mut params } = *w;
                let sum =
                    matches!(&fun, WindowFunctionDefinition::AggregateUDF(f) if f.name() == "sum");
                let done = sum && wide(&mut params.args)?;
                let e = Expr::WindowFunction(Box::new(WindowFunction { fun, params }));
                Ok(Transformed::new_transformed(e, done))
            }
            e => Ok(Transformed::no(e)),
        }
    }
}

/// A `double precision` as PostgreSQL writes it: the shortest digits that read back, with an exponent
/// below 1e-4 and from 1e15.
fn float(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let e = format!("{v:e}");
    let (digits, exponent) = e.split_once('e').unwrap_or((&e, "0"));
    let x: i32 = exponent.parse().unwrap_or(0);
    if v == 0.0 || (-4..15).contains(&x) {
        format!("{v}")
    } else {
        let sign = if x < 0 { '-' } else { '+' };
        format!("{digits}e{sign}{:02}", x.abs())
    }
}

fn interval(v: IntervalMonthDayNano) -> String {
    let mut out: Vec<String> = vec![];
    let (years, months) = (v.months / 12, v.months % 12);
    // After a negative part a positive one says so.
    let mut before = false;
    for (n, name) in [(years, "year"), (months, "mon"), (v.days, "day")] {
        if n != 0 {
            let plus = if before && n > 0 { "+" } else { "" };
            let s = if n == 1 { "" } else { "s" };
            out.push(format!("{plus}{n} {name}{s}"));
            before = n < 0;
        }
    }
    let us = v.nanoseconds / 1000;
    if us != 0 || out.is_empty() {
        let sign = match (us < 0, before) {
            (true, _) => "-",
            (false, true) => "+",
            _ => "",
        };
        let us = us.unsigned_abs();
        let (s, f) = (us / 1_000_000, us % 1_000_000);
        let mut t = format!("{sign}{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
        if f != 0 {
            t.push_str(format!(".{f:06}").trim_end_matches('0'));
        }
        out.push(t);
    }
    out.join(" ")
}

fn text(a: &[ArrayRef], n: usize) -> Result<ArrayRef> {
    let a = &a[0];
    let out: StringArray = match a.data_type() {
        DataType::Float32 => {
            let a = a.as_primitive::<datafusion::arrow::datatypes::Float32Type>();
            // Through its own shortest digits, not those of the same number in 64 bits.
            a.iter()
                .map(|v| v.map(|v| float(v.to_string().parse().unwrap_or(f64::from(v)))))
                .collect()
        }
        DataType::Float64 => {
            let a = a.as_primitive::<Float64Type>();
            a.iter().map(|v| v.map(float)).collect()
        }
        DataType::Interval(_) | DataType::Duration(_) => {
            let a = cast(a, &MONTH_DAY_NANO)?;
            let a = a.as_primitive::<IntervalMonthDayNanoType>();
            a.iter().map(|v| v.map(interval)).collect()
        }
        DataType::Timestamp(_, zone) => {
            let end = if zone.is_some() { "+00" } else { "" };
            let a = cast(a, &MICROS)?;
            let a = a.as_primitive::<TimestampMicrosecondType>();
            (0..n)
                .map(|i| {
                    if a.is_null(i) {
                        return Ok(None);
                    }
                    let Some(t) = chrono::DateTime::from_timestamp_micros(a.value(i)) else {
                        return fail("timestamp out of range");
                    };
                    let t = t.format("%Y-%m-%d %H:%M:%S%.6f").to_string();
                    let t = t.trim_end_matches('0').trim_end_matches('.');
                    Ok(Some(format!("{t}{end}")))
                })
                .collect::<Result<_>>()?
        }
        t => return fail(format!("{t} as text is not supported")),
    };
    Ok(Arc::new(out))
}

/// To the nearest whole number: a `numeric`'s half away from zero, a float's to the even one.
fn whole(a: &[ArrayRef], _: usize) -> Result<ArrayRef> {
    let d = a[0].data_type();
    if d.is_floating() {
        let a = cast(&a[0], &DataType::Float64)?;
        let a = a.as_primitive::<Float64Type>();
        let out: Float64Array = a.iter().map(|v| v.map(f64::round_ties_even)).collect();
        return Ok(Arc::new(out));
    }
    // Arrow rounds half away when a decimal loses its scale.
    Ok(cast(&a[0], &DataType::Decimal128(38, 0))?)
}

#[derive(Debug)]
struct Casts {
    text: Arc<ScalarUDF>,
    whole: Arc<ScalarUDF>,
}

impl FunctionRewrite for Casts {
    fn name(&self) -> &str {
        "ekos_postgres_casts"
    }
    fn rewrite(&self, e: Expr, s: &DFSchema, _: &ConfigOptions) -> Result<Transformed<Expr>> {
        // Halves of a float go to the even number.
        if let Expr::ScalarFunction(f) = &e
            && f.func.name() == "round"
            && let [a] = f.args.as_slice()
            && a.get_type(s)?.is_floating()
        {
            return Ok(Transformed::yes(self.whole.call(vec![a.clone()])));
        }
        let Expr::Cast(c) = &e else {
            return Ok(Transformed::no(e));
        };
        let (from, to) = (c.expr.get_type(s)?, c.field.data_type());
        let inner = || vec![c.expr.as_ref().clone()];
        let written = matches!(
            from,
            DataType::Timestamp(..) | DataType::Interval(_) | DataType::Duration(_)
        ) || from.is_floating();
        if written
            && matches!(
                to,
                DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View
            )
        {
            let t = self.text.call(inner());
            return Ok(Transformed::yes(if *to == DataType::Utf8 {
                t
            } else {
                Expr::Cast(Cast::new(Box::new(t), to.clone()))
            }));
        }
        let part = from.is_floating() || matches!(from, DataType::Decimal128(_, s) if s > 0);
        if part && to.is_integer() {
            let w = self.whole.call(inner());
            return Ok(Transformed::yes(Expr::Cast(Cast::new(
                Box::new(w),
                to.clone(),
            ))));
        }
        Ok(Transformed::no(e))
    }
}

/// `AT TIME ZONE`: a moment becomes the zone's clock time, and a clock time the moment it is there.
/// DataFusion changes the type's zone alone, and the hour a person reads stays the same.
fn at_zone(a: &[ArrayRef], n: usize) -> Result<ArrayRef> {
    use chrono::{DateTime, Offset, TimeZone};
    let zone = cast(&a[1], &DataType::Utf8)?;
    let zone = zone.as_string::<i32>();
    let of_moment = matches!(
        a[0].data_type(),
        DataType::Timestamp(_, Some(_)) | DataType::Date32
    );
    let t = cast(&a[0], &MICROS)?;
    let t = t.as_primitive::<TimestampMicrosecondType>();
    let out: TimestampMicrosecondArray = (0..n)
        .map(|i| {
            if t.is_null(i) || zone.is_null(i) {
                return Ok(None);
            }
            let name = zone.value(i);
            let Ok(z) = name.parse::<Tz>() else {
                return fail(format!("time zone \"{name}\" not recognized"));
            };
            let Some(v) = DateTime::from_timestamp_micros(t.value(i)) else {
                return fail("timestamp out of range");
            };
            let clock = v.naive_utc();
            let offset = if of_moment {
                z.offset_from_utc_datetime(&clock).fix().local_minus_utc()
            } else {
                // An hour that is there twice is read in standard time, and one that is skipped by the
                // offset before it, as PostgreSQL does.
                let local = |c: &_| z.offset_from_local_datetime(c);
                let found = local(&clock)
                    .latest()
                    .or_else(|| local(&(clock - chrono::TimeDelta::hours(3))).latest());
                let Some(o) = found else {
                    return fail("timestamp out of range");
                };
                -o.fix().local_minus_utc()
            };
            Ok(Some(t.value(i) + i64::from(offset) * 1_000_000))
        })
        .collect::<Result<_>>()?;
    Ok(if of_moment {
        Arc::new(out)
    } else {
        Arc::new(out.with_timezone("+00:00"))
    })
}

pub fn register(ctx: &SessionContext) -> Result<()> {
    let zoned = DataType::Timestamp(TimeUnit::Microsecond, Some("+00:00".into()));
    let at = returning(
        "ekos_at_zone",
        move |t| match t {
            [DataType::Timestamp(_, Some(_)) | DataType::Date32, _] => Ok(MICROS),
            [DataType::Timestamp(_, None), _] => Ok(zoned.clone()),
            _ => datafusion::common::plan_err!("AT TIME ZONE is for a timestamp"),
        },
        at_zone,
    );
    ctx.register_udf(at.as_ref().clone());
    let one = |t: DataType| move |_: &[DataType]| Ok(t.clone());
    let arithmetic = Arithmetic {
        add: integers("ekos_add", numeric::add),
        sub: integers("ekos_subtract", numeric::sub),
        mul: integers("ekos_multiply", numeric::mul),
        div: returning("ekos_divide", one(DataType::Float64), divide),
        times: returning("ekos_interval_times", one(MONTH_DAY_NANO), times),
    };
    {
        let state = ctx.state_ref();
        let mut state = state.write();
        state.register_expr_planner(Arc::new(arithmetic))?;
        state.register_function_rewrite(Arc::new(Sums))?;
        for (name, also) in [("var_samp", "variance"), ("bool_and", "every")] {
            let f = state.udaf(name)?;
            state.register_udaf(Arc::new(f.as_ref().clone().with_aliases([also])))?;
        }
    }
    let casts = Casts {
        text: returning("ekos_text", one(DataType::Utf8), text),
        whole: returning(
            "ekos_whole",
            |t| {
                Ok(if t[0].is_floating() {
                    DataType::Float64
                } else {
                    DataType::Decimal128(38, 0)
                })
            },
            whole,
        ),
    };
    ekos_lakehouse_engine::casts::register(ctx, vec![Arc::new(casts)]);
    // As a value DataFusion's is a list; in PostgreSQL it is rows. `FROM generate_series(…)` stays.
    ctx.deregister_udf("generate_series");
    ctx.deregister_udf("range");
    function(ctx, "sign", DataType::Float64, |a, _| {
        let a = cast(&a[0], &DataType::Float64)?;
        let a = a.as_primitive::<Float64Type>();
        let sign = |v: f64| if v == 0.0 { 0.0 } else { v.signum() };
        let out: Float64Array = a.iter().map(|v| v.map(sign)).collect();
        Ok(Arc::new(out))
    });
    Ok(())
}

/// The type a column is sent as: PostgreSQL has no unsigned numbers, and counts in `bigint`.
pub fn sent(f: &Field) -> Field {
    let t = match f.data_type() {
        DataType::UInt64 | DataType::UInt32 => DataType::Int64,
        DataType::UInt16 => DataType::Int32,
        DataType::UInt8 | DataType::Int8 => DataType::Int16,
        // `1e3` is one digit and three zeros to DataFusion.
        DataType::Decimal128(p, s) if *s < 0 => {
            DataType::Decimal128((i32::from(*p) - i32::from(*s)).min(38) as u8, 0)
        }
        t => t.clone(),
    };
    // After a name that is there twice comes what told the two apart.
    let name = f
        .name()
        .split(crate::names::APART)
        .next()
        .unwrap_or_default();
    Field::new(name, t, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_as_postgresql_writes_them() {
        for (v, t) in [
            (100.0, "100"),
            (0.1, "0.1"),
            (1e20, "1e+20"),
            (1.5e-7, "1.5e-07"),
            (123_456_789_012_345.0, "123456789012345"),
            (1e15, "1e+15"),
            (0.0001, "0.0001"),
            (-0.0, "-0"),
            (f64::NEG_INFINITY, "-Infinity"),
        ] {
            assert_eq!(float(v), t);
        }
        let i = |m, d, us: i64| interval(IntervalMonthDayNano::new(m, d, us * 1000));
        assert_eq!(i(0, 1, 7_200_000_000), "1 day 02:00:00");
        assert_eq!(i(14, -3, 1_500_000), "1 year 2 mons -3 days +00:00:01.5");
        assert_eq!(i(0, 0, 0), "00:00:00");
        assert_eq!(i(0, 0, -1), "-00:00:00.000001");
    }
}
