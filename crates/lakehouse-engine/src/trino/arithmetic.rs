//! `+ - * / %`, rounding: exact, with Trino's result types, and an error where Trino has one
//! (DataFusion wraps an integer overflow).

use super::{fail, function, untyped};
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, Decimal128Array, Float32Array, Float64Array, Int32Array, Int64Array,
    new_null_array,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{
    DataType, Decimal128Type, Float64Type, Int32Type, Int64Type, i256,
};
use datafusion::error::Result;
use datafusion::logical_expr::ScalarUDF;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

/// A number's decimal precision and scale; `None` for a floating-point type.
fn decimal_of(t: &DataType) -> Result<Option<(i32, i32)>> {
    Ok(match t {
        DataType::Int8 | DataType::Int16 | DataType::Int32 => Some((10, 0)),
        DataType::Int64 => Some((19, 0)),
        DataType::Decimal128(p, s) if *s >= 0 => Some((i32::from(*p), i32::from(*s))),
        DataType::Float32 | DataType::Float64 => None,
        t => return untyped(format!("arithmetic on {t}: cast it to a number first")),
    })
}

/// Trino's result type. Checked against 1,445 combinations recorded from Trino 483.
pub fn binary_type(op: Op, a: &DataType, b: &DataType) -> Result<DataType> {
    if a.is_null() || b.is_null() {
        return binary_type(
            op,
            if a.is_null() { b } else { a },
            if b.is_null() { a } else { b },
        )
        .or(Ok(DataType::Null));
    }
    let (x, y) = (decimal_of(a)?, decimal_of(b)?);
    let (Some((p1, s1)), Some((p2, s2))) = (x, y) else {
        let single = |t: &DataType| *t == DataType::Float32;
        let both = single(a) && single(b);
        return Ok(if both {
            DataType::Float32
        } else {
            DataType::Float64
        });
    };
    if a.is_integer() && b.is_integer() {
        let wide = [a, b].contains(&&DataType::Int64);
        return Ok(if wide {
            DataType::Int64
        } else {
            DataType::Int32
        });
    }
    let whole = (p1 - s1).max(p2 - s2);
    let (mut p, mut s) = match op {
        Op::Add | Op::Sub => (whole + s1.max(s2) + 1, s1.max(s2)),
        Op::Mul => (p1 + p2, s1 + s2),
        Op::Div => {
            let s = (s1 + p2 + 1).max(6);
            (p1 - s1 + s2 + s, s)
        }
        Op::Mod => ((p1 - s1).min(p2 - s2) + s1.max(s2), s1.max(s2)),
    };
    if p > 38 {
        s = match op {
            Op::Add | Op::Sub => s.min((38 - whole).max(0)),
            Op::Mul | Op::Div => (38 - (p - s)).max(s.min(6)),
            Op::Mod => s,
        };
        p = 38;
    }
    Ok(DataType::Decimal128(p as u8, s as i8))
}

pub(super) fn pow10(n: i32) -> Option<i256> {
    i256::from_i128(10).checked_pow(u32::try_from(n).ok()?)
}

/// `n / d`, half away from zero.
pub(super) fn divide(n: i256, d: i256) -> Option<i256> {
    let (q, r) = (n.checked_div(d)?, n.checked_rem(d)?);
    let twice = r.checked_abs()?.checked_mul(i256::from_i128(2))?;
    if twice < d.checked_abs()? {
        return Some(q);
    }
    let one = i256::from_i128(if n.is_negative() == d.is_negative() {
        1
    } else {
        -1
    });
    q.checked_add(one)
}

/// `v` at scale `from`, at scale `to`.
pub(super) fn rescale(v: i256, from: i32, to: i32) -> Option<i256> {
    if to >= from {
        v.checked_mul(pow10(to - from)?)
    } else {
        divide(v, pow10(from - to)?)
    }
}

/// A value of `decimal(p, …)`, or `None` when it has more digits.
pub(super) fn fits(v: i256, p: u8) -> Option<i128> {
    let v = v.to_i128()?;
    (v.unsigned_abs() < 10u128.pow(u32::from(p))).then_some(v)
}

fn unscaled(a: &ArrayRef) -> Result<(Decimal128Array, i32)> {
    let (p, s) = match decimal_of(a.data_type())? {
        Some(x) => x,
        None => return fail("internal: a float in decimal arithmetic"),
    };
    let t = DataType::Decimal128(p as u8, s as i8);
    Ok((cast(a, &t)?.as_primitive::<Decimal128Type>().clone(), s))
}

fn decimal(op: Op, a: i128, s1: i32, b: i128, s2: i32, s: i32) -> Option<i256> {
    let (a, b) = (i256::from_i128(a), i256::from_i128(b));
    let wide = s1.max(s2);
    let both = || Some((rescale(a, s1, wide)?, rescale(b, s2, wide)?));
    match op {
        Op::Add => both().and_then(|(a, b)| rescale(a.checked_add(b)?, wide, s)),
        Op::Sub => both().and_then(|(a, b)| rescale(a.checked_sub(b)?, wide, s)),
        Op::Mod => both().and_then(|(a, b)| rescale(a.checked_rem(b)?, wide, s)),
        Op::Mul => rescale(a.checked_mul(b)?, s1 + s2, s),
        // a/10^s1 ÷ b/10^s2 at scale s.
        Op::Div => {
            let shift = s - s1 + s2;
            if shift >= 0 {
                divide(a.checked_mul(pow10(shift)?)?, b)
            } else {
                divide(a, b.checked_mul(pow10(-shift)?)?)
            }
        }
    }
}

fn integer(op: Op, a: i64, b: i64) -> Option<i64> {
    match op {
        Op::Add => a.checked_add(b),
        Op::Sub => a.checked_sub(b),
        Op::Mul => a.checked_mul(b),
        Op::Div => a.checked_div(b),
        Op::Mod => a.checked_rem(b),
    }
}

fn symbol(op: Op) -> char {
    match op {
        Op::Add => '+',
        Op::Sub => '-',
        Op::Mul => '*',
        Op::Div => '/',
        Op::Mod => '%',
    }
}

fn binary(op: Op, args: &[ArrayRef], out: &DataType) -> Result<ArrayRef> {
    let (a, b) = (&args[0], &args[1]);
    let n = a.len();
    if a.data_type().is_null() || b.data_type().is_null() {
        return Ok(new_null_array(out, n));
    }
    let zero = |z: bool| -> Result<()> {
        if z && matches!(op, Op::Div | Op::Mod) {
            return fail("Division by zero");
        }
        Ok(())
    };
    let range = |x: String, y: String| format!("{out} overflow: {x} {} {y}", symbol(op));
    Ok(match out {
        DataType::Int32 | DataType::Int64 => {
            let (a, b) = (cast(a, &DataType::Int64)?, cast(b, &DataType::Int64)?);
            let (a, b) = (a.as_primitive::<Int64Type>(), b.as_primitive::<Int64Type>());
            let mut v: Vec<Option<i64>> = Vec::with_capacity(n);
            for (x, y) in a.iter().zip(b) {
                v.push(match (x, y) {
                    (Some(x), Some(y)) => {
                        zero(y == 0)?;
                        let r = integer(op, x, y)
                            .filter(|r| *out == DataType::Int64 || i32::try_from(*r).is_ok());
                        match r {
                            Some(r) => Some(r),
                            None => return fail(range(x.to_string(), y.to_string())),
                        }
                    }
                    _ => None,
                });
            }
            if *out == DataType::Int64 {
                Arc::new(Int64Array::from(v))
            } else {
                Arc::new(Int32Array::from_iter(
                    v.into_iter().map(|x| x.map(|x| x as i32)),
                ))
            }
        }
        DataType::Float32 | DataType::Float64 => {
            let (a, b) = (cast(a, &DataType::Float64)?, cast(b, &DataType::Float64)?);
            let (a, b) = (
                a.as_primitive::<Float64Type>(),
                b.as_primitive::<Float64Type>(),
            );
            let f = |x: f64, y: f64| match op {
                Op::Add => x + y,
                Op::Sub => x - y,
                Op::Mul => x * y,
                Op::Div => x / y,
                Op::Mod => x % y,
            };
            let v = a.iter().zip(b).map(|(x, y)| Some(f(x?, y?)));
            if *out == DataType::Float64 {
                Arc::new(Float64Array::from_iter(v))
            } else {
                Arc::new(Float32Array::from_iter(v.map(|x| x.map(|x| x as f32))))
            }
        }
        DataType::Decimal128(p, s) => {
            let ((a, s1), (b, s2)) = (unscaled(a)?, unscaled(b)?);
            let mut v: Vec<Option<i128>> = Vec::with_capacity(n);
            for (x, y) in a.iter().zip(&b) {
                v.push(match (x, y) {
                    (Some(x), Some(y)) => {
                        zero(y == 0)?;
                        let r = decimal(op, x, s1, y, s2, i32::from(*s)).and_then(|r| fits(r, *p));
                        match r {
                            Some(r) => Some(r),
                            None => {
                                return fail(range(format!("{x}e-{s1}"), format!("{y}e-{s2}")));
                            }
                        }
                    }
                    _ => None,
                });
            }
            Arc::new(Decimal128Array::from(v).with_precision_and_scale(*p, *s)?)
        }
        t => return fail(format!("internal: arithmetic giving {t}")),
    })
}

fn two(op: Op, t: &[DataType]) -> Result<DataType> {
    match t {
        [a, b] => binary_type(op, a, b),
        _ => untyped("arithmetic takes two arguments"),
    }
}

/// `round`, `ceil`, `floor` of a decimal drop its scale; `round(x, n)` keeps it and may need a digit more.
fn whole_type(t: &[DataType]) -> Result<DataType> {
    match t {
        [DataType::Decimal128(p, 0)] => Ok(DataType::Decimal128(*p, 0)),
        [DataType::Decimal128(p, s)] => Ok(DataType::Decimal128(
            (i32::from(*p) - i32::from(*s) + 1).clamp(1, 38) as u8,
            0,
        )),
        [t] if decimal_of(t).is_ok() || t.is_null() => Ok(t.clone()),
        [t] => untyped(format!("cannot round {t}")),
        _ => untyped("one argument"),
    }
}

fn round_type(t: &[DataType]) -> Result<DataType> {
    match t {
        [DataType::Decimal128(p, s), _] => Ok(DataType::Decimal128((*p + 1).min(38), *s)),
        [t, _] => whole_type(std::slice::from_ref(t)),
        t => whole_type(t),
    }
}

/// Keeps `digits` decimals (negative: rounds left of the point), by `pick` of the two neighbours.
fn rounded(
    args: &[ArrayRef],
    out: &DataType,
    float: fn(f64) -> f64,
    pick: fn(i256, i256) -> Option<i256>,
) -> Result<ArrayRef> {
    let a = &args[0];
    let digits: Vec<Option<i32>> = match args.get(1) {
        Some(d) => cast(d, &DataType::Int32)?
            .as_primitive::<Int32Type>()
            .iter()
            .collect(),
        None => vec![Some(0); a.len()],
    };
    if a.data_type().is_null() {
        return Ok(new_null_array(out, a.len()));
    }
    if a.data_type().is_integer() {
        if digits.iter().flatten().any(|d| *d < 0) {
            return fail("rounding an integer left of the point is not supported");
        }
        return Ok(a.clone());
    }
    if let DataType::Decimal128(p, s) = out {
        let (v, from) = unscaled(a)?;
        let to = i32::from(*s);
        let mut r: Vec<Option<i128>> = Vec::with_capacity(v.len());
        for (x, d) in v.iter().zip(digits) {
            r.push(match (x, d) {
                (Some(x), Some(d)) => {
                    let x = i256::from_i128(x);
                    let done = if d >= from {
                        Some(x)
                    } else {
                        pow10(from - d).and_then(|unit| pick(x, unit)?.checked_mul(unit))
                    };
                    match done
                        .and_then(|v| rescale(v, from, to))
                        .and_then(|v| fits(v, *p))
                    {
                        Some(v) => Some(v),
                        None => return fail(format!("{out} overflow while rounding")),
                    }
                }
                _ => None,
            });
        }
        return Ok(Arc::new(
            Decimal128Array::from(r).with_precision_and_scale(*p, *s)?,
        ));
    }
    let v = cast(a, &DataType::Float64)?;
    let v = v.as_primitive::<Float64Type>().iter().zip(digits);
    let v = Float64Array::from_iter(v.map(|(x, d)| {
        let (x, m) = (x?, 10f64.powi(d?));
        Some(if x.is_finite() { float(x * m) / m } else { x })
    }));
    Ok(cast(&v, out)?)
}

fn floor_of(v: i256, unit: i256) -> Option<i256> {
    let (q, r) = (v.checked_div(unit)?, v.checked_rem(unit)?);
    if r.is_negative() {
        q.checked_sub(i256::ONE)
    } else {
        Some(q)
    }
}

fn ceil_of(v: i256, unit: i256) -> Option<i256> {
    let (q, r) = (v.checked_div(unit)?, v.checked_rem(unit)?);
    if r.is_positive() {
        q.checked_add(i256::ONE)
    } else {
        Some(q)
    }
}

pub fn functions() -> Vec<ScalarUDF> {
    vec![
        function(
            "ekos_add",
            |t| two(Op::Add, t),
            |a, t| binary(Op::Add, a, t),
        ),
        function(
            "ekos_sub",
            |t| two(Op::Sub, t),
            |a, t| binary(Op::Sub, a, t),
        ),
        function(
            "ekos_mul",
            |t| two(Op::Mul, t),
            |a, t| binary(Op::Mul, a, t),
        ),
        function(
            "ekos_div",
            |t| two(Op::Div, t),
            |a, t| binary(Op::Div, a, t),
        ),
        function(
            "ekos_mod",
            |t| two(Op::Mod, t),
            |a, t| binary(Op::Mod, a, t),
        ),
        // Rust's `round` is half away from zero, as Trino's is.
        function("ekos_round", round_type, |a, t| {
            rounded(a, t, f64::round, divide)
        }),
        function("ekos_floor", whole_type, |a, t| {
            rounded(a, t, f64::floor, floor_of)
        }),
        function("ekos_ceil", whole_type, |a, t| {
            rounded(a, t, f64::ceil, ceil_of)
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(t: &str) -> DataType {
        match t {
            "integer" => DataType::Int32,
            "bigint" => DataType::Int64,
            t => {
                let n: Vec<u8> = t
                    .trim_start_matches("decimal(")
                    .trim_end_matches(')')
                    .split(',')
                    .map(|n| n.trim().parse().unwrap())
                    .collect();
                DataType::Decimal128(n[0], n[1] as i8)
            }
        }
    }

    /// `[op, left, right, Trino's typeof(left op right)]`, recorded by `tests/data/record-types.py`.
    #[test]
    fn result_types_are_trinos() {
        let rec: Vec<[String; 4]> =
            serde_json::from_str(include_str!("../../tests/data/trino-decimal-types.json"))
                .unwrap();
        assert_eq!(rec.len(), 1445);
        for [op, a, b, want] in &rec {
            let o = match op.as_str() {
                "+" => Op::Add,
                "-" => Op::Sub,
                "*" => Op::Mul,
                "/" => Op::Div,
                _ => Op::Mod,
            };
            let got = binary_type(o, &parse(a), &parse(b)).unwrap();
            assert_eq!(got, parse(want), "{a} {op} {b}");
        }
    }

    #[test]
    fn halves_go_away_from_zero() {
        let d = |n, d| {
            divide(i256::from_i128(n), i256::from_i128(d))
                .unwrap()
                .to_i128()
                .unwrap()
        };
        assert_eq!(
            (d(5, 2), d(-5, 2), d(5, -2), d(4, 3), d(-4, 3)),
            (3, -3, -3, 1, -1)
        );
        assert_eq!(
            floor_of(i256::from_i128(-5), i256::from_i128(2)),
            Some(i256::from_i128(-3))
        );
        assert_eq!(
            ceil_of(i256::from_i128(-5), i256::from_i128(2)),
            Some(i256::from_i128(-2))
        );
    }
}
