//! PostgreSQL's functions where DataFusion has none, or one of the same name and another meaning.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use datafusion::arrow::array::{
    Array, ArrayRef, AsArray, BooleanArray, Date32Array, StringArray, TimestampMicrosecondArray,
};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{
    DataType, Date32Type, Float64Type, TimeUnit, TimestampMicrosecondType,
};
use datafusion::error::{DataFusionError, Result};
use datafusion::logical_expr::{
    ColumnarValue, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature, TypeSignature,
    Volatility,
};
use datafusion::prelude::SessionContext;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type Returns = Arc<dyn Fn(&[DataType]) -> Result<DataType> + Send + Sync>;
type Runs = Arc<dyn Fn(&[ArrayRef], usize) -> Result<ArrayRef> + Send + Sync>;

/// A function of any argument types.
struct Function {
    name: String,
    signature: Signature,
    returns: Returns,
    runs: Runs,
}

impl std::fmt::Debug for Function {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}
impl PartialEq for Function {
    fn eq(&self, o: &Self) -> bool {
        self.name == o.name
    }
}
impl Eq for Function {}
impl Hash for Function {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.name.hash(h);
    }
}

impl ScalarUDFImpl for Function {
    fn name(&self) -> &str {
        &self.name
    }
    fn signature(&self) -> &Signature {
        &self.signature
    }
    fn return_type(&self, args: &[DataType]) -> Result<DataType> {
        (self.returns)(args)
    }
    fn invoke_with_args(&self, a: ScalarFunctionArgs) -> Result<ColumnarValue> {
        let n = a.number_rows;
        let args: Vec<ArrayRef> = a
            .args
            .into_iter()
            .map(|v| v.into_array(n))
            .collect::<Result<_>>()?;
        Ok(ColumnarValue::Array((self.runs)(&args, n)?))
    }
}

/// A function that is called by name only where the endpoint puts it.
pub fn returning(
    name: &str,
    returns: impl Fn(&[DataType]) -> Result<DataType> + Send + Sync + 'static,
    runs: impl Fn(&[ArrayRef], usize) -> Result<ArrayRef> + Send + Sync + 'static,
) -> Arc<ScalarUDF> {
    Arc::new(ScalarUDF::new_from_impl(Function {
        name: name.into(),
        signature: Signature::one_of(
            vec![TypeSignature::VariadicAny, TypeSignature::Nullary],
            Volatility::Stable,
        ),
        returns: Arc::new(returns),
        runs: Arc::new(runs),
    }))
}

pub fn function(
    ctx: &SessionContext,
    name: &str,
    returns: DataType,
    runs: impl Fn(&[ArrayRef], usize) -> Result<ArrayRef> + Send + Sync + 'static,
) {
    let f = returning(name, move |_| Ok(returns.clone()), runs);
    ctx.register_udf(f.as_ref().clone());
}

/// A function whose answer is the same text for every row.
pub fn constant(ctx: &SessionContext, name: &str, value: Option<String>) {
    function(ctx, name, DataType::Utf8, move |_, n| {
        Ok(Arc::new(StringArray::from(vec![value.as_deref(); n])))
    });
}

pub fn fail<T>(m: impl Into<String>) -> Result<T> {
    Err(DataFusionError::Execution(m.into()))
}

fn zoned() -> DataType {
    DataType::Timestamp(TimeUnit::Microsecond, Some("+00:00".into()))
}

/// One field of a PostgreSQL date format.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Text(String),
    Field { name: &'static str, bare: bool },
}

/// The fields understood, longest first. Anything else with a letter in it is refused: PostgreSQL has
/// more, and a format passed through as text is an answer that looks right.
const FIELDS: &[&str] = &[
    "MONTH", "Month", "month", "HH24", "HH12", "YYYY", "IYYY", "DAY", "Day", "day", "DDD", "MON",
    "Mon", "mon", "HH", "YY", "IW", "ID", "MM", "MI", "MS", "SS", "US", "DD", "DY", "Dy", "dy",
    "AM", "PM", "am", "pm", "WW", "Q", "D",
];

fn parts(format: &str) -> Result<Vec<Part>> {
    let mut out: Vec<Part> = vec![];
    let mut rest = format;
    let mut bare = false;
    let text = |out: &mut Vec<Part>, s: &str| match out.last_mut() {
        Some(Part::Text(t)) => t.push_str(s),
        _ => out.push(Part::Text(s.into())),
    };
    'next: while let Some(c) = rest.chars().next() {
        if let Some(q) = rest.strip_prefix('"') {
            let Some(end) = q.find('"') else {
                return fail(format!("the format `{format}` has an open quote"));
            };
            text(&mut out, &q[..end]);
            rest = &q[end + 1..];
            continue;
        }
        if let Some(r) = rest.strip_prefix("FM") {
            bare = true;
            rest = r;
            continue;
        }
        // Seconds since midnight, which would read as `SS` twice.
        let seconds = rest
            .get(..4)
            .is_some_and(|r| r.eq_ignore_ascii_case("ssss"));
        for f in FIELDS.iter().filter(|_| !seconds) {
            // A field may be written in lower case as a whole, as in `yyyy-mm-dd`.
            // `am` and `day` are fields of their own, with a case of their own.
            let found = rest.get(..f.len());
            let small = || f.to_lowercase();
            if found.is_some_and(|r| r == *f || (r == small() && !FIELDS.contains(&r))) {
                rest = &rest[f.len()..];
                // `DDTH` is an ordinal.
                if rest.get(..2).is_some_and(|r| r.eq_ignore_ascii_case("th")) {
                    return fail(format!(
                        "to_char: `{f}TH` is not supported (format `{format}`)"
                    ));
                }
                out.push(Part::Field {
                    name: f,
                    bare: std::mem::take(&mut bare),
                });
                continue 'next;
            }
        }
        if c.is_alphabetic() || c == '\\' {
            return fail(format!(
                "`{}` in the format `{format}` is not supported; put text in double quotes",
                rest.chars().take(6).collect::<String>()
            ));
        }
        text(&mut out, &c.to_string());
        rest = &rest[c.len_utf8()..];
    }
    Ok(out)
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A name in the case the field is written in, padded to nine letters when it is the whole name.
fn named(name: &str, field: &str, whole: bool, bare: bool) -> String {
    let n = if whole { name } else { &name[..3] };
    let n = if field.chars().all(char::is_uppercase) {
        n.to_uppercase()
    } else if field.chars().all(char::is_lowercase) {
        n.to_lowercase()
    } else {
        n.into()
    };
    if whole && !bare { format!("{n:<9}") } else { n }
}

fn number(v: i64, width: usize, bare: bool) -> String {
    if bare {
        v.to_string()
    } else {
        format!("{v:0width$}")
    }
}

fn write(t: NaiveDateTime, parts: &[Part]) -> String {
    let mut out = String::new();
    for p in parts {
        let (name, bare) = match p {
            Part::Text(s) => {
                out.push_str(s);
                continue;
            }
            Part::Field { name, bare } => (*name, *bare),
        };
        let twelve = i64::from((t.hour() + 11) % 12 + 1);
        let day = t.weekday().num_days_from_monday() as usize;
        let n = |v: u32, w| number(i64::from(v), w, bare);
        out.push_str(&match name {
            "YYYY" => number(i64::from(t.year()), 4, bare),
            "IYYY" => number(i64::from(t.iso_week().year()), 4, bare),
            "YY" => number(i64::from(t.year().rem_euclid(100)), 2, bare),
            "Q" => ((t.month0() / 3) + 1).to_string(),
            "MM" => n(t.month(), 2),
            "DD" => n(t.day(), 2),
            "DDD" => n(t.ordinal(), 3),
            "IW" => n(t.iso_week().week(), 2),
            "WW" => n(t.ordinal0() / 7 + 1, 2),
            "ID" => (day + 1).to_string(),
            "D" => ((day + 1) % 7 + 1).to_string(),
            "HH24" => n(t.hour(), 2),
            "HH12" | "HH" => number(twelve, 2, bare),
            "MI" => n(t.minute(), 2),
            "SS" => n(t.second(), 2),
            "MS" => n(t.nanosecond() / 1_000_000, 3),
            "US" => n(t.nanosecond() / 1_000, 6),
            "AM" | "PM" => if t.hour() < 12 { "AM" } else { "PM" }.into(),
            "am" | "pm" => if t.hour() < 12 { "am" } else { "pm" }.into(),
            "MONTH" | "Month" | "month" => named(MONTHS[t.month0() as usize], name, true, bare),
            "MON" | "Mon" | "mon" => named(MONTHS[t.month0() as usize], name, false, bare),
            "DAY" | "Day" | "day" => named(DAYS[day], name, true, bare),
            _ => named(DAYS[day], name, false, bare),
        });
    }
    out
}

/// Reads a text by a format, as `to_timestamp` and `to_date` do, for the fields that name one moment.
fn read(text: &str, parts: &[Part]) -> Result<NaiveDateTime> {
    let mut rest = text.trim_start();
    let bad = || DataFusionError::Execution("the text does not fit the format".into());
    let (mut y, mut mo, mut d, mut h, mut mi, mut s, mut us) = (1i32, 1, 1, 0, 0, 0, 0);
    let (mut twelve, mut pm, mut of_year) = (false, None, None);
    for p in parts {
        let name = match p {
            Part::Text(t) => {
                for c in t.chars() {
                    if c.is_whitespace() {
                        rest = rest.trim_start();
                        continue;
                    }
                    // One separator stands for another, as in PostgreSQL: `2024/01/31` by `YYYY-MM-DD`.
                    match rest.chars().next() {
                        Some(r)
                            if r == c || (c.is_ascii_punctuation() && r.is_ascii_punctuation()) =>
                        {
                            rest = &rest[r.len_utf8()..];
                        }
                        None => {}
                        _ => return Err(bad()),
                    }
                }
                continue;
            }
            Part::Field { name, .. } => *name,
        };
        if rest.is_empty() {
            break;
        }
        if name.eq_ignore_ascii_case("MONTH") || name.eq_ignore_ascii_case("MON") {
            let lower = rest.to_lowercase();
            let whole = name.len() == 5;
            let found = MONTHS.iter().position(|m| {
                let m = m.to_lowercase();
                lower.starts_with(if whole { &m } else { &m[..3] })
            });
            let i = found.ok_or_else(bad)?;
            mo = i as u32 + 1;
            rest = &rest[if whole { MONTHS[i].len() } else { 3 }..];
            continue;
        }
        if matches!(name, "AM" | "PM" | "am" | "pm") {
            let two = rest.get(..2).ok_or_else(bad)?.to_lowercase();
            pm = Some(match two.as_str() {
                "am" => false,
                "pm" => true,
                _ => return Err(bad()),
            });
            rest = &rest[2..];
            continue;
        }
        let width = match name {
            "YYYY" => 4,
            "US" => 6,
            "MS" | "DDD" => 3,
            "YY" | "MM" | "DD" | "HH24" | "HH12" | "HH" | "MI" | "SS" => 2,
            _ => {
                return fail(format!(
                    "`{name}` is not supported in to_timestamp and to_date"
                ));
            }
        };
        let digits: String = rest
            .chars()
            .take(width)
            .take_while(char::is_ascii_digit)
            .collect();
        let v: u32 = digits.parse().map_err(|_| bad())?;
        rest = &rest[digits.len()..];
        // `.5` is half a second, not five microseconds.
        let part = |w: u32| v * 10u32.pow(w - digits.len() as u32);
        match name {
            "YYYY" => y = v as i32,
            // PostgreSQL takes the year nearest to 2020.
            "YY" => {
                y = if v < 70 {
                    2000 + v as i32
                } else {
                    1900 + v as i32
                }
            }
            "MM" => mo = v,
            "DD" => d = v,
            "DDD" => of_year = Some(v),
            "HH24" => h = v,
            "HH12" | "HH" => {
                h = v;
                twelve = true;
            }
            "MI" => mi = v,
            "SS" => s = v,
            "MS" => us = part(3) * 1000,
            _ => us = part(6),
        }
    }
    if twelve {
        if !(1..=12).contains(&h) {
            return fail("an hour of a 12-hour clock is from 1 to 12");
        }
        h = h % 12 + if pm == Some(true) { 12 } else { 0 };
    }
    let date = match of_year {
        Some(n) => NaiveDate::from_yo_opt(y, n),
        None => NaiveDate::from_ymd_opt(y, mo, d),
    };
    let time = NaiveTime::from_hms_micro_opt(h, mi, s, us);
    match (date, time) {
        (Some(d), Some(t)) => Ok(d.and_time(t)),
        _ => fail("date/time field value out of range"),
    }
}

/// The formats of a column, read once when they are all the same, as they nearly always are.
fn each_format(a: &ArrayRef, mut f: impl FnMut(usize, &[Part]) -> Result<()>) -> Result<()> {
    let a = cast(a, &DataType::Utf8)?;
    let a = a.as_string::<i32>();
    let mut last: Option<(&str, Vec<Part>)> = None;
    for i in 0..a.len() {
        if a.is_null(i) {
            continue;
        }
        let v = a.value(i);
        if last.as_ref().is_none_or(|(s, _)| *s != v) {
            last = Some((v, parts(v)?));
        }
        if let Some((_, p)) = &last {
            f(i, p)?;
        }
    }
    Ok(())
}

fn two(a: &[ArrayRef], name: &str) -> Result<()> {
    if a.len() == 2 {
        Ok(())
    } else {
        fail(format!("{name} takes a value and a format"))
    }
}

fn to_char(a: &[ArrayRef], n: usize) -> Result<ArrayRef> {
    two(a, "to_char")?;
    match a[0].data_type() {
        DataType::Timestamp(..) | DataType::Date32 | DataType::Null => {}
        t => {
            return fail(format!(
                "to_char of {t} is not supported, only of a date or a time"
            ));
        }
    }
    let t = cast(&a[0], &DataType::Timestamp(TimeUnit::Microsecond, None))?;
    let t = t.as_primitive::<TimestampMicrosecondType>();
    let mut out: Vec<Option<String>> = vec![None; n];
    each_format(&a[1], |i, p| {
        if !t.is_null(i) {
            let Some(v) = DateTime::from_timestamp_micros(t.value(i)) else {
                return fail("timestamp out of range");
            };
            out[i] = Some(write(v.naive_utc(), p));
        }
        Ok(())
    })?;
    Ok(Arc::new(StringArray::from(out)))
}

fn read_all(a: &[ArrayRef], n: usize, name: &str) -> Result<Vec<Option<NaiveDateTime>>> {
    two(a, name)?;
    let v = cast(&a[0], &DataType::Utf8)?;
    let v = v.as_string::<i32>();
    let mut out = vec![None; n];
    each_format(&a[1], |i, p| {
        if !v.is_null(i) {
            out[i] = Some(read(v.value(i), p)?);
        }
        Ok(())
    })?;
    Ok(out)
}

fn to_timestamp(a: &[ArrayRef], n: usize) -> Result<ArrayRef> {
    let out: TimestampMicrosecondArray = if a.len() == 1 && a[0].data_type().is_numeric() {
        let s = cast(&a[0], &DataType::Float64)?;
        let s = s.as_primitive::<Float64Type>();
        s.iter()
            .map(|v| v.map(|v| (v * 1e6).round() as i64))
            .collect()
    } else {
        let v = read_all(a, n, "to_timestamp")?;
        v.iter()
            .map(|v| v.map(|v| v.and_utc().timestamp_micros()))
            .collect()
    };
    Ok(Arc::new(out.with_timezone("+00:00")))
}

fn to_date(a: &[ArrayRef], n: usize) -> Result<ArrayRef> {
    let v = read_all(a, n, "to_date")?;
    let out: Date32Array = v
        .iter()
        .map(|v| v.map(|v| Date32Type::from_naive_date(v.date())))
        .collect();
    Ok(Arc::new(out))
}

/// The functions that do not depend on who asks.
pub fn register(ctx: &SessionContext, version: &str) {
    function(ctx, "to_char", DataType::Utf8, to_char);
    function(ctx, "to_timestamp", zoned(), to_timestamp);
    function(ctx, "to_date", DataType::Date32, to_date);
    constant(ctx, "version", Some(version.into()));
    // Objects the lakehouse does not have: no comment, default, index or view has a text.
    for f in [
        "obj_description",
        "col_description",
        "shobj_description",
        "pg_get_serial_sequence",
        "pg_get_indexdef",
        "pg_get_viewdef",
        "pg_get_ruledef",
        "pg_get_triggerdef",
        "pg_get_functiondef",
    ] {
        constant(ctx, f, None);
    }
    function(ctx, "pg_is_in_recovery", DataType::Boolean, |_, n| {
        Ok(Arc::new(BooleanArray::from(vec![false; n])))
    });
    function(ctx, "pg_size_pretty", DataType::Utf8, |a, _| {
        let a = cast(&a[0], &DataType::Float64)?;
        let a = a.as_primitive::<Float64Type>();
        let pretty = |mut v: f64| {
            let mut unit = "bytes";
            for u in ["kB", "MB", "GB", "TB"] {
                if v.abs() >= 10_240.0 {
                    (v, unit) = (v / 1024.0, u);
                }
            }
            format!("{} {unit}", v.round())
        };
        let out: StringArray = a.iter().map(|v| v.map(pretty)).collect();
        Ok(Arc::new(out))
    });
    for f in [
        "type",
        "function",
        "collation",
        "conversion",
        "operator",
        "opclass",
        "opfamily",
    ] {
        function(
            ctx,
            &format!("pg_{f}_is_visible"),
            DataType::Boolean,
            |_, n| Ok(Arc::new(BooleanArray::from(vec![true; n]))),
        );
    }
    // The library's answer is always yes. Here reading is the one thing anyone may do.
    for f in [
        "has_table_privilege",
        "has_schema_privilege",
        "has_database_privilege",
        "has_any_column_privilege",
        "has_column_privilege",
    ] {
        function(ctx, f, DataType::Boolean, |a, n| {
            let Some(p) = a.last() else {
                return fail("which privilege?");
            };
            let p = cast(p, &DataType::Utf8)?;
            let p = p.as_string::<i32>();
            let may = |p: &str| {
                p.split(',').any(|p| {
                    let p = p.trim().to_uppercase();
                    matches!(p.as_str(), "SELECT" | "USAGE" | "CONNECT")
                })
            };
            let out: BooleanArray = (0..n)
                .map(|i| p.is_valid(i).then(|| may(p.value(i))))
                .collect();
            Ok(Arc::new(out))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").unwrap()
    }

    #[test]
    fn a_format_it_does_not_know_is_an_error_and_never_text() {
        for f in [
            "YYYY-MM-DDTHH24",
            "J",
            "SSSS",
            "TZ",
            "FMDDth",
            "\"open",
            "RM",
            "CC",
        ] {
            assert!(parts(f).is_err(), "{f}");
        }
        let p = parts("YYYY-MM-DD\"T\"HH24:MI:SS.US").unwrap();
        assert_eq!(
            write(at("2024-03-05 07:08:09.25"), &p),
            "2024-03-05T07:08:09.250000"
        );
    }

    #[test]
    fn a_text_that_does_not_fit_is_an_error() {
        let r = |t: &str, f: &str| read(t, &parts(f).unwrap());
        assert_eq!(
            r("2024/1/31", "YYYY-MM-DD").unwrap(),
            at("2024-01-31 00:00:00")
        );
        assert_eq!(
            r("2024-01-31 23:59:58.5", "YYYY-MM-DD HH24:MI:SS.US").unwrap(),
            at("2024-01-31 23:59:58.5")
        );
        assert_eq!(
            r("12:05 am", "HH12:MI am").unwrap(),
            at("0001-01-01 00:05:00")
        );
        for (t, f) in [
            ("2024-13-01", "YYYY-MM-DD"),
            ("2024-02-30", "YYYY-MM-DD"),
            ("hello", "YYYY"),
            ("13:00 pm", "HH12:MI pm"),
            ("2024", "IYYY"),
        ] {
            assert!(r(t, f).is_err(), "{t} {f}");
        }
    }
}
