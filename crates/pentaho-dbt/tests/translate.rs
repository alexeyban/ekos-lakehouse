//! RFC 0204 end to end: a package with a dimension, a fact that looks it up, an Abort, and a
//! branch reading a database that is not the lakehouse source.

use ekos_lakehouse_bronze::plan::{Plan, PlanSettings, plan};
use ekos_lakehouse_bronze::{SourceColumn, SourceTable, TypeKind};
use ekos_lakehouse_kettle::{SourceFile, read_package};
use ekos_lakehouse_kettle_expr::Fidelity;
use ekos_lakehouse_pentaho_dbt::{Layer, Settings, engine_sql, parses_as_trino, translate};
use std::collections::BTreeMap;

fn col(n: &str, pg: &str, trino: &str) -> SourceColumn {
    SourceColumn {
        name: n.into(),
        pg_type: pg.into(),
        kind: TypeKind::Base,
        not_null: false,
        trino_type: Some(trino.into()),
        numeric_used: None,
        comment: None,
        enum_labels: vec![],
        pii_candidate: None,
        infinite_values: None,
        attnum: 0,
        has_default: false,
    }
}

fn table(name: &str, cols: Vec<SourceColumn>) -> SourceTable {
    SourceTable {
        schema: "public".into(),
        oid: 0,
        name: name.into(),
        columns: cols,
        primary_key: vec!["id".into()],
        row_estimate: 10,
        update_triggers: vec![],
        foreign_keys: vec![],
        comment: None,
    }
}

fn shop() -> Plan {
    plan(
        &[
            table(
                "customers",
                vec![
                    col("id", "integer", "integer"),
                    col("name", "text", "varchar"),
                    col("city", "text", "varchar"),
                ],
            ),
            table(
                "orders",
                vec![
                    col("id", "integer", "integer"),
                    col("customer_id", "integer", "integer"),
                    col("ordered_at", "timestamp", "timestamp(6)"),
                    col("qty", "integer", "integer"),
                    col("price", "numeric(10,2)", "decimal(10,2)"),
                    col("status", "text", "varchar"),
                ],
            ),
        ],
        &PlanSettings::default(),
    )
}

const CONN: &str = "<connection><name>src</name><type>POSTGRESQL</type><server>replica</server><database>shop</database></connection>\
                    <connection><name>dwh</name><type>POSTGRESQL</type><database>dwh</database></connection>\
                    <connection><name>crm</name><type>MSSQLNATIVE</type><database>crm</database></connection>";

fn ktr(name: &str, body: &str, hops: &[(&str, &str)]) -> String {
    let hops: String = hops
        .iter()
        .map(|(a, b)| format!("<hop><from>{a}</from><to>{b}</to><enabled>Y</enabled></hop>"))
        .collect();
    format!(
        "<transformation><info><name>{name}</name></info>{CONN}<order>{hops}</order>{body}</transformation>"
    )
}

fn package() -> Vec<SourceFile> {
    let dim = ktr(
        "dim_customer",
        r#"<step><name>customers</name><type>TableInput</type><connection>src</connection><sql>SELECT id, name, city FROM customers</sql></step>
           <step><name>rename</name><type>SelectValues</type><fields><field><name>id</name><rename>customer_id</rename></field><field><name>name</name></field><field><name>city</name></field></fields></step>
           <step><name>dim</name><type>DimensionLookup</type><connection>dwh</connection><table>dim_customer</table><update>Y</update>
             <fields><key><name>customer_id</name><lookup>customer_id</lookup></key><date><name/><from>date_from</from><to>date_to</to></date>
               <field><name>name</name><lookup>name</lookup><update>Insert</update></field>
               <field><name>city</name><lookup>city</lookup><update>Update</update></field>
               <return><name>customer_tk</name><version>version</version></return></fields></step>"#,
        &[("customers", "rename"), ("rename", "dim")],
    );
    let fact = ktr(
        "fact_orders",
        r#"<step><name>orders</name><type>TableInput</type><connection>src</connection><sql>SELECT id, customer_id, ordered_at, qty, price, status FROM public.orders</sql></step>
           <step><name>amount</name><type>Calculator</type><distribute>N</distribute>
             <calculation><field_name>amount</field_name><calc_type>MULTIPLY</calc_type><field_a>qty</field_a><field_b>price</field_b><value_type>BigNumber</value_type></calculation></step>
           <step><name>not void</name><type>FilterRows</type>
             <compare><condition><leftvalue>status</leftvalue><function>&lt;&gt;</function><value><type>String</type><text>void</text></value></condition></compare></step>
           <step><name>customer key</name><type>DimensionLookup</type><connection>dwh</connection><table>dim_customer</table><update>N</update>
             <fields><key><name>customer_id</name><lookup>customer_id</lookup></key><date><name>ordered_at</name><from>date_from</from><to>date_to</to></date>
               <return><name>customer_tk</name></return></fields></step>
           <step><name>out</name><type>TableOutput</type><connection>dwh</connection><table>fact_orders</table><truncate>Y</truncate></step>
           <step><name>negative</name><type>FilterRows</type>
             <compare><condition><leftvalue>amount</leftvalue><function>&lt;</function><value><type>Number</type><text>0</text></value></condition></compare></step>
           <step><name>stop</name><type>Abort</type><message>negative amount</message></step>"#,
        &[
            ("orders", "amount"),
            ("amount", "not void"),
            ("not void", "customer key"),
            ("customer key", "out"),
            ("amount", "negative"),
            ("negative", "stop"),
        ],
    );
    let crm = ktr(
        "crm_leads",
        r#"<step><name>leads</name><type>TableInput</type><connection>crm</connection><sql>SELECT id FROM leads</sql></step>
           <step><name>out</name><type>TableOutput</type><connection>dwh</connection><table>leads</table><truncate>Y</truncate></step>"#,
        &[("leads", "out")],
    );
    vec![
        SourceFile {
            path: "etl/dim_customer.ktr".into(),
            text: dim,
        },
        SourceFile {
            path: "etl/fact_orders.ktr".into(),
            text: fact,
        },
        SourceFile {
            path: "etl/crm_leads.ktr".into(),
            text: crm,
        },
    ]
}

#[test]
fn a_package_becomes_silver_gold_snapshot_and_test_files() {
    let p = read_package(&package(), &[]);
    let plan = shop();
    let t = translate(
        &p,
        &plan,
        &Settings {
            package: "shop etl".into(),
            source_database: Some("shop".into()),
            empty_string_is_null: true,
            ..Default::default()
        },
    );
    let names: Vec<&str> = t.files.keys().map(String::as_str).collect();
    for want in [
        "dbt/models/silver/pentaho/shop_etl/pentaho__shop_etl__fact_orders__orders.sql",
        "dbt/models/gold/pentaho/shop_etl/gold__fact_orders.sql",
        "dbt/models/gold/pentaho/shop_etl/gold__dim_customer.sql",
        "dbt/models/gold/pentaho/shop_etl/pentaho__shop_etl__dim_customer_stage.sql",
        "dbt/snapshots/pentaho/shop_etl/pentaho__shop_etl__dim_customer_snapshot.sql",
        "dbt/tests/pentaho/shop_etl/assert_shop_etl__fact_orders__stop.sql",
        "pentaho/shop_etl/translation.json",
        "proposals/pentaho-shop_etl.md",
    ] {
        assert!(names.contains(&want), "missing {want}; have {names:#?}");
    }
    let fact = &t.files["dbt/models/gold/pentaho/shop_etl/gold__fact_orders.sql"];
    assert!(
        fact.contains("{{ ref('gold__dim_customer') }}"),
        "the fact reads the package's own dimension:\n{fact}"
    );
    assert!(
        fact.contains("{{ ref('pentaho__shop_etl__fact_orders__orders') }}"),
        "{fact}"
    );
    assert!(
        fact.contains("m.\"ordered_at\" >= lk.\"date_from\""),
        "lookup valid at the stream date:\n{fact}"
    );
    assert!(!fact.contains("enabled=false"), "{fact}");
    let silver =
        &t.files["dbt/models/silver/pentaho/shop_etl/pentaho__shop_etl__fact_orders__orders.sql"];
    assert!(
        silver.contains("{{ ref('public__orders') }}") && silver.contains("nullif(\"status\", '')"),
        "{silver}"
    );
    // Every enabled model parses as Trino once refs are resolved.
    let locations: BTreeMap<String, (String, String)> = t
        .report
        .models
        .iter()
        .map(|m| {
            (
                m.name.clone(),
                (
                    if m.layer == Layer::Silver {
                        "silver_pentaho".into()
                    } else {
                        "gold".into()
                    },
                    m.name.clone(),
                ),
            )
        })
        .collect();
    for m in t
        .report
        .models
        .iter()
        .filter(|m| m.enabled && m.layer != Layer::Test)
    {
        let sql = engine_sql(&t.files[&m.path], &locations, &plan);
        parses_as_trino(&sql).unwrap_or_else(|e| panic!("{}: {e}\n{sql}", m.name));
    }
    // The CRM branch is a question naming its connection, and its gold model is disabled.
    assert!(
        t.report.questions.iter().any(|q| q.question.starts_with(
            "connection `crm` (SQL Server crm) is not mapped to a lakehouse source — which lakehouse source holds this connection?"
        )),
        "{:#?}",
        t.report.questions
    );
    let leads = t
        .report
        .models
        .iter()
        .find(|m| m.name == "gold__leads")
        .unwrap();
    assert!(!leads.enabled);
    assert!(t.files[&leads.path].contains("config(enabled=false)"));
    // The report has one entry per step, with fidelity.
    let counts = t.report.counts();
    assert!(
        counts.get(&Fidelity::Exact).copied().unwrap_or(0) > 0,
        "{counts:?}"
    );
    let md = &t.files["proposals/pentaho-shop_etl.md"];
    assert!(
        md.contains("merging it is the approval") && md.contains("## Questions"),
        "{md}"
    );
}

#[test]
fn translation_is_deterministic() {
    let p = read_package(&package(), &[]);
    let s = Settings {
        package: "shop".into(),
        source_database: Some("shop".into()),
        empty_string_is_null: true,
        ..Default::default()
    };
    let a = translate(&p, &shop(), &s).files;
    let b = translate(&p, &shop(), &s).files;
    assert_eq!(a, b);
}

#[test]
#[ignore = "prints generated files; run with --ignored --nocapture"]
fn show_generated_files() {
    let p = read_package(&package(), &[]);
    let t = translate(
        &p,
        &shop(),
        &Settings {
            package: "shop".into(),
            source_database: Some("shop".into()),
            empty_string_is_null: true,
            ..Default::default()
        },
    );
    for (path, body) in &t.files {
        if path.ends_with(".sql") {
            println!("==== {path}\n{body}");
        }
    }
}

#[test]
fn every_enabled_model_has_plannable_sql_over_silver_tables_only() {
    let p = read_package(&package(), &[]);
    let plan = shop();
    let t = translate(
        &p,
        &plan,
        &Settings {
            package: "shop".into(),
            source_database: Some("shop".into()),
            empty_string_is_null: true,
            ..Default::default()
        },
    );
    for m in t.report.models.iter().filter(|m| m.enabled) {
        let sql = ekos_lakehouse_pentaho_dbt::plannable_sql(&m.name, &t.files, &plan)
            .unwrap_or_else(|e| panic!("{}: {e}", m.name));
        assert!(!sql.contains("{{"), "{}: jinja left:\n{sql}", m.name);
        parses_as_trino(&sql).unwrap_or_else(|e| panic!("{}: {e}\n{sql}", m.name));
        assert!(
            !sql.contains("silver_pentaho"),
            "package models are inlined:\n{sql}"
        );
    }
}

/// EKOS RFC 0280: the CRM connection bound by name to a SQL Server lakehouse source.
#[test]
fn a_sql_server_connection_bound_by_name_is_translated_and_rewritten() {
    use ekos_lakehouse_etl_dbt::catalog::{ConnectionMatch, ExtraSource};
    let mut crm = plan(
        &[table("leads", vec![col("id", "integer", "integer")])],
        &PlanSettings::default(),
    );
    crm.settings.source_engine = ekos_lakehouse_bronze::SourceEngine::new("sqlserver").unwrap();
    let own = shop();
    let t = translate(
        &read_package(&package(), &[]),
        &own,
        &Settings {
            package: "shop".into(),
            source_database: Some("shop".into()),
            sources: vec![ExtraSource {
                label: "crm_src".into(),
                matches: ConnectionMatch::Name("crm".into()),
                plan: crm,
            }],
            empty_string_is_null: true,
            ..Settings::default()
        },
    );
    let leads = t
        .report
        .models
        .iter()
        .find(|m| m.name == "gold__leads")
        .unwrap();
    assert!(leads.enabled, "{:?}", leads.gaps);
    let step = t.report.steps.iter().find(|s| s.step == "leads").unwrap();
    assert_eq!(step.fidelity, Fidelity::Rewritten);
    assert!(
        step.notes
            .iter()
            .any(|n| n.contains("SQL Server compares text without regard to case")),
        "{:?}",
        step.notes
    );
    let collation: Vec<_> = t
        .report
        .questions
        .iter()
        .filter(|q| q.question.contains("is its collation case-sensitive"))
        .collect();
    assert_eq!(collation.len(), 1, "{:#?}", t.report.questions);
    assert!(
        collation[0]
            .question
            .starts_with("connection `crm` (SQL Server)")
    );
    assert!(
        !t.report
            .questions
            .iter()
            .any(|q| q.question.contains("not mapped")),
        "{:#?}",
        t.report.questions
    );
}

/// EKOS RFC 0289: one type 1 dimension behind `upstream` (steps ending in a step named `last`).
fn dimension_behind(
    upstream: &str,
    hops: &[(&str, &str)],
) -> ekos_lakehouse_pentaho_dbt::Translation {
    let mut all: Vec<(&str, &str)> = hops.to_vec();
    all.push(("last", "dim"));
    let body = format!(
        r#"{upstream}
           <step><name>dim</name><type>DimensionLookup</type><connection>dwh</connection><table>dim_customer</table><update>Y</update>
             <fields><key><name>customer_id</name><lookup>customer_id</lookup></key><date><name/><from>date_from</from><to>date_to</to></date>
               <field><name>city</name><lookup>city</lookup><update>Update</update></field>
               <return><name>customer_tk</name><version>version</version></return></fields></step>"#
    );
    let p = read_package(
        &[SourceFile {
            path: "etl/dim_customer.ktr".into(),
            text: ktr("dim_customer", &body, &all),
        }],
        &[],
    );
    translate(
        &p,
        &shop(),
        &Settings {
            package: "shop".into(),
            source_database: Some("shop".into()),
            ..Default::default()
        },
    )
}

fn arrival_of(
    t: &ekos_lakehouse_pentaho_dbt::Translation,
) -> ekos_lakehouse_pentaho_dbt::arrival::ArrivalReport {
    t.report
        .models
        .iter()
        .find(|m| m.name == "gold__dim_customer")
        .and_then(|m| m.arrival.clone())
        .expect("the dimension's arrival")
}

const RENAMED: &str = r#"<step><name>last</name><type>SelectValues</type><fields><field><name>id</name><rename>customer_id</rename></field><field><name>city</name></field></fields></step>"#;

#[test]
fn a_repeated_key_with_no_stated_order_keeps_one_row_and_says_why() {
    let t = dimension_behind(
        &format!(
            "<step><name>customers</name><type>TableInput</type><connection>src</connection><sql>SELECT id, city FROM customers</sql></step>{RENAMED}"
        ),
        &[("customers", "last")],
    );
    let a = arrival_of(&t);
    assert!(a.order.is_empty());
    assert!(a.source.contains("states no order"), "{}", a.source);
    assert_eq!(a.keys, vec!["customer_id"]);
    assert_eq!(a.columns, vec!["city"]);
    assert_eq!(a.stage, "pentaho__shop__dim_customer_stage");
    let snap = &t.files["dbt/snapshots/pentaho/shop/pentaho__shop__dim_customer_snapshot.sql"];
    assert!(
        snap.contains("row_number() OVER (PARTITION BY \"customer_id\" ORDER BY \"city\" ASC NULLS FIRST) AS ekos_arrival")
            && snap.contains("WHERE ekos_arrival = 1"),
        "{snap}"
    );
    let gold = &t.files["dbt/models/gold/pentaho/shop/gold__dim_customer.sql"];
    assert!(gold.contains("ON c.ekos_key = s.ekos_key"), "{gold}");
    // Kettle's unknown member comes with the first row, so an empty load has none.
    assert!(
        gold.contains(
            "WHERE EXISTS (SELECT 1 FROM {{ ref('pentaho__shop__dim_customer_stage') }})"
        ),
        "{gold}"
    );
    // A null key never matches in Kettle: every such row is kept, with a key of its own.
    assert!(
        snap.contains("WHERE ekos_arrival = 1 OR \"customer_id\" IS NULL"),
        "{snap}"
    );
    assert!(
        snap.contains("CASE WHEN \"customer_id\" IS NULL THEN '-' ELSE '+' || CAST(\"customer_id\" AS varchar) END || CASE WHEN \"customer_id\" IS NULL THEN '#' || CAST(ekos_arrival AS varchar) ELSE '' END AS ekos_key"),
        "{snap}"
    );
    assert!(gold.contains("WHERE ekos_arrival = 1"), "{gold}");
    // The translation disables a model that does not parse as Trino.
    assert!(
        t.report.models.iter().all(|m| m.enabled),
        "{:?}",
        t.report
            .models
            .iter()
            .map(|m| (&m.name, &m.gaps))
            .collect::<Vec<_>>()
    );
    let stage = &t.files["dbt/models/gold/pentaho/shop/pentaho__shop__dim_customer_stage.sql"];
    assert!(!stage.contains("ekos_order_"), "{stage}");
}

#[test]
fn an_order_by_carried_through_a_rename_decides_the_last_repeat() {
    let t = dimension_behind(
        &format!(
            "<step><name>customers</name><type>TableInput</type><connection>src</connection><sql>SELECT id, city FROM customers ORDER BY id</sql></step>{RENAMED}"
        ),
        &[("customers", "last")],
    );
    let a = arrival_of(&t);
    // PostgreSQL sorts nulls last when ascending: reversed, they come first.
    assert_eq!(a.order, vec!["\"ekos_order_1\" DESC NULLS FIRST"]);
    assert!(
        a.source.contains("ORDER BY of the step `customers`"),
        "{}",
        a.source
    );
    let stage = &t.files["dbt/models/gold/pentaho/shop/pentaho__shop__dim_customer_stage.sql"];
    assert!(
        stage.contains("\"customer_id\" AS \"ekos_order_1\""),
        "{stage}"
    );
    let snap = &t.files["dbt/snapshots/pentaho/shop/pentaho__shop__dim_customer_snapshot.sql"];
    assert!(
        snap.contains("ORDER BY \"ekos_order_1\" DESC NULLS FIRST, \"city\" ASC NULLS FIRST"),
        "{snap}"
    );
}

#[test]
fn a_sort_rows_step_decides_the_last_repeat_and_copies_undo_it() {
    let sort = |copies: u32| {
        format!(
            r#"<step><name>customers</name><type>TableInput</type><connection>src</connection><sql>SELECT id AS customer_id, city FROM customers</sql></step>
               <step><name>last</name><type>SortRows</type><copies>{copies}</copies><fields><field><name>city</name><ascending>N</ascending><case_sensitive>Y</case_sensitive></field></fields></step>"#
        )
    };
    let a = arrival_of(&dimension_behind(&sort(1), &[("customers", "last")]));
    // Descending with Kettle's nulls smallest: nulls arrive last, so reversed they come first.
    assert_eq!(a.order, vec!["\"ekos_order_1\" ASC NULLS FIRST"]);
    assert!(a.source.contains("Sort rows step `last`"), "{}", a.source);
    let b = arrival_of(&dimension_behind(&sort(2), &[("customers", "last")]));
    assert!(b.order.is_empty());
    assert!(b.source.contains("runs in 2 copies"), "{}", b.source);
}

#[test]
fn a_join_before_the_dimension_loses_the_order() {
    let t = dimension_behind(
        r#"<step><name>a</name><type>TableInput</type><connection>src</connection><sql>SELECT id AS customer_id FROM customers ORDER BY id</sql></step>
           <step><name>b</name><type>TableInput</type><connection>src</connection><sql>SELECT id AS cid, city FROM customers ORDER BY id</sql></step>
           <step><name>last</name><type>MergeJoin</type><join_type>INNER</join_type><step1>a</step1><step2>b</step2><keys_1><key>customer_id</key></keys_1><keys_2><key>cid</key></keys_2></step>"#,
        &[("a", "last"), ("b", "last")],
    );
    let a = arrival_of(&t);
    assert!(a.order.is_empty());
    assert!(
        a.source.contains("does not keep the order of its input"),
        "{}",
        a.source
    );
}

#[test]
fn only_a_dimension_records_an_arrival() {
    let p = read_package(&package(), &[]);
    let t = translate(
        &p,
        &shop(),
        &Settings {
            package: "shop etl".into(),
            source_database: Some("shop".into()),
            ..Default::default()
        },
    );
    for m in &t.report.models {
        assert_eq!(
            m.arrival.is_some(),
            m.name == "gold__dim_customer",
            "{}",
            m.name
        );
    }
}
