//! The type Trino's connectors give a source column, without Trino (EKOS RFC 0308, P4.18). The type maps
//! are decided from the source's type and the connector's; a project on the native engine has no connector
//! to ask, and its plan must be the one Trino's profile makes.
//!
//! `tests/fixtures/exposed.json` holds what Trino 483 answered for every type here, with the source
//! catalogs' settings of `deploy/trino/catalog` (`CONVERT_TO_VARCHAR`, `AS_ARRAY`).

use crate::model::TypeKind;

/// `name(params)rest` as its three parts; no parameters are `""`.
fn parts(t: &str) -> (String, &str, &str) {
    match t.split_once('(') {
        Some((n, r)) => {
            let (p, rest) = r.split_once(')').unwrap_or((r, ""));
            (n.trim().into(), p, rest.trim())
        }
        None => (t.trim().into(), "", ""),
    }
}

fn pair(params: &str) -> Option<(i64, i64)> {
    let (p, s) = params.split_once(',').unwrap_or((params, "0"));
    Some((p.trim().parse().ok()?, s.trim().parse().ok()?))
}

/// Trino's decimal for a precision and scale, as its connectors shift a scale outside `0..=p`; `number`
/// when 38 digits do not hold it.
fn decimal(p: i64, s: i64) -> String {
    let (p, s) = if s < 0 { (p - s, 0) } else { (p.max(s), s) };
    if p > 38 {
        "number".into()
    } else {
        format!("decimal({p},{s})")
    }
}

/// PostgreSQL. `pg` is `format_type`'s text and `dims` the column's declared array dimensions.
pub fn postgres(pg: &str, kind: &TypeKind, dims: usize) -> String {
    match kind {
        TypeKind::Array { .. } => {
            let element = pg.trim_end_matches("[]");
            let known = scalar(element);
            if known.as_deref() == Some("varbinary") {
                return "varchar".into();
            }
            let t = known.unwrap_or_else(|| "varchar".into());
            let n = dims.max(1);
            format!("{}{t}{}", "array(".repeat(n), ")".repeat(n))
        }
        TypeKind::Base => scalar(pg).unwrap_or_else(|| "varchar".into()),
        // An enum, a domain, a range, a composite: its text.
        _ => "varchar".into(),
    }
}

fn scalar(pg: &str) -> Option<String> {
    let (name, params, rest) = parts(pg);
    let at = if params.is_empty() { "6" } else { params };
    let name = if rest.is_empty() {
        name
    } else {
        format!("{name} {rest}")
    };
    Some(match name.as_str() {
        "boolean" | "smallint" | "integer" | "bigint" | "real" | "date" | "uuid" => name,
        "double precision" => "double".into(),
        // The connector takes a bit string of any length for one bit.
        "bit" => "boolean".into(),
        "oid" => "bigint".into(),
        "numeric" => match pair(params) {
            Some((p, s)) => decimal(p, s),
            None => "number".into(),
        },
        "character varying" if !params.is_empty() => format!("varchar({params})"),
        "character" if !params.is_empty() => format!("char({params})"),
        "\"char\"" => "char(1)".into(),
        "bytea" => "varbinary".into(),
        "json" | "jsonb" => "json".into(),
        "time without time zone" => format!("time({at})"),
        "time with time zone" => "time(6)".into(),
        "timestamp without time zone" => format!("timestamp({at})"),
        "timestamp with time zone" => format!("timestamp({at}) with time zone"),
        "point" => "Geometry".into(),
        "hstore" => "map(varchar, varchar)".into(),
        "vector" => "array(real)".into(),
        _ => return None,
    })
}

/// Oracle, by the DDL form of [`crate::typemap_oracle`]. `NUMBER(*, s)` is `NUMBER` there, and so `number`
/// here where the connector says `decimal(38, s)`; the type map reads neither.
pub fn oracle(t: &str) -> String {
    let (name, params, rest) = parts(t);
    let length = params.split(' ').next().unwrap_or_default();
    match name.as_str() {
        "NUMBER" => match pair(params) {
            Some((p, s)) => decimal(p, s),
            None => "number".into(),
        },
        "INTEGER" => "decimal(38,0)".into(),
        "FLOAT" | "BINARY_DOUBLE" => "double".into(),
        "BINARY_FLOAT" => "real".into(),
        "CHAR" | "NCHAR" => format!("char({length})"),
        "VARCHAR2" | "NVARCHAR2" => format!("varchar({length})"),
        "BLOB" | "RAW" => "varbinary".into(),
        "DATE" => "timestamp(0)".into(),
        "TIMESTAMP" if rest == "WITH TIME ZONE" => "timestamp(3) with time zone".into(),
        "TIMESTAMP" if rest.is_empty() => format!("timestamp({params})"),
        _ => "varchar".into(),
    }
}

/// SQL Server, by the form of [`crate::typemap_sqlserver`].
pub fn sqlserver(t: &str) -> String {
    let lower = t.to_ascii_lowercase();
    let (name, params, _) = parts(&lower);
    match name.as_str() {
        "bit" => "boolean".into(),
        "tinyint" | "smallint" => "smallint".into(),
        "int" => "integer".into(),
        "bigint" | "real" | "date" => name,
        "float" => "double".into(),
        "decimal" | "numeric" => pair(params).map_or("varchar".into(), |(p, s)| decimal(p, s)),
        "money" => "decimal(19,4)".into(),
        "smallmoney" => "decimal(10,4)".into(),
        "char" | "nchar" => format!("char({params})"),
        "varchar" | "nvarchar" if params != "max" => format!("varchar({params})"),
        "sysname" => "varchar(128)".into(),
        "ntext" => "varchar(1073741823)".into(),
        "uniqueidentifier" => "char(36)".into(),
        "time" => format!("time({params})"),
        "datetime" => "timestamp(3)".into(),
        "smalldatetime" => "timestamp(0)".into(),
        "datetime2" => format!("timestamp({params})"),
        "datetimeoffset" => format!("timestamp({params}) with time zone"),
        "binary" | "varbinary" | "image" | "timestamp" | "rowversion" | "hierarchyid"
        | "geography" | "geometry" => "varbinary".into(),
        _ => "varchar".into(),
    }
}

/// MySQL, or MariaDB by its own connector, by `COLUMN_TYPE`; `labels` are an `ENUM`'s or a `SET`'s values.
pub fn mysql(t: &str, labels: &[String], mariadb: bool) -> String {
    let lower = t.to_ascii_lowercase();
    let name = crate::typemap_mysql::base(&lower);
    let (_, params, rest) = parts(&lower);
    let at = if params.is_empty() { "0" } else { params };
    let attributes = if params.is_empty() { &lower } else { rest };
    // MariaDB's connector does not see `unsigned` before `zerofill`.
    let unsigned = attributes.contains("unsigned") && !(mariadb && attributes.contains("zerofill"));
    let width = |l: &String| l.chars().count();
    match (name, unsigned) {
        ("tinyint", false) => "tinyint".into(),
        ("tinyint", true) | ("smallint", false) => "smallint".into(),
        ("smallint", true) | ("mediumint", _) | ("int", false) => "integer".into(),
        ("int", true) | ("bigint", false) => "bigint".into(),
        ("bigint", true) => "decimal(20,0)".into(),
        ("decimal", _) => pair(params).map_or("number".into(), |(p, s)| decimal(p, s)),
        ("float", _) => "real".into(),
        ("double", _) => "double".into(),
        ("bit", _) if params == "1" && !mariadb => "boolean".into(),
        ("char", _) => format!("char({params})"),
        ("varchar", _) => format!("varchar({params})"),
        ("tinytext", _) => "varchar(255)".into(),
        ("text", _) => "varchar(65535)".into(),
        ("mediumtext", _) => "varchar(16777215)".into(),
        ("enum", _) => format!("varchar({})", labels.iter().map(width).max().unwrap_or(0)),
        ("set", _) => {
            let all = labels.iter().map(width).sum::<usize>() + labels.len().saturating_sub(1);
            format!("{}({all})", if mariadb { "varchar" } else { "char" })
        }
        ("json", _) => "json".into(),
        ("date" | "year", _) => "date".into(),
        ("time", _) => format!("time({at})"),
        ("datetime", _) => format!("timestamp({at})"),
        ("timestamp", _) if mariadb => format!("timestamp({at})"),
        ("timestamp", _) => format!("timestamp({at}) with time zone"),
        ("binary" | "varbinary" | "tinyblob" | "blob" | "mediumblob" | "longblob", _) => {
            "varbinary".into()
        }
        (
            "geometry" | "point" | "linestring" | "polygon" | "multipoint" | "multilinestring"
            | "multipolygon" | "geometrycollection" | "geomcollection",
            _,
        ) if !mariadb => "varbinary".into(),
        _ => "varchar".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn recorded(engine: &str) -> Vec<Vec<Value>> {
        let all: Value =
            serde_json::from_str(include_str!("../tests/fixtures/exposed.json")).unwrap();
        serde_json::from_value(all[engine].clone()).unwrap()
    }

    fn labels(t: &str) -> Vec<String> {
        let inner = t.split_once('(').and_then(|(_, r)| r.strip_suffix(')'));
        let list = inner.into_iter().flat_map(|i| i.split(','));
        list.map(|l| l.trim_matches('\'').to_string()).collect()
    }

    /// What Trino answered, type by type.
    #[test]
    fn every_recorded_type_is_what_the_connector_gave() {
        let mut wrong = vec![];
        let mut n = 0;
        let mut check = |engine: &str, t: &str, got: String, want: &Value| {
            n += 1;
            if got != want.as_str().unwrap() {
                wrong.push(format!("{engine} {t}: {got}, Trino {want}"));
            }
        };
        for r in recorded("postgres") {
            let t = r[0].as_str().unwrap();
            let kind = match r[1].as_str().unwrap() {
                "array" => TypeKind::Array {
                    element: String::new(),
                },
                "enum" => TypeKind::Enum,
                "domain" => TypeKind::Domain {
                    base: String::new(),
                },
                "base" => TypeKind::Base,
                _ => TypeKind::Other,
            };
            let dims = r[2].as_u64().unwrap() as usize;
            check("postgres", t, postgres(t, &kind, dims), &r[3]);
        }
        for (engine, f) in [
            ("oracle", oracle as fn(&str) -> String),
            ("sqlserver", sqlserver),
        ] {
            for r in recorded(engine) {
                let t = r[0].as_str().unwrap();
                check(engine, t, f(t), &r[1]);
            }
        }
        for (engine, mariadb) in [("mysql", false), ("mariadb", true)] {
            for r in recorded(engine) {
                let t = r[0].as_str().unwrap();
                check(engine, t, mysql(t, &labels(t), mariadb), &r[1]);
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(n > 350, "{n}");
    }
}
