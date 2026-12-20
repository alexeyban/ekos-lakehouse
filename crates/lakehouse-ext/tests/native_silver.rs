//! EKOS RFC 0310, P4.13: silver's project in the native dialect. `EKOS_NATIVE_SILVER_OUT` and
//! `EKOS_NATIVE_SILVER_PLAN` (a `lakehouse.lock.json`) write one for a real plan, to run
//! `ekos-lakehouse lakehouse check` on.

use ekos_lakehouse_bronze::GoldEngine;
use ekos_lakehouse_bronze::plan::{Plan, PlanSettings, SilverEngine, plan};
use ekos_lakehouse_bronze::{SourceColumn, SourceTable, TypeKind};
use ekos_lakehouse_ext::check::{drift, lint_native};
use ekos_lakehouse_ext::plan_cmd::write;
use ekos_lakehouse_silver::{MaskMethod, SilverSettings};

fn column(name: &str, t: &str) -> SourceColumn {
    SourceColumn {
        name: name.into(),
        pg_type: t.into(),
        kind: TypeKind::Base,
        not_null: true,
        trino_type: Some(t.into()),
        numeric_used: None,
        comment: None,
        enum_labels: vec![],
        pii_candidate: None,
        infinite_values: None,
        attnum: 0,
        has_default: false,
    }
}

fn orders(engine: SilverEngine, gold: GoldEngine) -> Plan {
    let t = SourceTable {
        schema: "SALES".into(),
        oid: 0,
        name: "ORDERS".into(),
        columns: vec![
            column("ORDER_ID", "integer"),
            column("EMAIL", "varchar"),
            column("UPDATED", "timestamp(6)"),
        ],
        primary_key: vec!["ORDER_ID".into()],
        row_estimate: 10,
        update_triggers: vec![ekos_lakehouse_bronze::UpdateTrigger {
            trigger: "t".into(),
            function: "f".into(),
            assigns: vec!["UPDATED".into()],
            body_sha: String::new(),
        }],
        foreign_keys: vec![],
        comment: None,
    };
    let mut s = PlanSettings {
        silver_engine: engine,
        gold_engine: gold,
        ..Default::default()
    };
    s.modes
        .watermarks
        .insert("SALES.ORDERS".into(), "UPDATED".into());
    plan(&[t], &s)
}

#[test]
fn a_native_project_is_generated_whole_and_passes_its_checks() {
    let silver = SilverSettings {
        pii: [("SALES.ORDERS.EMAIL".to_string(), MaskMethod::Hmac)].into(),
        history: vec!["SALES.ORDERS".into()],
        ..Default::default()
    };
    let out = tempfile::tempdir().unwrap();
    let p = orders(SilverEngine::Native, GoldEngine::Duckdb);
    write(&p, &silver, &Default::default(), out.path()).unwrap();
    let read = |f: &str| std::fs::read_to_string(out.path().join(f)).unwrap();
    assert!(read("dbt/dbt_project.yml").contains("\nprofile: ekos_lake\n"));
    assert!(!out.path().join("dbt/profiles.yml").exists());
    let model = read("dbt/models/silver/SALES/SALES__ORDERS.sql");
    for part in [
        "{{ config(materialized='table', schema='silver_SALES', alias='ORDERS') }}",
        "ekos_text(\"email\")",
        "{{ var(\"ekos_pii_key\") }}",
        "\"_ekos_loaded_at\" DESC NULLS LAST",
    ] {
        assert!(model.contains(part), "{part}\n{model}");
    }
    let lint = lint_native(out.path()).unwrap();
    assert!(lint.passed && lint.of == 1, "{lint:?}");
    let d = drift(&p, &silver, &Default::default(), out.path()).unwrap();
    assert!(d.gaps.is_empty(), "{:?}", d.gaps);
    // The lock says whose SQL it is, and a project for Trino does not change.
    assert!(read("lakehouse.lock.json").contains("\"silver-engine\": \"native\""));
    let trino = orders(SilverEngine::Trino, GoldEngine::Trino);
    assert!(
        !serde_json::to_string(&trino)
            .unwrap()
            .contains("silver-engine")
    );

    std::fs::write(
        out.path().join("dbt/models/silver/SALES/x.sql"),
        "select a from b where (c = 1",
    )
    .unwrap();
    assert!(!lint_native(out.path()).unwrap().passed);
}

#[test]
fn trinos_marts_do_not_go_into_a_native_project() {
    let out = tempfile::tempdir().unwrap();
    let p = orders(SilverEngine::Native, GoldEngine::Trino);
    let e = write(&p, &Default::default(), &Default::default(), out.path())
        .err()
        .unwrap();
    assert!(e.to_string().contains("duckdb"), "{e}");
    assert!(
        std::fs::read_dir(out.path()).unwrap().next().is_none(),
        "something was written"
    );
}

#[test]
fn a_real_plan() {
    let (Ok(out), Ok(p)) = (
        std::env::var("EKOS_NATIVE_SILVER_OUT"),
        std::env::var("EKOS_NATIVE_SILVER_PLAN"),
    ) else {
        eprintln!("skipped: EKOS_NATIVE_SILVER_OUT and EKOS_NATIVE_SILVER_PLAN are not set");
        return;
    };
    let mut p: Plan = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    p.settings.silver_engine = SilverEngine::Native;
    p.settings.gold_engine = GoldEngine::Duckdb;
    write(&p, &Default::default(), &Default::default(), out.as_ref()).unwrap();
}
