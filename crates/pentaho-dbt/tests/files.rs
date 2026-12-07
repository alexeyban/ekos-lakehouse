//! EKOS RFC 0279: Pentaho file inputs as `pentaho_files` sources.

use ekos_lakehouse_bronze::plan::{PlanSettings, plan};
use ekos_lakehouse_kettle::{SourceFile, read_package};
use ekos_lakehouse_pentaho_dbt::{
    Settings, Translation, parses_as_trino, plannable_sql, translate,
};

const CONN: &str =
    "<connection><name>dwh</name><type>POSTGRESQL</type><database>dwh</database></connection>";
const FIELD: &str = "<currency/><group/><position>-1</position><length>-1</length><precision>-1</precision><repeat>N</repeat><nullif/><ifnull/>";

fn ktr(name: &str, body: &str, hops: &[(&str, &str)]) -> SourceFile {
    let hops: String = hops
        .iter()
        .map(|(a, b)| format!("<hop><from>{a}</from><to>{b}</to><enabled>Y</enabled></hop>"))
        .collect();
    SourceFile {
        path: format!("{name}.ktr"),
        text: format!(
            "<transformation><info><name>{name}</name></info>{CONN}<order>{hops}</order>{body}</transformation>"
        ),
    }
}

fn read(name: &str, fields: &[(&str, &str, &str)]) -> String {
    let fields: String = fields
        .iter()
        .map(|(n, t, f)| {
            format!("<field><name>{n}</name><type>{t}</type><format>{f}</format><decimal/><trim_type>none</trim_type>{FIELD}</field>")
        })
        .collect();
    format!(
        r#"<step><name>{name}</name><type>TextFileInput</type><file><name>/in/trades.txt</name><filemask/><type>CSV</type></file>
           <separator>|</separator><enclosure>"</enclosure><header>Y</header><nr_headerlines>1</nr_headerlines><encoding>UTF-8</encoding>
           <fields>{fields}</fields></step>"#
    )
}

fn out(name: &str, table: &str) -> String {
    format!(
        "<step><name>{name}</name><type>TableOutput</type><connection>dwh</connection><schema>stg</schema><table>{table}</table><truncate>Y</truncate></step>"
    )
}

fn translation() -> Translation {
    let fields = [("id", "Integer", ""), ("day", "Date", "yyyy-MM-dd")];
    let files = [
        ktr(
            "load_a",
            &format!("{}{}", read("read", &fields), out("write", "trades")),
            &[("read", "write")],
        ),
        // The same file and fields: the same source.
        ktr(
            "load_b",
            &format!("{}{}", read("again", &fields), out("write", "trades_b")),
            &[("again", "write")],
        ),
        // The same file, other fields: its own source.
        ktr(
            "load_c",
            &format!(
                "{}{}",
                read("other", &[("id", "String", "")]),
                out("write", "trades_c")
            ),
            &[("other", "write")],
        ),
    ];
    translate(
        &read_package(&files, &[]),
        &plan(&[], &PlanSettings::default()),
        &Settings {
            package: "files".into(),
            empty_string_is_null: true,
            ..Settings::default()
        },
    )
}

#[test]
fn a_file_input_is_a_pentaho_files_source_with_its_landing_spec() {
    let t = translation();
    let yml = &t.files["dbt/models/silver/pentaho/files/_pentaho_files.yml"];
    let doc: serde_yaml::Value = serde_yaml::from_str(yml).expect("valid YAML");
    let src = &doc["sources"][0];
    assert_eq!(src["name"].as_str(), Some("pentaho_files"), "{yml}");
    let tables = src["tables"].as_sequence().unwrap();
    let names: Vec<&str> = tables.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["trades_txt", "trades_txt__other"], "{yml}");
    assert!(
        yml.contains("- name: \"trades_txt\""),
        "names are quoted: {yml}"
    );
    let spec = &tables[0]["meta"]["ekos"];
    assert_eq!(spec["format"].as_str(), Some("delimited"), "{yml}");
    assert_eq!(spec["path"].as_str(), Some("/in/trades.txt"));
    assert_eq!(spec["options"]["separator"].as_str(), Some("|"));
    assert_eq!(spec["options"]["header_lines"].as_str(), Some("1"));
    let cols: Vec<(&str, &str)> = tables[0]["columns"]
        .as_sequence()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap(),
                c["data_type"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        cols,
        vec![
            ("id", "varchar"),
            ("day", "varchar"),
            ("ekos_file", "varchar"),
            ("ekos_line", "bigint")
        ]
    );
    // The step's model reads the landed text and converts it.
    let m = t
        .report
        .models
        .iter()
        .find(|m| m.steps.iter().any(|s| s == "read") && m.enabled)
        .unwrap_or_else(|| panic!("{:#?}", t.report.models));
    let sql = &t.files[&m.path];
    assert!(
        sql.contains("{{ source('pentaho_files', 'trades_txt') }}"),
        "{sql}"
    );
    assert!(sql.contains("parse_datetime"), "{sql}");
    // Reported, and asked about.
    // One entry per reading step; two steps share `trades_txt`.
    let tables: std::collections::BTreeSet<&str> =
        t.report.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        (t.report.files.len(), tables.len()),
        (3, 2),
        "{:?}",
        t.report.files
    );
    assert!(
        t.report
            .questions
            .iter()
            .any(|q| q.step == "read" && q.question.contains("`pentaho_files.trades_txt`")),
        "{:?}",
        t.report.questions
    );
    assert!(t.files["proposals/pentaho-files.md"].contains("Files to land"));
}

#[test]
fn a_file_model_parses_and_plans_over_its_source() {
    let t = translation();
    let plan = plan(&[], &PlanSettings::default());
    let enabled: Vec<_> = t.report.models.iter().filter(|m| m.enabled).collect();
    assert!(enabled.len() >= 3, "{:#?}", t.report.models);
    for m in enabled {
        let sql =
            plannable_sql(&m.name, &t.files, &plan).unwrap_or_else(|e| panic!("{}: {e}", m.name));
        assert!(!sql.contains("{{"), "{}: jinja left:\n{sql}", m.name);
        parses_as_trino(&sql).unwrap_or_else(|e| panic!("{}: {e}\n{sql}", m.name));
    }
}
