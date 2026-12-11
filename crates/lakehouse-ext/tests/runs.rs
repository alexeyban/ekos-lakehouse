//! EKOS RFC 0295: `lakehouse runs` lists every recorded run, so the docs can compute medians.

use ekos_lakehouse_ext::{facts, monitor};
use ekos_ledger::KnowledgeStore;

fn report(table: &str, layer: &str, run: &str, ok: bool, rows: i64, ms: u64) -> facts::RunReport {
    facts::RunReport {
        table: table.into(),
        layer: layer.into(),
        run_id: run.into(),
        status: if ok { "ok" } else { "failed" }.into(),
        rows: Some(rows),
        duration_ms: Some(ms),
        snapshot_id: None,
        message: None,
    }
}

#[test]
fn every_run_is_kept_in_order_per_layer_and_table() {
    let dir = tempfile::tempdir().unwrap();
    let store: Box<dyn KnowledgeStore> =
        Box::new(ekos_ledger::Ledger::open(&dir.path().join("ledger.db")).unwrap());
    for r in [
        report("public.orders", "bronze", "r2", false, 0, 900),
        report("public.customers", "bronze", "r1", true, 10, 100),
        report("public.orders", "bronze", "r1", true, 100, 2000),
        report("public.orders", "silver", "r1", true, 100, 300),
    ] {
        facts::record_run(store.as_ref(), &r).unwrap();
    }
    let runs = monitor::run_history(store.as_ref()).unwrap();
    let keys: Vec<(&str, &str, &str)> = runs
        .iter()
        .map(|r| (r.layer.as_str(), r.table.as_str(), r.run_id.as_str()))
        .collect();
    assert_eq!(keys.len(), 4, "a failed run is history too");
    assert_eq!(keys[0], ("bronze", "public.customers", "r1"));
    assert!(
        keys[1..3]
            .iter()
            .all(|k| k.1 == "public.orders" && k.0 == "bronze")
    );
    assert_eq!(keys[3], ("silver", "public.orders", "r1"));
    let orders: Vec<_> = runs
        .iter()
        .filter(|r| r.table == "public.orders" && r.layer == "bronze")
        .collect();
    assert!(orders.iter().any(|r| !r.ok && r.duration_ms == Some(900)));
    assert!(monitor::render_runs(&runs).contains("failed"));
}
