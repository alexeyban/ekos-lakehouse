//! EKOS RFC 0323 §6.1: (MySQL / MariaDB type, connector type) → Iceberg type, with a lossiness
//! class.
//!
//! Decided from MySQL's own `COLUMN_TYPE` (`int unsigned`, `tinyint(1)`, `decimal(10,2)`,
//! `enum('a','b')`, `datetime(3)`): the Trino connector reads an unsigned integer one size up, a
//! `bigint unsigned` as `decimal(20,0)`, and a type it does not know (`year`, `set`, a decimal
//! wider than 38 digits) as `varchar` under `unsupported-type-handling=CONVERT_TO_VARCHAR`; only
//! the source type says what the column holds.

use crate::model::SourceColumn;
use crate::typemap::{CompareRule, Lossiness, Mapping, ident};

/// A type's name without its parameters or attributes: `int(10) unsigned` → `int`.
pub fn base(t: &str) -> &str {
    t.split(['(', ' ']).next().unwrap_or(t).trim()
}

/// The first parameter: `varchar(30)` → 30, `datetime(3)` → 3.
fn param(t: &str) -> Option<u32> {
    let inner = t.split_once('(')?.1.split(')').next()?;
    inner.split(',').next()?.trim().parse().ok()
}

fn decimal_params(t: &str) -> (u32, u32) {
    let Some(inner) = t.split_once('(').and_then(|(_, r)| r.split(')').next()) else {
        return (10, 0);
    };
    let mut it = inner
        .split(',')
        .map(|v| v.trim().parse::<u32>().unwrap_or(0));
    (it.next().unwrap_or(10), it.next().unwrap_or(0))
}

struct Landing<'a> {
    iceberg: &'a str,
    expr: Option<String>,
    lossiness: Lossiness,
    rule: &'a str,
    why: String,
    compare: Option<CompareRule>,
}

fn land(mut m: Mapping, l: Landing<'_>) -> Mapping {
    if let Some(e) = l.expr {
        m.expr = e;
    }
    m.iceberg_type = l.iceberg.into();
    m.lossiness = l.lossiness;
    m.rule = l.rule.into();
    m.rationale = l.why;
    m.compare = l.compare;
    m
}

fn refuse(mut m: Mapping, rule: &str, why: String) -> Mapping {
    m.rule = rule.into();
    m.rationale = why;
    m.lossiness = Lossiness::Refused;
    m
}

/// `CAST(id AS to)`.
fn cast(id: &str, to: &str) -> Option<String> {
    Some(format!("CAST({id} AS {to})"))
}

pub fn map_column(col: &SourceColumn) -> Mapping {
    let id = ident(&col.name);
    let m = Mapping {
        column: col.name.clone(),
        pg_type: col.pg_type.clone(),
        trino_type: col.trino_type.clone(),
        iceberg_type: String::new(),
        expr: id.clone(),
        lossiness: Lossiness::Refused,
        rule: String::new(),
        rationale: String::new(),
        compare: None,
    };
    let t = col.pg_type.to_ascii_lowercase();
    if col.trino_type.is_none() {
        return refuse(
            m,
            "connector-missing",
            "the Trino connector does not expose this column; set \
             unsupported-type-handling=CONVERT_TO_VARCHAR on the source catalog"
                .into(),
        );
    }
    if let Some(mut l) = integer(&t, &id) {
        // The connector reads a `YEAR` as the date of its first day.
        if base(&t) == "year" && col.trino_type.as_deref() == Some("date") {
            l.expr = Some(format!("CAST(year({id}) AS integer)"));
        }
        return land(m, l);
    }
    match base(&t) {
        "decimal" | "numeric" | "dec" | "fixed" => decimal(m, &t, &id),
        "float" | "double" | "real" => {
            let to = if base(&t) == "float" {
                "real"
            } else {
                "double"
            };
            land(
                m,
                Landing {
                    iceberg: to,
                    expr: cast(&id, to),
                    lossiness: Lossiness::Exact,
                    rule: "float",
                    why: format!("binary floating point, landed as {to}; not compared"),
                    compare: None,
                },
            )
        }
        _ => text_time_or_bytes(m, &t, &id),
    }
}

/// The integer types, a `tinyint(1)` flag and `year`.
fn integer<'a>(t: &str, id: &str) -> Option<Landing<'a>> {
    let unsigned = t.contains("unsigned");
    let (iceberg, lossiness, why) = match (base(t), unsigned) {
        ("tinyint" | "smallint" | "mediumint", _) => (
            "integer",
            Lossiness::Widening,
            format!("{t} fits integer (Iceberg has no smaller integer)"),
        ),
        ("int" | "integer", false) => ("integer", Lossiness::Exact, "the same type".into()),
        ("int" | "integer", true) => ("bigint", Lossiness::Widening, format!("{t} fits bigint")),
        ("bigint", false) => ("bigint", Lossiness::Exact, "the same type".into()),
        ("bigint", true) => (
            "decimal(20,0)",
            Lossiness::Widening,
            "bigint unsigned does not fit bigint; decimal(20,0) holds every value".into(),
        ),
        ("year", _) => (
            "integer",
            Lossiness::Exact,
            "a year as its number (the connector reads it as text)".into(),
        ),
        _ => return None,
    };
    let why = if t.starts_with("tinyint(1)") {
        format!("{why}; a tinyint(1) flag stays a number in bronze, silver decides it is a boolean")
    } else {
        why
    };
    Some(Landing {
        iceberg,
        expr: cast(id, iceberg),
        lossiness,
        rule: if base(t) == "year" { "year" } else { "int" },
        why,
        compare: Some(CompareRule::Int),
    })
}

/// `decimal(p,s)`: the same type up to 38 digits, its exact text beyond (Iceberg's limit).
fn decimal(m: Mapping, t: &str, id: &str) -> Mapping {
    let (p, s) = decimal_params(t);
    if p <= 38 {
        let d = format!("decimal({p},{s})");
        return land(
            m,
            Landing {
                iceberg: &d,
                expr: cast(id, &d),
                lossiness: Lossiness::Exact,
                rule: "decimal",
                why: "the same precision and scale".into(),
                compare: Some(CompareRule::Decimal(s)),
            },
        );
    }
    land(
        m,
        Landing {
            iceberg: "varchar",
            expr: cast(id, "varchar"),
            lossiness: Lossiness::AsText,
            rule: "decimal-wide",
            why: format!("{t} is wider than Iceberg's 38 digits; its exact text is kept"),
            compare: Some(CompareRule::Text),
        },
    )
}

/// Text, enumerations, date-times, bytes and the spatial types.
fn text_time_or_bytes(m: Mapping, t: &str, id: &str) -> Mapping {
    let text = |rule: &'static str, lossiness: Lossiness, why: String| Landing {
        iceberg: "varchar",
        expr: cast(id, "varchar"),
        lossiness,
        rule,
        why,
        compare: Some(CompareRule::Text),
    };
    let l = match base(t) {
        // MySQL drops a CHAR's trailing spaces when it reads it, and so does Trino's cast.
        "char" | "varchar" | "tinytext" | "text" | "mediumtext" | "longtext" => text(
            "varchar",
            Lossiness::Exact,
            "Iceberg strings have no length; transcoded to UTF-8 from the column's character set"
                .into(),
        ),
        "enum" | "set" => text(
            "enum",
            Lossiness::AsText,
            format!(
                "{} as its label; the value list is recorded on the column",
                base(t)
            ),
        ),
        "json" => Landing {
            compare: None,
            ..text(
                "json",
                Lossiness::AsText,
                "JSON as its text; MySQL and Trino space it differently, so it is not compared"
                    .into(),
            )
        },
        "date" => Landing {
            iceberg: "date",
            expr: None,
            lossiness: Lossiness::Exact,
            rule: "date",
            why: "the same type; a zero date reads as NULL".into(),
            compare: Some(CompareRule::Date),
        },
        "datetime" => Landing {
            iceberg: "timestamp(6)",
            expr: cast(id, "timestamp(6)"),
            lossiness: Lossiness::Exact,
            rule: "datetime",
            why: format!("{t} landed as timestamp(6)"),
            compare: Some(CompareRule::TimestampNaive),
        },
        "timestamp" => timestamp(t, id, m.trino_type.as_deref().unwrap_or_default()),
        "time" => Landing {
            iceberg: "time(6)",
            expr: cast(id, "time(6)"),
            lossiness: Lossiness::Exact,
            rule: "time",
            why: format!(
                "{t} landed as time(6); a value outside a time of day (MySQL allows ±838 hours) \
                 fails the read"
            ),
            compare: Some(CompareRule::Time),
        },
        "bit" if param(t).unwrap_or(1) == 1 => Landing {
            iceberg: "boolean",
            expr: cast(id, "boolean"),
            lossiness: Lossiness::Exact,
            rule: "bit",
            why: "bit(1) is a flag".into(),
            compare: Some(CompareRule::Bool),
        },
        "geometry" | "point" | "linestring" | "polygon" | "multipoint" | "multilinestring"
        | "multipolygon" | "geometrycollection"
            if m.trino_type.as_deref() == Some("varbinary") =>
        {
            Landing {
                iceberg: "varbinary",
                expr: None,
                lossiness: Lossiness::AsText,
                rule: "spatial-binary",
                why: format!(
                    "{t} has no Iceberg type; MySQL's internal form (SRID and WKB) is kept as bytes"
                ),
                compare: Some(CompareRule::Bytes),
            }
        }
        "binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob" => Landing {
            iceberg: "varbinary",
            expr: None,
            lossiness: Lossiness::Exact,
            rule: "bytes",
            why: "bytes".into(),
            compare: Some(CompareRule::Bytes),
        },
        other => {
            let why = format!(
                "{other} (connector: {}) has no landing yet",
                m.trino_type.clone().unwrap_or_default()
            );
            return refuse(m, "mysql-type", why);
        }
    };
    land(m, l)
}

/// A `TIMESTAMP` is stored as UTC: an instant. MySQL's connector reads it with its zone; MariaDB's
/// reads it as a zoneless `timestamp(n)` holding the server's wall-clock time, which is UTC when the
/// server's time zone is UTC (`time_zone = SYSTEM` on a UTC host, or `'+00:00'`).
fn timestamp<'a>(t: &str, id: &str, trino: &str) -> Landing<'a> {
    let zoneless = trino.starts_with("timestamp") && !trino.contains("with time zone");
    let (expr, why) = if zoneless {
        (
            Some(format!("with_timezone(CAST({id} AS timestamp(6)), 'UTC')")),
            format!(
                "{t} is stored as UTC: an instant; the connector reads it without its zone, so                  it is read as UTC (right for a server in UTC)"
            ),
        )
    } else {
        (
            cast(id, "timestamp(6) with time zone"),
            format!("{t} is stored as UTC: an instant"),
        )
    };
    Landing {
        iceberg: "timestamp(6) with time zone",
        expr,
        lossiness: Lossiness::Exact,
        rule: "timestamp",
        why,
        compare: Some(CompareRule::TimestampUtc),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(src: &str, trino: &str) -> SourceColumn {
        SourceColumn {
            name: "c".into(),
            pg_type: src.into(),
            kind: crate::model::TypeKind::Base,
            not_null: false,
            trino_type: Some(trino.into()),
            numeric_used: None,
            comment: None,
            enum_labels: vec![],
            pii_candidate: None,
            infinite_values: None,
            attnum: 1,
            has_default: false,
        }
    }

    #[test]
    fn every_sakila_and_dolibarr_type_lands_as_rfc_0323_says() {
        for (src, trino, iceberg, compare) in [
            (
                "tinyint unsigned",
                "smallint",
                "integer",
                Some(CompareRule::Int),
            ),
            (
                "smallint unsigned",
                "integer",
                "integer",
                Some(CompareRule::Int),
            ),
            ("mediumint", "integer", "integer", Some(CompareRule::Int)),
            ("int", "integer", "integer", Some(CompareRule::Int)),
            ("int unsigned", "bigint", "bigint", Some(CompareRule::Int)),
            ("bigint", "bigint", "bigint", Some(CompareRule::Int)),
            (
                "bigint unsigned",
                "decimal(20,0)",
                "decimal(20,0)",
                Some(CompareRule::Int),
            ),
            ("tinyint(1)", "tinyint", "integer", Some(CompareRule::Int)),
            ("year", "varchar", "integer", Some(CompareRule::Int)),
            (
                "decimal(24,8)",
                "decimal(24,8)",
                "decimal(24,8)",
                Some(CompareRule::Decimal(8)),
            ),
            (
                "decimal(65,10)",
                "varchar",
                "varchar",
                Some(CompareRule::Text),
            ),
            ("double", "double", "double", None),
            ("float", "real", "real", None),
            ("char(3)", "char(3)", "varchar", Some(CompareRule::Text)),
            (
                "varchar(255)",
                "varchar(255)",
                "varchar",
                Some(CompareRule::Text),
            ),
            (
                "mediumtext",
                "varchar(16777215)",
                "varchar",
                Some(CompareRule::Text),
            ),
            (
                "enum('G','PG')",
                "varchar(2)",
                "varchar",
                Some(CompareRule::Text),
            ),
            (
                "set('a','b')",
                "varchar",
                "varchar",
                Some(CompareRule::Text),
            ),
            ("json", "json", "varchar", None),
            ("date", "date", "date", Some(CompareRule::Date)),
            (
                "datetime",
                "timestamp(0)",
                "timestamp(6)",
                Some(CompareRule::TimestampNaive),
            ),
            (
                "timestamp",
                "timestamp(0) with time zone",
                "timestamp(6) with time zone",
                Some(CompareRule::TimestampUtc),
            ),
            ("time(3)", "time(3)", "time(6)", Some(CompareRule::Time)),
            ("bit(1)", "boolean", "boolean", Some(CompareRule::Bool)),
            ("blob", "varbinary", "varbinary", Some(CompareRule::Bytes)),
            (
                "geometry",
                "varbinary",
                "varbinary",
                Some(CompareRule::Bytes),
            ),
            (
                "set('Trailers','Deleted Scenes')",
                "char(54)",
                "varchar",
                Some(CompareRule::Text),
            ),
        ] {
            let m = map_column(&col(src, trino));
            assert_ne!(m.lossiness, Lossiness::Refused, "{src}: {}", m.rationale);
            assert_eq!(m.iceberg_type, iceberg, "{src}");
            assert_eq!(m.compare, compare, "{src}");
        }
        // MariaDB's connector reads a TIMESTAMP without its zone.
        assert_eq!(
            map_column(&col("timestamp", "timestamp(0)")).expr,
            "with_timezone(CAST(\"c\" AS timestamp(6)), 'UTC')"
        );
        // Sakila's `release_year`: the connector reads a YEAR as a date.
        assert_eq!(
            map_column(&col("year", "date")).expr,
            "CAST(year(\"c\") AS integer)"
        );
    }

    #[test]
    fn what_has_no_landing_is_refused_with_the_reason() {
        for (src, trino) in [("geometry", "varchar"), ("bit(8)", "varbinary")] {
            let m = map_column(&col(src, trino));
            assert_eq!(m.lossiness, Lossiness::Refused, "{src}");
            assert!(m.rationale.contains("no landing"), "{src}: {}", m.rationale);
        }
        let mut hidden = col("int", "integer");
        hidden.trino_type = None;
        assert_eq!(map_column(&hidden).rule, "connector-missing");
    }
}
