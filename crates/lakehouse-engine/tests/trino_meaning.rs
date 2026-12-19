//! The native engine gives Trino's answer, or the dialect refuses the statement by name (EKOS RFC 0308
//! §5). Trino's answers are recorded in `data/probes.json`, so this runs without it.

use datafusion::arrow::datatypes::DataType;
use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::{Engine, columns};
use ekos_lakehouse_engine::text;
use serde::Deserialize;

#[derive(Deserialize)]
struct Probe {
    sql: String,
    value: Option<String>,
    #[serde(rename = "type")]
    type_name: Option<String>,
    error: Option<String>,
}

/// Refused on purpose. A probe that starts to be refused must be added here, with its reason.
const REFUSED: &[&str] = &[];

/// Trino answers and the native engine stops with an error, never with another answer.
const STRICTER: &[&str] = &[
    // DataFusion reads no exponent in a text it casts to a decimal.
    "CAST('1e2' AS decimal(5,2))",
];

fn trino_name(t: &DataType) -> String {
    match t {
        DataType::Boolean => "boolean".into(),
        DataType::Int32 => "integer".into(),
        DataType::Int64 => "bigint".into(),
        DataType::Float32 => "real".into(),
        DataType::Float64 => "double".into(),
        DataType::Decimal128(p, s) => format!("decimal({p},{s})"),
        DataType::Date32 => "date".into(),
        DataType::Timestamp(_, None) => "timestamp(6)".into(),
        DataType::Timestamp(_, Some(_)) => "timestamp(6) with time zone".into(),
        t if t.is_string() => "varchar".into(),
        t => t.to_string(),
    }
}

#[tokio::test]
async fn each_probe_has_trinos_value_and_type() {
    let dir = tempfile::tempdir().unwrap();
    let c: LakeConfig = toml::from_str(&format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.path().display()
    ))
    .unwrap();
    let e = Engine::open(&c).await.unwrap();
    let probes: Vec<Probe> = serde_json::from_str(include_str!("data/probes.json")).unwrap();
    let mut wrong = vec![];
    for p in &probes {
        let (x, rest) = p.sql.split_once(" @@ ").unwrap_or((&p.sql, ""));
        let run = async |sql: String| -> anyhow::Result<(DataType, Option<String>)> {
            let df = e.query(&ekos_lakehouse_lake_sql::query(&sql)?).await?;
            let t = columns(&df).await?.field(0).data_type().clone();
            let rows = text::rows(&df.collect().await?)?;
            Ok((t, rows[0][0].clone()))
        };
        if let Err(r) = ekos_lakehouse_lake_sql::query(&format!("SELECT {x} {rest}")) {
            if !REFUSED.contains(&p.sql.as_str()) {
                wrong.push(format!("{}: {r}", p.sql));
            }
            continue;
        }
        let typed = run(format!("SELECT {x} AS v {rest}")).await;
        let shown = run(format!("SELECT CAST({x} AS varchar) AS v {rest}")).await;
        let got = match (typed, shown) {
            (Ok((t, _)), Ok((_, v))) => Ok((trino_name(&t), v)),
            (Err(e), _) | (_, Err(e)) => Err(format!("{e:#}")),
        };
        // A varchar's length is not kept by an Iceberg column.
        let want = p.type_name.as_deref().map(|t| {
            if t.starts_with("varchar") {
                "varchar"
            } else {
                t
            }
        });
        match (&p.error, got) {
            (Some(_), Err(_)) => {}
            (Some(w), Ok(g)) => wrong.push(format!("{}: Trino fails ({w}), got {g:?}", p.sql)),
            (None, Err(_)) if STRICTER.contains(&p.sql.as_str()) => {}
            (None, Err(e)) => wrong.push(format!(
                "{}: {}",
                p.sql,
                e.chars().take(160).collect::<String>()
            )),
            (None, Ok((t, v))) => {
                if v != p.value || Some(t.as_str()) != want {
                    wrong.push(format!(
                        "{}: Trino {:?} {want:?}, got {v:?} {t}",
                        p.sql, p.value
                    ));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        probes.len(),
        wrong.join("\n")
    );
}

/// A hundred operators: deeper than the parser allows by default, on a thread with the usual stack.
#[tokio::test]
async fn a_long_chain_runs() {
    let dir = tempfile::tempdir().unwrap();
    let c: LakeConfig = toml::from_str(&format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.path().display()
    ))
    .unwrap();
    let e = Engine::open(&c).await.unwrap();
    let sql = format!(
        "SELECT {} FROM (VALUES (1), (2)) AS t (a)",
        vec!["a"; 100].join(" + ")
    );
    let df = e
        .query(&ekos_lakehouse_lake_sql::query(&sql).unwrap())
        .await
        .unwrap();
    let rows = text::rows(&df.collect().await.unwrap()).unwrap();
    assert_eq!(rows, [[Some("100".to_string())], [Some("200".to_string())]]);
}
