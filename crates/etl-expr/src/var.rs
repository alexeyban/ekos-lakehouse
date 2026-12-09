//! Run-time values (EKOS RFC 0285): a value a model reads only when it runs — a Kettle
//! variable, a Talend context variable — printed as the `ekos_var` dbt macro, and the same
//! macro's rule in Rust ([`render_value`]) for SQL run without dbt.

use crate::types::KType;
use serde::{Deserialize, Serialize};

/// A run-time value a source query reads: the dbt var it becomes, what the job read, its type,
/// and its design-time value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunValue {
    /// The dbt var.
    pub name: String,
    /// What the job read, as written: `context.lastLoad`, `${STUDY_ID}`. A query's text holds it
    /// as the hole `{{<source>}}`.
    pub source: String,
    pub ty: KType,
    pub default: Option<String>,
}

/// A source variable's name as part of a dbt var name: letters, digits and `_` kept, anything
/// else `_` (`DATA.LOCATION` → `DATA_LOCATION`).
pub fn dbt_safe(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The `ekos_var` kind a type is printed as (EKOS RFC 0285): what the macro checks a value
/// against and how it prints it.
pub fn var_kind(ty: KType) -> &'static str {
    match ty {
        KType::Integer => "integer",
        KType::Number | KType::BigNumber => "number",
        KType::Date | KType::Timestamp => "timestamp",
        KType::Boolean => "boolean",
        KType::String | KType::Binary | KType::Unknown => "text",
    }
}

/// [`var_call`] as an expression of type `ty`: a var with no default is `NULL` unless a run
/// passes one, and an untyped `NULL` cannot be a table's column (EKOS RFC 0285, found verifying
/// Pentaho's samples) — so it is cast; one with a default prints a typed literal already.
pub fn typed_var_call(name: &str, ty: KType, default: Option<&str>) -> String {
    let call = var_call(name, ty, default);
    match default {
        Some(_) => call,
        None => format!("CAST({call} AS {})", ty.trino(-1, -1)),
    }
}

/// `{{ ekos_var('name', 'kind', 'default') }}`: the default as a Jinja string (`\\` and `\'`
/// escaped), or `none`.
pub fn var_call(name: &str, ty: KType, default: Option<&str>) -> String {
    let d = match default {
        Some(v) => format!("'{}'", v.replace('\\', "\\\\").replace('\'', "\\'")),
        None => "none".into(),
    };
    format!("{{{{ ekos_var('{name}', '{}', {d}) }}}}", var_kind(ty))
}

fn full(s: &str, ok: &dyn Fn(&[u8]) -> bool) -> bool {
    ok(s.as_bytes())
}

fn digits(b: &[u8]) -> bool {
    !b.is_empty() && b.iter().all(u8::is_ascii_digit)
}

fn integer(b: &[u8]) -> bool {
    digits(b.strip_prefix(b"-").unwrap_or(b))
}

fn number(b: &[u8]) -> bool {
    let b = b.strip_prefix(b"-").unwrap_or(b);
    let (mantissa, exp) = match b.iter().position(|c| *c == b'e' || *c == b'E') {
        Some(i) => (&b[..i], Some(&b[i + 1..])),
        None => (b, None),
    };
    let mantissa_ok = match mantissa.iter().position(|c| *c == b'.') {
        Some(i) => digits(&mantissa[..i]) && digits(&mantissa[i + 1..]),
        None => digits(mantissa),
    };
    let exp_ok =
        exp.is_none_or(|e| digits(e.strip_prefix(b"-").or(e.strip_prefix(b"+")).unwrap_or(e)));
    mantissa_ok && exp_ok
}

/// `yyyy-MM-dd`, then optionally ` HH:mm`, `:ss` and a fraction — the macro's pattern.
fn timestamp(b: &[u8]) -> bool {
    let d = |r: std::ops::Range<usize>| b.get(r).is_some_and(digits);
    if !(d(0..4) && b.get(4) == Some(&b'-') && d(5..7) && b.get(7) == Some(&b'-') && d(8..10)) {
        return false;
    }
    match b.len() {
        10 => true,
        _ if b.len() < 16 => false,
        _ => {
            let hm = b[10] == b' ' && d(11..13) && b[13] == b':' && d(14..16);
            match b.len() {
                16 => hm,
                19 => hm && b[16] == b':' && d(17..19),
                n => hm && b[16] == b':' && d(17..19) && b[19] == b'.' && n > 20 && d(20..n),
            }
        }
    }
}

/// The literal `ekos_var` prints for `value` of `kind` (`None`: SQL `NULL`), or why it refuses.
pub fn render_value(name: &str, kind: &str, value: Option<&str>) -> Result<String, String> {
    let Some(v) = value else {
        return Ok("NULL".into());
    };
    let s = v.trim();
    let refuse = |what: &str| Err(format!("ekos_var: `{name}` must be {what}, got: {s}"));
    match kind {
        "text" => Ok(format!("'{}'", v.replace('\'', "''"))),
        "integer" if full(s, &integer) => Ok(s.to_string()),
        "integer" => refuse("an integer"),
        "number" if full(s, &number) => Ok(s.to_string()),
        "number" => refuse("a number"),
        "timestamp" if full(s, &timestamp) => Ok(format!("CAST('{s}' AS timestamp(6))")),
        "timestamp" => refuse("a date `yyyy-MM-dd[ HH:mm[:ss]]`"),
        "boolean" if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") => {
            Ok(s.to_ascii_uppercase())
        }
        "boolean" => refuse("true or false"),
        other => Err(format!("ekos_var: unknown kind {other}")),
    }
}

/// Whether `default` is a value `ekos_var` accepts for `ty`: a translator folds a default that
/// is not (a context `Integer` holding text) the old way instead of writing a model that cannot
/// compile.
pub fn accepts(ty: KType, default: Option<&str>) -> bool {
    render_value("_", var_kind(ty), default).is_ok()
}
