//! `date_diff` and `date_add`: whole units between two times, months clamped to their last day.

use super::{fail, function, untyped};
use datafusion::arrow::array::{Array, ArrayRef, AsArray, Int64Array, TimestampMicrosecondArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Int64Type, TimeUnit, TimestampMicrosecondType};
use datafusion::error::Result;
use datafusion::logical_expr::ScalarUDF;
use std::sync::Arc;

const DAY: i64 = 86_400_000_000;

enum Unit {
    Micros(i64),
    Months(i64),
}

fn unit(name: &str) -> Option<Unit> {
    Some(match name {
        "second" => Unit::Micros(1_000_000),
        "minute" => Unit::Micros(60_000_000),
        "hour" => Unit::Micros(3_600_000_000),
        "day" => Unit::Micros(DAY),
        "week" => Unit::Micros(7 * DAY),
        "month" => Unit::Months(1),
        "quarter" => Unit::Months(3),
        "year" => Unit::Months(12),
        _ => return None,
    })
}

fn add_months(us: i64, n: i64) -> Option<i64> {
    let (days, rest) = (us.div_euclid(DAY), us.rem_euclid(DAY));
    let (y, m, d) = crate::text::civil(days);
    let at = (y * 12 + i64::from(m) - 1).checked_add(n)?;
    let (y, m) = (at.div_euclid(12), at.rem_euclid(12) as u32 + 1);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    crate::text::days(y, m, d.min(last))
        .checked_mul(DAY)?
        .checked_add(rest)
}

/// Whole units from `a` to `b`, negative when `b` is earlier.
fn diff(u: &Unit, a: i64, b: i64) -> Option<i64> {
    match u {
        Unit::Micros(n) => Some(b.checked_sub(a)? / n),
        Unit::Months(n) => {
            let ((y1, m1, _), (y2, m2, _)) = (
                crate::text::civil(a.div_euclid(DAY)),
                crate::text::civil(b.div_euclid(DAY)),
            );
            let mut months = (y2 - y1) * 12 + i64::from(m2) - i64::from(m1);
            let at = add_months(a, months)?;
            if b >= a && at > b {
                months -= 1;
            } else if b < a && at < b {
                months += 1;
            }
            Some(months / n)
        }
    }
}

/// The start of `unit`, a week's being Monday.
fn trunc(name: &str, t: i64) -> Option<i64> {
    let day = t.div_euclid(DAY);
    let (y, m, _) = crate::text::civil(day);
    let start = |y, m| crate::text::days(y, m, 1) * DAY;
    Some(match name {
        "second" => t - t.rem_euclid(1_000_000),
        "minute" => t - t.rem_euclid(60_000_000),
        "hour" => t - t.rem_euclid(3_600_000_000),
        "day" => day * DAY,
        // 1970-01-01 was a Thursday.
        "week" => (day - (day + 3).rem_euclid(7)) * DAY,
        "month" => start(y, m),
        "quarter" => start(y, (m - 1) / 3 * 3 + 1),
        "year" => start(y, 1),
        _ => return None,
    })
}

/// The unit, the same on every row (the dialect writes a literal).
fn unit_of(a: &ArrayRef) -> Result<Unit> {
    let a = cast(a, &DataType::Utf8)?;
    let a = a.as_string::<i32>();
    let name = if a.is_empty() || a.is_null(0) {
        "day"
    } else {
        a.value(0)
    };
    unit(name).map_or_else(|| fail(format!("'{name}' is not a date unit")), Ok)
}

fn micros(a: &ArrayRef) -> Result<TimestampMicrosecondArray> {
    let t = match a.data_type() {
        DataType::Timestamp(_, z) => DataType::Timestamp(TimeUnit::Microsecond, z.clone()),
        _ => DataType::Timestamp(TimeUnit::Microsecond, None),
    };
    Ok(cast(a, &t)?
        .as_primitive::<TimestampMicrosecondType>()
        .clone())
}

fn is_time(t: &DataType) -> bool {
    matches!(
        t,
        DataType::Date32 | DataType::Timestamp(..) | DataType::Null
    )
}

pub fn functions() -> Vec<ScalarUDF> {
    vec![
        // Of a date, a date; DataFusion makes it a timestamp.
        function(
            "ekos_date_trunc",
            |t| match t {
                [u, t] if u.is_string() && is_time(t) => Ok(t.clone()),
                _ => untyped("date_trunc takes a unit and a date or timestamp"),
            },
            |args, out| {
                let u = cast(&args[0], &DataType::Utf8)?;
                let u = u.as_string::<i32>();
                let at = micros(&args[1])?;
                if at.is_empty() {
                    return Ok(cast(&at, out)?);
                }
                let name = u.value(0);
                if trunc(name, 0).is_none() {
                    return fail(format!("'{name}' is not a date unit"));
                }
                let zone = match out {
                    DataType::Timestamp(_, z) => z.clone(),
                    _ => None,
                };
                let v = at.iter().map(|t| trunc(name, t?));
                let v = v
                    .collect::<TimestampMicrosecondArray>()
                    .with_timezone_opt(zone);
                Ok(cast(&v, out)?)
            },
        ),
        function(
            "ekos_date_diff",
            |t| match t {
                [u, a, b] if u.is_string() && is_time(a) && is_time(b) => Ok(DataType::Int64),
                _ => untyped("date_diff takes a unit and two dates or timestamps"),
            },
            |args, _| {
                let u = unit_of(&args[0])?;
                let (a, b) = (micros(&args[1])?, micros(&args[2])?);
                let v = a.iter().zip(&b).map(|(a, b)| diff(&u, a?, b?));
                Ok(Arc::new(v.collect::<Int64Array>()))
            },
        ),
        function(
            "ekos_date_add",
            |t| match t {
                [u, n, t] if u.is_string() && n.is_integer() && is_time(t) => Ok(t.clone()),
                _ => untyped("date_add takes a unit, a whole number and a date or timestamp"),
            },
            |args, out| {
                let u = unit_of(&args[0])?;
                let n = cast(&args[1], &DataType::Int64)?;
                let at = micros(&args[2])?;
                let mut v = Vec::with_capacity(at.len());
                for (n, t) in n.as_primitive::<Int64Type>().iter().zip(&at) {
                    v.push(match (n, t) {
                        (Some(n), Some(t)) => {
                            let r = match u {
                                Unit::Micros(m) => m.checked_mul(n).and_then(|d| t.checked_add(d)),
                                Unit::Months(m) => m.checked_mul(n).and_then(|d| add_months(t, d)),
                            };
                            match r {
                                Some(r) => Some(r),
                                None => return fail("date_add: out of range"),
                            }
                        }
                        _ => None,
                    });
                }
                let zone = match out {
                    DataType::Timestamp(_, z) => z.clone(),
                    _ => None,
                };
                let a = TimestampMicrosecondArray::from(v).with_timezone_opt(zone);
                Ok(cast(&a, out)?)
            },
        ),
    ]
}
