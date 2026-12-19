//! Where an incremental load starts: the highest watermark bronze holds, as a condition in the source's SQL.

use anyhow::{Result, bail};
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::text;
use iceberg::TableIdent;

/// A watermark's value, whatever the column's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    Number(i64),
    /// Days since 1970.
    Date(i64),
    /// Microseconds since 1970; with a zone, in UTC.
    Time(i64),
    Instant(i64),
}

#[derive(Debug, Default, PartialEq)]
pub struct Held {
    pub from: Option<Value>,
    /// The latest `_ekos_loaded_at`, microseconds.
    pub loaded_at: Option<i64>,
}

/// What bronze holds. Tombstones carry no watermark of the source.
pub async fn held(engine: &Engine, id: &TableIdent, column: &str, iceberg: &str) -> Result<Held> {
    let c = format!("\"{}\"", column.to_lowercase().replace('"', "\"\""));
    let number = match iceberg {
        "timestamp(6)" => {
            format!("arrow_cast(arrow_cast(max({c}), 'Timestamp(Microsecond, None)'), 'Int64')")
        }
        "timestamp(6) with time zone" => {
            format!(
                "arrow_cast(arrow_cast(max({c}), 'Timestamp(Microsecond, Some(\"+00:00\"))'), 'Int64')"
            )
        }
        "date" => format!("CAST(arrow_cast(max({c}), 'Int32') AS BIGINT)"),
        "bigint" | "integer" => format!("CAST(max({c}) AS BIGINT)"),
        t if t.starts_with("decimal(") && t.ends_with(",0)") => format!("CAST(max({c}) AS BIGINT)"),
        t => bail!("a watermark of type {t} is not supported"),
    };
    let sql = format!(
        "SELECT (SELECT {number} FROM iceberg.\"{ns}\".\"{t}\" WHERE _ekos_op NOT IN ('delete', 'purge')), \
         (SELECT arrow_cast(arrow_cast(max(_ekos_loaded_at), 'Timestamp(Microsecond, Some(\"+00:00\"))'), 'Int64') \
          FROM iceberg.\"{ns}\".\"{t}\")",
        ns = id.namespace().join("."),
        t = id.name(),
    );
    let rows = text::rows(&engine.query(&sql).await?.collect().await?)?;
    let cell = |i: usize| -> Result<Option<i64>> {
        let v = rows.first().and_then(|r| r[i].as_deref());
        Ok(v.map(str::parse).transpose()?)
    };
    let wrap = match iceberg {
        "timestamp(6)" => Value::Time,
        "timestamp(6) with time zone" => Value::Instant,
        "date" => Value::Date,
        _ => Value::Number,
    };
    Ok(Held {
        from: cell(0)?.map(wrap),
        loaded_at: cell(1)?,
    })
}

/// `column >= value` for the connector's database. A time is taken one microsecond earlier: a source that
/// keeps more digits may have been rounded up on the way to bronze, and a row between the two would be
/// missed. A row read twice is only another version of itself.
pub fn condition(class: &str, column: &str, source_type: &str, v: Value) -> Result<String> {
    let quoted = |open: char, close: char| {
        let doubled = format!("{close}{close}");
        format!("{open}{}{close}", column.replace(close, &doubled))
    };
    let ty = source_type.to_uppercase();
    let at = |us: i64| text::timestamp(us - 1);
    let (name, literal) = if class.ends_with(".OracleConnector") {
        let l = match v {
            Value::Number(n) => n.to_string(),
            Value::Date(d) => format!(
                "TO_DATE('{}', 'YYYY-MM-DD')",
                &text::timestamp(d * 86_400_000_000)[..10]
            ),
            // Compared as a DATE, so an index on it is used; its seconds are whole.
            Value::Time(us) if ty == "DATE" => format!(
                "TO_DATE('{}', 'YYYY-MM-DD HH24:MI:SS')",
                &text::timestamp(us)[..19]
            ),
            Value::Time(us) => format!("TO_TIMESTAMP('{}', 'YYYY-MM-DD HH24:MI:SS.FF6')", at(us)),
            Value::Instant(us) => format!(
                "TO_TIMESTAMP_TZ('{} +00:00', 'YYYY-MM-DD HH24:MI:SS.FF6 TZH:TZM')",
                at(us)
            ),
        };
        (quoted('"', '"'), l)
    } else if class.ends_with(".PostgresConnector") {
        let l = match v {
            Value::Number(n) => n.to_string(),
            Value::Date(d) => format!("DATE '{}'", &text::timestamp(d * 86_400_000_000)[..10]),
            Value::Time(us) => format!("TIMESTAMP '{}'", at(us)),
            Value::Instant(us) => format!("TIMESTAMPTZ '{}+00'", at(us)),
        };
        (quoted('"', '"'), l)
    } else if class.ends_with(".SqlServerConnector") {
        let l = match v {
            Value::Number(n) => n.to_string(),
            Value::Date(d) => format!(
                "CAST('{}' AS date)",
                &text::timestamp(d * 86_400_000_000)[..10]
            ),
            Value::Time(us) => format!("CAST('{}' AS datetime2(6))", at(us)),
            Value::Instant(us) => format!("CAST('{} +00:00' AS datetimeoffset(6))", at(us)),
        };
        (quoted('[', ']'), l)
    } else if class.ends_with(".MySqlConnector") || class.ends_with(".MariaDbConnector") {
        let l = match v {
            Value::Number(n) => n.to_string(),
            Value::Date(d) => format!("DATE '{}'", &text::timestamp(d * 86_400_000_000)[..10]),
            // The reader's session is in UTC, so a TIMESTAMP column compares in UTC too.
            Value::Time(us) | Value::Instant(us) => format!("TIMESTAMP '{}'", at(us)),
        };
        (quoted('`', '`'), l)
    } else {
        bail!("no watermark condition for `{class}`")
    };
    Ok(format!("{name} >= {literal}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_condition_is_in_the_sources_sql() {
        let t = Value::Time(1_706_695_200_123_456);
        let c = |class: &str, col: &str, ty: &str, v| {
            condition(&format!("io.debezium.connector.x.{class}"), col, ty, v).unwrap()
        };
        assert_eq!(
            c(
                "OracleConnector",
                "UPDATED",
                "DATE",
                Value::Time(1_706_695_200_000_000)
            ),
            "\"UPDATED\" >= TO_DATE('2024-01-31 10:00:00', 'YYYY-MM-DD HH24:MI:SS')"
        );
        assert_eq!(
            c("PostgresConnector", "up\"d", "timestamp", t),
            "\"up\"\"d\" >= TIMESTAMP '2024-01-31 10:00:00.123455'"
        );
        assert_eq!(
            c("SqlServerConnector", "a]b", "datetime2", t),
            "[a]]b] >= CAST('2024-01-31 10:00:00.123455' AS datetime2(6))"
        );
        assert_eq!(
            c("MySqlConnector", "t", "timestamp", Value::Instant(0)),
            "`t` >= TIMESTAMP '1969-12-31 23:59:59.999999'"
        );
        assert_eq!(
            c("PostgresConnector", "id", "bigint", Value::Number(-7)),
            "\"id\" >= -7"
        );
        assert!(condition("x.Y", "a", "b", t).is_err());
    }
}
