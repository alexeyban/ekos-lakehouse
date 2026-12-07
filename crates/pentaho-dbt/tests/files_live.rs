//! EKOS RFC 0279 by execution: a landed text file in Trino, converted by the generated model,
//! equals what Kettle reads. Opt-in: `EKOS_TRINO_URL` (a Trino with the `memory` catalog, e.g.
//! `docker run -p 127.0.0.1:58279:8080 trinodb/trino:483`); skipped, saying so, when unset.
//!
//! The expected values are Kettle's, written by hand from its text-file rules (trim, null-if,
//! empty is null, if-null, then the conversion), not from the code under test.

use ekos_lakehouse_bronze::plan::{PlanSettings, plan};
use ekos_lakehouse_kettle::{SourceFile, read_package};
use ekos_lakehouse_pentaho_dbt::{Settings, plannable_sql, translate};
use ekos_lakehouse_trino::{Client, Connection};
use serde_json::Value;

fn field(name: &str, ty: &str, format: &str, extra: &str) -> String {
    format!(
        "<field><name>{name}</name><type>{ty}</type><format>{format}</format><currency/><position>-1</position><length>-1</length><precision>-1</precision><repeat>N</repeat>{extra}</field>"
    )
}

fn package() -> Vec<SourceFile> {
    let fields = [
        field(
            "id",
            "Integer",
            "",
            "<decimal/><group/><nullif/><ifnull/><trim_type>both</trim_type>",
        ),
        field(
            "day",
            "Date",
            "dd/MM/yyyy",
            "<decimal/><group/><nullif/><ifnull/><trim_type>none</trim_type>",
        ),
        field(
            "amount",
            "Number",
            "#,##0.00",
            "<decimal>,</decimal><group>.</group><nullif/><ifnull/><trim_type>none</trim_type>",
        ),
        field(
            "rate",
            "Number",
            "",
            "<decimal>,</decimal><group/><nullif/><ifnull/><trim_type>none</trim_type>",
        ),
        field(
            "code",
            "String",
            "",
            "<decimal/><group/><nullif>-</nullif><ifnull>n/a</ifnull><trim_type>right</trim_type>",
        ),
    ]
    .concat();
    let body = format!(
        r#"<step><name>read</name><type>TextFileInput</type><file><name>/in/sales.csv</name><filemask/><type>CSV</type></file>
             <separator>;</separator><header>Y</header><nr_headerlines>1</nr_headerlines>
             <rownum>Y</rownum><rownum_field>n</rownum_field><fields>{fields}</fields></step>
           <step><name>write</name><type>TableOutput</type><connection>dwh</connection><schema>stg</schema><table>sales</table><truncate>Y</truncate></step>"#
    );
    vec![SourceFile {
        path: "load.ktr".into(),
        text: format!(
            "<transformation><info><name>load</name></info><connection><name>dwh</name><type>POSTGRESQL</type><database>dwh</database></connection>\
             <order><hop><from>read</from><to>write</to><enabled>Y</enabled></hop></order>{body}</transformation>"
        ),
    }]
}

/// Landed rows: (id, day, amount, rate, code, ekos_line), as text.
const LANDED: &[[&str; 6]] = &[
    [" 42 ", "31/12/2024", "1.234,50", "3,5", "abc  ", "1"],
    ["", "", "0,00", "", "-", "2"],
    ["7", "01/02/2025", "12,00", "0,25", "", "3"],
];

/// What Kettle reads from them (Trino's text of each value; NULL as `None`).
fn kettle() -> Vec<Vec<Option<String>>> {
    let s = |v: &str| Some(v.to_string());
    vec![
        vec![
            s("42"),
            s("2024-12-31"),
            s("1234.5"),
            s("3.5"),
            s("abc"),
            s("1"),
        ],
        vec![None, None, s("0.0"), None, s("n/a"), s("2")],
        vec![
            s("7"),
            s("2025-02-01"),
            s("12.0"),
            s("0.25"),
            s("n/a"),
            s("3"),
        ],
    ]
}

#[test]
fn a_converted_file_model_reads_what_kettle_reads() {
    let Ok(url) = std::env::var("EKOS_TRINO_URL") else {
        eprintln!("skipped: EKOS_TRINO_URL is not set");
        return;
    };
    let lakehouse = plan(&[], &PlanSettings::default());
    let t = translate(
        &read_package(&package(), &[]),
        &lakehouse,
        &Settings {
            package: "live".into(),
            empty_string_is_null: true,
            ..Settings::default()
        },
    );
    let model = t
        .report
        .models
        .iter()
        .find(|m| m.enabled && m.steps.iter().any(|s| s == "read"))
        .unwrap_or_else(|| panic!("{:#?}", t.report.models));
    let sql = plannable_sql(&model.name, &t.files, &lakehouse).expect("plannable");
    let catalog = format!("\"{}\".", lakehouse.settings.target_catalog);
    let sql = sql.replace(&catalog, "\"memory\".");

    let trino = Client::new(Connection {
        base_url: url,
        user: "ekos".into(),
        catalog: Some("memory".into()),
        schema: None,
    })
    .expect("client");
    trino
        .execute("CREATE SCHEMA IF NOT EXISTS memory.pentaho_files")
        .unwrap();
    trino
        .execute("DROP TABLE IF EXISTS memory.pentaho_files.sales_csv")
        .unwrap();
    trino
        .execute(
            "CREATE TABLE memory.pentaho_files.sales_csv (id varchar, day varchar, amount varchar, rate varchar, code varchar, ekos_file varchar, ekos_line bigint)",
        )
        .unwrap();
    let rows: Vec<String> = LANDED
        .iter()
        .map(|r| {
            format!(
                "('{}', '{}', '{}', '{}', '{}', '/in/sales.csv', {})",
                r[0], r[1], r[2], r[3], r[4], r[5]
            )
        })
        .collect();
    trino
        .execute(&format!(
            "INSERT INTO memory.pentaho_files.sales_csv VALUES {}",
            rows.join(", ")
        ))
        .unwrap();
    let got = trino
        .execute(&format!(
            "SELECT CAST(id AS varchar), CAST(CAST(day AS date) AS varchar), amount, rate, code, CAST(n AS varchar) FROM ({sql}) AS m ORDER BY n"
        ))
        .unwrap_or_else(|e| panic!("{e}\n{sql}"));
    let got: Vec<Vec<Option<String>>> = got
        .rows
        .into_iter()
        .map(|r| {
            r.into_iter()
                .map(|v| match v {
                    Value::Null => None,
                    Value::String(s) => Some(s),
                    other => Some(other.to_string()),
                })
                .collect()
        })
        .collect();
    assert_eq!(got, kettle(), "model SQL:\n{sql}");
}
