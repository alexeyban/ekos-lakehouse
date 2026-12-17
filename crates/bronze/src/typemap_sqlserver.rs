//! EKOS RFC 0322 §3: (SQL Server type, connector type) → Iceberg type, with a lossiness class.
//!
//! Decided from SQL Server's own type (lower-case, an alias type already resolved to its base by
//! the catalog read): the Trino connector reads `tinyint` as `smallint`, `money` as
//! `decimal(19,4)`, `uniqueidentifier` as `char(36)` and the spatial and `hierarchyid` types as
//! their binary form, and only the source type says what the column holds.

use crate::model::SourceColumn;
use crate::typemap::{CompareRule, Lossiness, Mapping, ident};

/// A type's name without its parameters: `nvarchar(50)` → `nvarchar`.
pub fn base(t: &str) -> &str {
    t.split('(').next().unwrap_or(t).trim()
}

/// The first parameter: `datetime2(7)` → 7, `nchar(10)` → 10; `None` for `max` or none.
fn param(t: &str) -> Option<u32> {
    let inner = t.split_once('(')?.1.strip_suffix(')')?;
    inner.split(',').next()?.trim().parse().ok()
}

fn decimal_params(t: &str) -> Option<(u32, u32)> {
    let inner = t.split_once('(')?.1.strip_suffix(')')?;
    let (p, s) = inner.split_once(',')?;
    Some((p.trim().parse().ok()?, s.trim().parse().ok()?))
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
    if base(&t) == "sql_variant" {
        return refuse(
            m,
            "sqlserver-unsupported",
            "sql_variant holds a value of any type; no one Iceberg type holds it".into(),
        );
    }
    let Some(trino) = col.trino_type.clone() else {
        return refuse(
            m,
            "connector-missing",
            "the Trino connector does not expose this column; set \
             unsupported-type-handling=CONVERT_TO_VARCHAR on the source catalog"
                .into(),
        );
    };
    match base(&t) {
        "bit" => land(
            m,
            Landing {
                iceberg: "boolean",
                expr: None,
                lossiness: Lossiness::Exact,
                rule: "bit",
                why: "bit is a boolean".into(),
                compare: Some(CompareRule::Bool),
            },
        ),
        "tinyint" | "smallint" | "int" => land(
            m,
            Landing {
                iceberg: "integer",
                expr: cast(&id, "integer"),
                lossiness: if base(&t) == "int" {
                    Lossiness::Exact
                } else {
                    Lossiness::Widening
                },
                rule: "int",
                why: format!("{t} fits integer (Iceberg has no smaller integer)"),
                compare: Some(CompareRule::Int),
            },
        ),
        "bigint" => land(
            m,
            Landing {
                iceberg: "bigint",
                expr: None,
                lossiness: Lossiness::Exact,
                rule: "bigint",
                why: "the same type".into(),
                compare: Some(CompareRule::Int),
            },
        ),
        "decimal" | "numeric" => match decimal_params(&t) {
            Some((p, s)) => {
                let d = format!("decimal({p},{s})");
                let e = cast(&id, &d);
                land(
                    m,
                    Landing {
                        iceberg: &d,
                        expr: e,
                        lossiness: Lossiness::Exact,
                        rule: "decimal",
                        why: "the same precision and scale".into(),
                        compare: Some(CompareRule::Decimal(s)),
                    },
                )
            }
            None => refuse(
                m,
                "decimal-params",
                format!("{t}: precision and scale unknown"),
            ),
        },
        "money" | "smallmoney" => {
            let d = if base(&t) == "money" {
                "decimal(19,4)"
            } else {
                "decimal(10,4)"
            };
            land(
                m,
                Landing {
                    iceberg: d,
                    expr: cast(&id, d),
                    lossiness: Lossiness::Exact,
                    rule: "money",
                    why: format!("{t} is a fixed-point number with four decimals"),
                    compare: Some(CompareRule::Decimal(4)),
                },
            )
        }
        "real" | "float" => {
            let to = if base(&t) == "real" { "real" } else { "double" };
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
        // The padding is part of the value (RFC 0155); Trino's cast to varchar drops it, so the
        // value is padded back to n, as for Oracle's CHAR(n).
        "char" | "nchar" => match param(&t) {
            Some(1) | None => land(
                m,
                Landing {
                    iceberg: "varchar",
                    expr: cast(&id, "varchar"),
                    lossiness: Lossiness::AsText,
                    rule: "char-padded",
                    why: format!("{t} landed as varchar"),
                    compare: Some(CompareRule::Text),
                },
            ),
            Some(n) => land(
                m,
                Landing {
                    iceberg: "varchar",
                    expr: Some(format!("rpad(CAST({id} AS varchar), {n}, ' ')")),
                    lossiness: Lossiness::AsText,
                    rule: "char-padded",
                    why: format!("{t} landed as varchar with its padding"),
                    compare: Some(CompareRule::Text),
                },
            ),
        },
        "varchar" | "nvarchar" | "sysname" | "text" | "ntext" => land(
            m,
            Landing {
                iceberg: "varchar",
                expr: cast(&id, "varchar"),
                lossiness: Lossiness::Exact,
                rule: "varchar",
                why: "Iceberg strings have no length".into(),
                compare: Some(CompareRule::Text),
            },
        ),
        "xml" => land(
            m,
            Landing {
                iceberg: "varchar",
                expr: cast(&id, "varchar"),
                lossiness: Lossiness::AsText,
                rule: "xml",
                why: "xml has no Iceberg type; the server's serialisation is kept".into(),
                compare: Some(CompareRule::Text),
            },
        ),
        "uniqueidentifier" => land(
            m,
            Landing {
                iceberg: "varchar",
                expr: cast(&id, "varchar"),
                lossiness: Lossiness::AsText,
                rule: "uniqueidentifier",
                why: "a GUID as its text form, as ekos-cdc writes it".into(),
                compare: Some(CompareRule::Uuid),
            },
        ),
        "date" => land(
            m,
            Landing {
                iceberg: "date",
                expr: None,
                lossiness: Lossiness::Exact,
                rule: "date",
                why: "the same type".into(),
                compare: Some(CompareRule::Date),
            },
        ),
        "time" => sub_micro(
            m,
            &t,
            col.numeric_used,
            Landing {
                iceberg: "time(6)",
                expr: cast(&id, "time(6)"),
                lossiness: Lossiness::Exact,
                rule: "time",
                why: format!("{t} landed as time(6)"),
                compare: Some(CompareRule::Time),
            },
        ),
        "datetime" | "smalldatetime" => land(
            m,
            Landing {
                iceberg: "timestamp(6)",
                expr: cast(&id, "timestamp(6)"),
                lossiness: Lossiness::Widening,
                rule: "datetime",
                why: format!("{t} has at most millisecond precision"),
                compare: Some(CompareRule::TimestampNaive),
            },
        ),
        "datetime2" => sub_micro(
            m,
            &t,
            col.numeric_used,
            Landing {
                iceberg: "timestamp(6)",
                expr: cast(&id, "timestamp(6)"),
                lossiness: Lossiness::Exact,
                rule: "datetime2",
                why: format!("{t} landed as timestamp(6)"),
                compare: Some(CompareRule::TimestampNaive),
            },
        ),
        "datetimeoffset" => sub_micro(
            m,
            &t,
            col.numeric_used,
            Landing {
                iceberg: "timestamp(6) with time zone",
                expr: cast(&id, "timestamp(6) with time zone"),
                lossiness: Lossiness::Exact,
                rule: "datetimeoffset",
                why: format!("{t} landed as an instant (the offset is not kept)"),
                compare: Some(CompareRule::TimestampUtc),
            },
        ),
        "binary" | "varbinary" | "image" | "rowversion" | "timestamp" => land(
            m,
            Landing {
                iceberg: "varbinary",
                expr: None,
                lossiness: Lossiness::Exact,
                rule: "bytes",
                why: "bytes".into(),
                compare: Some(CompareRule::Bytes),
            },
        ),
        "hierarchyid" | "geography" | "geometry" if trino == "varbinary" => land(
            m,
            Landing {
                iceberg: "varbinary",
                expr: None,
                lossiness: Lossiness::AsText,
                rule: "clr-binary",
                why: format!("{t} has no Iceberg type; its serialised binary form is kept"),
                compare: Some(CompareRule::Bytes),
            },
        ),
        other => refuse(
            m,
            "sqlserver-type",
            format!("{other} (connector: {trino}) has no landing yet"),
        ),
    }
}

/// What the catalog read measured for a precision-7 (100 ns) column, in
/// [`SourceColumn::numeric_used`]: `(7, 6)` when no value uses the seventh digit, `(7, 7)` when
/// one does. Only tables of at most `max-measured-rows` rows are measured.
pub const SEVENTH_DIGIT_UNUSED: (u32, u32) = (7, 6);
pub const SEVENTH_DIGIT_USED: (u32, u32) = (7, 7);

/// A date-time type at precision 7 counts 100 ns; Iceberg keeps microseconds. Landed only when
/// measured and no value uses the seventh digit; refused otherwise, as Oracle's `TIMESTAMP(9)`.
fn sub_micro(m: Mapping, t: &str, measured: Option<(u32, u32)>, mut l: Landing<'_>) -> Mapping {
    // `datetime2` / `time` / `datetimeoffset` without a precision are precision 7.
    if param(t).unwrap_or(7) <= 6 {
        return land(m, l);
    }
    match measured {
        Some(SEVENTH_DIGIT_UNUSED) => {
            l.lossiness = Lossiness::NarrowingSafe;
            l.why = format!(
                "{t} counts 100 ns; no value uses the seventh digit (measured), so microseconds \
                 hold every value"
            );
            land(m, l)
        }
        Some(SEVENTH_DIGIT_USED) => refuse(
            m,
            "sub-microsecond",
            format!(
                "{t}: values use 100 ns, and Iceberg keeps microseconds; they would be rounded"
            ),
        ),
        _ => refuse(
            m,
            "sub-microsecond-unmeasured",
            format!(
                "{t} counts 100 ns and Iceberg keeps microseconds; measured only for tables of at \
                 most max-measured-rows rows"
            ),
        ),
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
    fn every_adventureworks_type_lands() {
        // (SQL Server type, connector type) pairs read from AdventureWorks2022 through Trino 483.
        for (src, trino, iceberg, compare) in [
            ("bit", "boolean", "boolean", Some(CompareRule::Bool)),
            ("tinyint", "smallint", "integer", Some(CompareRule::Int)),
            ("smallint", "smallint", "integer", Some(CompareRule::Int)),
            ("int", "integer", "integer", Some(CompareRule::Int)),
            (
                "money",
                "decimal(19,4)",
                "decimal(19,4)",
                Some(CompareRule::Decimal(4)),
            ),
            (
                "smallmoney",
                "decimal(10,4)",
                "decimal(10,4)",
                Some(CompareRule::Decimal(4)),
            ),
            (
                "decimal(8,2)",
                "decimal(8,2)",
                "decimal(8,2)",
                Some(CompareRule::Decimal(2)),
            ),
            ("nchar(3)", "char(3)", "varchar", Some(CompareRule::Text)),
            (
                "nvarchar(50)",
                "varchar(50)",
                "varchar",
                Some(CompareRule::Text),
            ),
            (
                "nvarchar(max)",
                "varchar",
                "varchar",
                Some(CompareRule::Text),
            ),
            ("xml", "varchar", "varchar", Some(CompareRule::Text)),
            (
                "uniqueidentifier",
                "char(36)",
                "varchar",
                Some(CompareRule::Uuid),
            ),
            ("date", "date", "date", Some(CompareRule::Date)),
            ("time(0)", "time(0)", "time(6)", Some(CompareRule::Time)),
            (
                "datetime",
                "timestamp(3)",
                "timestamp(6)",
                Some(CompareRule::TimestampNaive),
            ),
            (
                "varbinary(max)",
                "varbinary",
                "varbinary",
                Some(CompareRule::Bytes),
            ),
            (
                "hierarchyid",
                "varbinary",
                "varbinary",
                Some(CompareRule::Bytes),
            ),
            (
                "geography",
                "varbinary",
                "varbinary",
                Some(CompareRule::Bytes),
            ),
            ("float", "double", "double", None),
        ] {
            let m = map_column(&col(src, trino));
            assert_eq!(m.iceberg_type, iceberg, "{src}: {m:?}");
            assert_eq!(m.compare, compare, "{src}");
            assert_ne!(m.lossiness, Lossiness::Refused, "{src}");
        }
    }

    #[test]
    fn padding_precision_and_refusals() {
        assert_eq!(
            map_column(&col("nchar(5)", "char(5)")).expr,
            "rpad(CAST(\"c\" AS varchar), 5, ' ')"
        );
        let measured = |used| SourceColumn {
            numeric_used: Some(used),
            ..col("datetime2(7)", "timestamp(7)")
        };
        assert_eq!(
            map_column(&measured(SEVENTH_DIGIT_UNUSED)).lossiness,
            Lossiness::NarrowingSafe
        );
        assert_eq!(
            map_column(&measured(SEVENTH_DIGIT_USED)).rule,
            "sub-microsecond"
        );
        assert_eq!(
            map_column(&col("datetime2(7)", "timestamp(7)")).rule,
            "sub-microsecond-unmeasured"
        );
        assert_eq!(
            map_column(&col("datetime2(3)", "timestamp(3)")).lossiness,
            Lossiness::Exact
        );
        assert_eq!(
            map_column(&col("sql_variant", "varchar")).lossiness,
            Lossiness::Refused
        );
        let hidden = SourceColumn {
            trino_type: None,
            ..col("int", "integer")
        };
        assert_eq!(map_column(&hidden).rule, "connector-missing");
    }
}
