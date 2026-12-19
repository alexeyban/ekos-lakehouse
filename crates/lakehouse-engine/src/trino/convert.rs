//! Casts and text: where Trino rounds, pads or formats differently.

use super::arithmetic::{divide, pow10};
use super::{fail, function, untyped};
use crate::text;
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, Int32Array, Int64Array, StringArray, new_null_array,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{
    DataType, Decimal128Type, Float32Type, Float64Type, Int64Type, TimeUnit,
    TimestampMicrosecondType, i256,
};
use datafusion::error::Result;
use datafusion::logical_expr::ScalarUDF;
use std::sync::Arc;

/// One value of a source type as `bigint`; `Err` says why it is not one.
type Cells = Vec<std::result::Result<Option<i64>, String>>;

fn integers(a: &ArrayRef) -> Result<Cells> {
    Ok(match a.data_type() {
        DataType::Null => vec![Ok(None); a.len()],
        DataType::Decimal128(_, s) => {
            let unit = pow10(i32::from(*s)).unwrap_or(i256::ONE);
            a.as_primitive::<Decimal128Type>()
                .iter()
                .map(|v| match v {
                    None => Ok(None),
                    Some(v) => divide(i256::from_i128(v), unit)
                        .and_then(|v| i64::try_from(v.to_i128()?).ok())
                        .map(Some)
                        .ok_or_else(|| "out of range".into()),
                })
                .collect()
        }
        DataType::Float32 | DataType::Float64 => cast(a, &DataType::Float64)?
            .as_primitive::<Float64Type>()
            .iter()
            .map(|v| match v.map(f64::round) {
                None => Ok(None),
                // 2^63 itself is a float and not a bigint.
                Some(r)
                    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&r) =>
                {
                    Ok(Some(r as i64))
                }
                Some(r) => Err(format!("{r} is out of range")),
            })
            .collect(),
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => cast(a, &DataType::Utf8)?
            .as_string::<i32>()
            .iter()
            .map(|v| match v {
                None => Ok(None),
                Some(t) => t
                    .trim()
                    .parse()
                    .map(Some)
                    .map_err(|_| format!("'{t}' is not an integer")),
            })
            .collect(),
        DataType::Boolean => a
            .as_boolean()
            .iter()
            .map(|v| Ok(v.map(i64::from)))
            .collect(),
        t if t.is_integer() => cast(a, &DataType::Int64)?
            .as_primitive::<Int64Type>()
            .iter()
            .map(Ok)
            .collect(),
        t => return fail(format!("cannot cast {t} to an integer")),
    })
}

fn to_integer(args: &[ArrayRef], out: &DataType, lenient: bool) -> Result<ArrayRef> {
    let narrow = *out == DataType::Int32;
    let mut v = Vec::with_capacity(args[0].len());
    for c in integers(&args[0])? {
        let c = match c {
            Ok(Some(n)) if narrow && i32::try_from(n).is_err() => {
                Err(format!("{n} is out of range"))
            }
            c => c,
        };
        v.push(match c {
            Ok(n) => n,
            Err(_) if lenient => None,
            Err(e) => {
                let t = if narrow { "integer" } else { "bigint" };
                return fail(format!("cannot cast to {t}: {e}"));
            }
        });
    }
    Ok(if narrow {
        Arc::new(Int32Array::from_iter(
            v.into_iter().map(|n| n.map(|n| n as i32)),
        ))
    } else {
        Arc::new(Int64Array::from(v))
    })
}

fn one_to(t: &[DataType], out: DataType) -> Result<DataType> {
    match t {
        [DataType::Null | DataType::Boolean | DataType::Decimal128(..)] => Ok(out),
        [t] if t.is_integer() || t.is_floating() || t.is_string() => Ok(out),
        [t] => untyped(format!("cannot cast {t} to an integer")),
        _ => untyped("one argument"),
    }
}

/// A float as Trino writes it: `1.2345675E6`, `0E0`, `NaN`, `Infinity`.
fn float_text(shortest: String, v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0E0" } else { "0E0" }.into();
    }
    match shortest.split_once('e') {
        Some((m, e)) if m.contains('.') => format!("{m}E{e}"),
        Some((m, e)) => format!("{m}.0E{e}"),
        None => shortest,
    }
}

fn to_text(args: &[ArrayRef], _: &DataType) -> Result<ArrayRef> {
    let a = &args[0];
    let out: StringArray = match a.data_type() {
        DataType::Float64 => {
            let a = a.as_primitive::<Float64Type>();
            a.iter()
                .map(|v| v.map(|v| float_text(format!("{v:e}"), v)))
                .collect()
        }
        DataType::Float32 => {
            let a = a.as_primitive::<Float32Type>();
            a.iter()
                .map(|v| v.map(|v| float_text(format!("{v:e}"), f64::from(v))))
                .collect()
        }
        DataType::Timestamp(_, zone) => {
            let tail = if zone.is_some() { " UTC" } else { "" };
            let us = cast(a, &DataType::Timestamp(TimeUnit::Microsecond, zone.clone()))?;
            us.as_primitive::<TimestampMicrosecondType>()
                .iter()
                .map(|v| v.map(|v| text::timestamp(v) + tail))
                .collect()
        }
        DataType::FixedSizeBinary(16) => text::uuids(a).into_iter().collect(),
        _ => cast(a, &DataType::Utf8)?.as_string::<i32>().clone(),
    };
    Ok(Arc::new(out))
}

/// `varchar(n)`: text is cut to `n` characters; a number that does not fit is an error.
fn to_bounded_text(args: &[ArrayRef], out: &DataType) -> Result<ArrayRef> {
    let was_text = args[0].data_type().is_string();
    let whole = to_text(&args[..1], out)?;
    let n = cast(&args[1], &DataType::Int64)?;
    let n = n.as_primitive::<Int64Type>();
    let mut v = Vec::with_capacity(whole.len());
    for (t, n) in whole.as_string::<i32>().iter().zip(n) {
        v.push(match (t, n) {
            (Some(t), Some(n)) => {
                let n = usize::try_from(n).unwrap_or(0);
                if !was_text && t.chars().count() > n {
                    return fail(format!("value {t} cannot be represented as varchar({n})"));
                }
                Some(t.chars().take(n).collect::<String>())
            }
            _ => None,
        });
    }
    Ok(Arc::new(StringArray::from(v)))
}

/// A float as its shortest decimal text, which is what Trino turns into a decimal: 1.005 is 1.005, not
/// the binary value just below it. Anything else as it is.
fn exact(args: &[ArrayRef], _: &DataType) -> Result<ArrayRef> {
    let a = &args[0];
    Ok(match a.data_type() {
        DataType::Float64 => {
            let a = a.as_primitive::<Float64Type>();
            Arc::new(
                a.iter()
                    .map(|v| v.map(|v| v.to_string()))
                    .collect::<StringArray>(),
            )
        }
        DataType::Float32 => {
            let a = a.as_primitive::<Float32Type>();
            Arc::new(
                a.iter()
                    .map(|v| v.map(|v| v.to_string()))
                    .collect::<StringArray>(),
            )
        }
        _ => a.clone(),
    })
}

fn each(args: &[ArrayRef], f: impl Fn(&str) -> String) -> Result<ArrayRef> {
    let a = &texts(&args[..1])?[0];
    Ok(Arc::new(
        a.iter().map(|v| v.map(&f)).collect::<StringArray>(),
    ))
}

/// Java's whitespace, which Trino trims: no-break spaces and U+0085 are not in it.
fn blank(c: char) -> bool {
    matches!(c, '\u{1c}'..='\u{1f}')
        || (c.is_whitespace() && !matches!(c, '\u{85}' | '\u{a0}' | '\u{2007}' | '\u{202f}'))
}

/// One character for one, as Trino maps case: `ß` stays `ß`, and a final sigma is a plain one.
fn upper(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut u = c.to_uppercase();
            match (u.next(), u.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

fn lower(s: &str) -> String {
    s.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn one_text(t: &[DataType]) -> Result<DataType> {
    match t {
        [t] if t.is_string() || t.is_null() => Ok(DataType::Utf8),
        [t] => untyped(format!("a text function on {t}: cast it")),
        _ => untyped("one argument"),
    }
}

fn text_type(t: &[DataType]) -> Result<DataType> {
    match t {
        [DataType::Null | DataType::Boolean | DataType::Decimal128(..) | DataType::Date32] => {
            Ok(DataType::Utf8)
        }
        [DataType::Timestamp(..) | DataType::FixedSizeBinary(16)] => Ok(DataType::Utf8),
        [t] if t.is_integer() || t.is_floating() || t.is_string() => Ok(DataType::Utf8),
        [t] => untyped(format!("{t} has no text form")),
        _ => untyped("one argument"),
    }
}

fn texts(args: &[ArrayRef]) -> Result<Vec<StringArray>> {
    args.iter()
        .map(|a| Ok(cast(a, &DataType::Utf8)?.as_string::<i32>().clone()))
        .collect()
}

fn all_text(t: &[DataType]) -> Result<DataType> {
    match t.iter().find(|t| !t.is_string() && !t.is_null()) {
        Some(t) => untyped(format!("concat takes text, not {t}: cast it")),
        None => Ok(DataType::Utf8),
    }
}

/// NULL when any part is.
fn concat(args: &[ArrayRef], _: &DataType) -> Result<ArrayRef> {
    let parts = texts(args)?;
    let n = args.first().map_or(0, |a| a.len());
    let rows = (0..n).map(|i| {
        let mut s = String::new();
        for p in &parts {
            if p.is_null(i) {
                return None;
            }
            s.push_str(p.value(i));
        }
        Some(s)
    });
    Ok(Arc::new(rows.collect::<StringArray>()))
}

/// Trino's `substr`: from 1, a negative start counts from the end, and a start outside is empty.
fn substr(args: &[ArrayRef], out: &DataType) -> Result<ArrayRef> {
    if args[0].data_type().is_null() {
        return Ok(new_null_array(out, args[0].len()));
    }
    let s = &texts(&args[..1])?[0];
    let ints = |a: &ArrayRef| -> Result<Int64Array> {
        Ok(cast(a, &DataType::Int64)?
            .as_primitive::<Int64Type>()
            .clone())
    };
    let start = ints(&args[1])?;
    let len = args.get(2).map(ints).transpose()?;
    let rows = (0..s.len()).map(|i| {
        if s.is_null(i) || start.is_null(i) || len.as_ref().is_some_and(|l| l.is_null(i)) {
            return None;
        }
        let (s, from) = (s.value(i), start.value(i));
        let want = len.as_ref().map_or(i64::MAX, |l| l.value(i));
        let n = s.chars().count() as i64;
        let at = if from < 0 { n + from } else { from - 1 };
        if from == 0 || want <= 0 || at < 0 || at >= n {
            return Some(String::new());
        }
        let want = usize::try_from(want).unwrap_or(usize::MAX);
        Some(s.chars().skip(at as usize).take(want).collect())
    });
    Ok(Arc::new(rows.collect::<StringArray>()))
}

pub fn functions() -> Vec<ScalarUDF> {
    vec![
        function(
            "ekos_to_bigint",
            |t| one_to(t, DataType::Int64),
            |a, t| to_integer(a, t, false),
        ),
        function(
            "ekos_to_integer",
            |t| one_to(t, DataType::Int32),
            |a, t| to_integer(a, t, false),
        ),
        function(
            "ekos_try_to_bigint",
            |t| one_to(t, DataType::Int64),
            |a, t| to_integer(a, t, true),
        ),
        function(
            "ekos_try_to_integer",
            |t| one_to(t, DataType::Int32),
            |a, t| to_integer(a, t, true),
        ),
        function("ekos_text", text_type, to_text),
        function(
            "ekos_text_of",
            |t| match t {
                [x, n] if n.is_integer() => text_type(std::slice::from_ref(x)),
                _ => untyped("a value and a length"),
            },
            to_bounded_text,
        ),
        function(
            "ekos_exact",
            |t| match t {
                [t] if t.is_floating() => Ok(DataType::Utf8),
                [t] => Ok(t.clone()),
                _ => untyped("one argument"),
            },
            exact,
        ),
        function("ekos_trim", one_text, |a, _| {
            each(a, |s| s.trim_matches(blank).into())
        }),
        function("ekos_ltrim", one_text, |a, _| {
            each(a, |s| s.trim_start_matches(blank).into())
        }),
        function("ekos_rtrim", one_text, |a, _| {
            each(a, |s| s.trim_end_matches(blank).into())
        }),
        function("ekos_upper", one_text, |a, _| each(a, upper)),
        function("ekos_lower", one_text, |a, _| each(a, lower)),
        function("ekos_concat", all_text, concat),
        function(
            "ekos_substr",
            |t| match t {
                [s, a, rest @ ..]
                    if rest.len() < 2
                        && (s.is_string() || s.is_null())
                        && std::iter::once(a).chain(rest).all(|t| t.is_integer()) =>
                {
                    Ok(DataType::Utf8)
                }
                _ => untyped("substr takes text, a start and an optional length"),
            },
            substr,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_is_javas() {
        let all = (0..=0x10FFFFu32)
            .filter_map(char::from_u32)
            .filter(|c| blank(*c));
        // Asked of Trino 483, character by character.
        let mut want: Vec<u32> = vec![9, 10, 11, 12, 13, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x1680];
        want.extend(0x2000..=0x2006);
        want.extend([0x2008, 0x2009, 0x200a, 0x2028, 0x2029, 0x205f, 0x3000]);
        assert_eq!(all.map(u32::from).collect::<Vec<_>>(), want);
    }

    #[test]
    fn case_is_mapped_one_to_one() {
        assert_eq!(upper("ß ŉ ǰ ﬁ ı"), "ß ŉ ǰ ﬁ I");
        assert_eq!(lower("İ Σ ΑΣ"), "i σ ασ");
    }

    #[test]
    fn floats_are_written_as_trino_writes_them() {
        for (v, want) in [
            (1e7, "1.0E7"),
            (1e-4, "1.0E-4"),
            (0.0, "0E0"),
            (-1.5, "-1.5E0"),
            (123_456.789, "1.23456789E5"),
            (f64::INFINITY, "Infinity"),
        ] {
            assert_eq!(float_text(format!("{v:e}"), v), want);
        }
    }
}
