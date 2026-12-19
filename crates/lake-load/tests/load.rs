//! Loads from a source made of rows in memory, into an embedded lake in a temporary directory.

use anyhow::{Result, bail};
use cdc_core::envelope::{Column, TableDef, TableId};
use cdc_core::logical;
use cdc_core::read::{ReadRequest, Row, RowSink, table_def};
use cdc_core::schema::{Schema, Type};
use ekos_lakehouse_bronze::plan::TablePlan;
use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::text;
use ekos_lakehouse_lake_load::watermark::{Value, condition};
use ekos_lakehouse_lake_load::{Loaded, Run, TableSource, load, target};
use serde_json::{Value as Json, json};
use std::sync::{Arc, Mutex};

/// 2024-01-01 00:00:00, microseconds.
const DAY0: i64 = 1_704_067_200_000_000;

#[derive(Default)]
struct Fake {
    columns: Vec<(&'static str, Schema)>,
    rows: Vec<Row>,
    /// Fails after this many rows.
    breaks: Option<usize>,
    /// Ends without a word, as a panicking driver does.
    panics: bool,
    asked: Mutex<Vec<ReadRequest>>,
}

impl TableSource for Fake {
    fn read(&self, req: &ReadRequest, sink: &mut dyn RowSink) -> Result<u64> {
        self.asked.lock().unwrap().push(req.clone());
        let names: Vec<&str> = self.columns.iter().map(|c| c.0).collect();
        let picked = req.pick(&names)?;
        let cols = picked.iter().map(|i| Column {
            name: names[*i].into(),
            schema: self.columns[*i].1.clone(),
        });
        let def: TableDef = table_def(
            TableId::new("d", &req.schema, &req.table),
            cols.collect(),
            &[],
        );
        sink.table(&def)?;
        for (n, r) in self.rows.iter().enumerate() {
            if self.breaks == Some(n) {
                bail!("the connection was lost");
            }
            assert!(!self.panics || n == 0, "a driver's panic");
            sink.rows(vec![picked.iter().map(|i| r[*i].clone()).collect()])?;
        }
        Ok(self.rows.len() as u64)
    }
    fn at_or_after(&self, column: &str, ty: &str, v: Value) -> Result<String> {
        condition(
            "io.debezium.connector.postgresql.PostgresConnector",
            column,
            ty,
            v,
        )
    }
}

fn int() -> Schema {
    Schema::new(Type::Int64).optional(true)
}
fn txt() -> Schema {
    Schema::new(Type::String).optional(true)
}
fn time() -> Schema {
    Schema::new(Type::Int64)
        .optional(true)
        .named(logical::MICRO_TIMESTAMP)
        .version(1)
}

fn plan(mode: Json, cols: &[(&str, &str)]) -> TablePlan {
    let cols: Vec<Json> = cols
        .iter()
        .map(|(n, t)| {
            json!({"column": n, "pg_type": t, "trino_type": t, "iceberg_type": t, "expr": n,
                   "lossiness": "exact", "rule": "r", "rationale": "", "compare": null})
        })
        .collect();
    serde_json::from_value(json!({
        "schema": "App", "table": "ORDERS", "namespace": "bronze_App", "primary_key": ["ID"],
        "decision": {"mode": mode, "evidence": [], "notes": []}, "columns": cols
    }))
    .unwrap()
}

fn full() -> Json {
    json!({"mode": "full"})
}
fn incremental() -> Json {
    json!({"mode": "incremental", "watermark": "UPDATED", "keyset_deletes": false})
}

struct Lake {
    engine: Engine,
    _dir: tempfile::TempDir,
}

async fn lake() -> Lake {
    let dir = tempfile::tempdir().unwrap();
    let c: LakeConfig = toml::from_str(&format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.path().display()
    ))
    .unwrap();
    Lake {
        engine: Engine::open(&c).await.unwrap(),
        _dir: dir,
    }
}

impl Lake {
    async fn load(&self, s: Fake, t: &TablePlan, run: &str) -> (Result<Loaded>, Vec<ReadRequest>) {
        let s = Arc::new(s);
        let run = Run {
            id: run.into(),
            lsn: "0/1".into(),
        };
        let r = load(&self.engine, s.clone(), t, &run).await;
        let asked = s.asked.lock().unwrap().clone();
        (r, asked)
    }
    async fn rows(&self, select: &str) -> Vec<String> {
        let sql = format!("SELECT {select} FROM iceberg.bronze_app.orders ORDER BY 1, 2");
        let df = self.engine.query(&sql).await.unwrap();
        let rows = text::rows(&df.collect().await.unwrap()).unwrap();
        let cell = |c: Option<String>| c.unwrap_or_else(|| "-".into());
        rows.into_iter()
            .map(|r| r.into_iter().map(cell).collect::<Vec<_>>().join("|"))
            .collect()
    }
}

fn orders(rows: &[(i64, &str)]) -> Fake {
    Fake {
        columns: vec![("ID", int()), ("NOTE", txt())],
        rows: rows.iter().map(|(i, n)| vec![json!(i), json!(n)]).collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_full_load_replaces_the_rows_and_marks_them() {
    let l = lake().await;
    let t = plan(full(), &[("ID", "bigint"), ("NOTE", "varchar")]);
    assert_eq!(target(&t).unwrap().to_string(), "bronze_app.orders");
    let (r, asked) = l.load(orders(&[(1, "a"), (2, "b")]), &t, "r1").await;
    let r = r.unwrap();
    assert_eq!((r.mode, r.rows, r.files), ("full", 2, 1));
    assert_eq!(asked[0].columns, ["ID", "NOTE"]);
    l.load(orders(&[(3, "c")]), &t, "r2").await.0.unwrap();
    let got = l
        .rows("id, note, _ekos_op, _ekos_run_id, _ekos_source_lsn")
        .await;
    assert_eq!(got, ["3|c|load|r2|0/1"]);
    // An emptied source empties bronze.
    let r = l.load(orders(&[]), &t, "r3").await.0.unwrap();
    assert_eq!((r.rows, l.rows("id, note").await.len()), (0, 0));
}

#[tokio::test]
async fn a_read_that_fails_leaves_bronze_as_it_was() {
    let l = lake().await;
    let t = plan(full(), &[("ID", "bigint"), ("NOTE", "varchar")]);
    l.load(orders(&[(1, "a")]), &t, "r1").await.0.unwrap();
    let broken = Fake {
        breaks: Some(1),
        ..orders(&[(7, "x"), (8, "y")])
    };
    let e = format!("{:#}", l.load(broken, &t, "r2").await.0.unwrap_err());
    assert!(e.contains("the connection was lost"), "{e}");
    let silent = Fake {
        panics: true,
        ..orders(&[(7, "x"), (8, "y")])
    };
    let e = format!("{:#}", l.load(silent, &t, "r3").await.0.unwrap_err());
    assert!(e.contains("ended before the table did"), "{e}");
    assert_eq!(l.rows("id, note").await, ["1|a"]);
}

#[tokio::test]
async fn a_full_load_takes_the_plans_columns_in_the_same_snapshot() {
    let l = lake().await;
    let t = plan(full(), &[("ID", "integer"), ("NOTE", "varchar")]);
    l.load(orders(&[(1, "a")]), &t, "r1").await.0.unwrap();
    let id = target(&t).unwrap();
    let before = l.engine.catalog.load(&id).await.unwrap();
    let old = before
        .metadata()
        .current_schema()
        .field_by_name("note")
        .unwrap()
        .id;
    // ID is wider, NOTE is now a number (another column of the same name), and CITY is new.
    let t = plan(
        full(),
        &[("ID", "bigint"), ("NOTE", "bigint"), ("CITY", "varchar")],
    );
    let s = Fake {
        columns: vec![("ID", int()), ("NOTE", int()), ("CITY", txt())],
        rows: vec![vec![json!(5_000_000_000_i64), json!(9), json!("żółć")]],
        ..Default::default()
    };
    l.load(s, &t, "r2").await.0.unwrap();
    assert_eq!(l.rows("id, note, city").await, ["5000000000|9|żółć"]);
    let after = l.engine.catalog.load(&id).await.unwrap();
    let m = after.metadata();
    assert_eq!(m.snapshots().len(), 2);
    assert_eq!(
        m.current_snapshot().unwrap().schema_id(),
        Some(m.current_schema_id())
    );
    assert_ne!(m.current_schema().field_by_name("note").unwrap().id, old);
    let n = m.current_schema().as_struct().fields().len();
    assert_eq!(n, 3 + 4);
}

fn changes(rows: &[(i64, &str, i64)]) -> Fake {
    Fake {
        columns: vec![("ID", int()), ("NOTE", txt()), ("UPDATED", time())],
        rows: rows
            .iter()
            .map(|(i, n, at)| vec![json!(i), json!(n), json!(DAY0 + at)])
            .collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn an_incremental_load_starts_at_the_highest_watermark() {
    let l = lake().await;
    let cols = [
        ("ID", "bigint"),
        ("NOTE", "varchar"),
        ("UPDATED", "timestamp(6)"),
    ];
    let t = plan(incremental(), &cols);
    let (r, asked) = l
        .load(changes(&[(1, "a", 10), (2, "b", 20)]), &t, "r1")
        .await;
    assert_eq!((r.unwrap().from, asked[0].predicate.clone()), (None, None));
    let (r, asked) = l.load(changes(&[(2, "b2", 20)]), &t, "r2").await;
    let r = r.unwrap();
    assert_eq!((r.mode, r.rows), ("incremental", 1));
    let want = "\"UPDATED\" >= TIMESTAMP '2024-01-01 00:00:00.000019'";
    assert_eq!(asked[0].predicate.as_deref(), Some(want));
    assert_eq!(
        l.rows("id, note, _ekos_op").await,
        ["1|a|upsert", "2|b|upsert", "2|b2|upsert"]
    );
    // The latest version of a key is the one loaded last.
    let newest = l
        .rows("id, first_value(note) OVER (PARTITION BY id ORDER BY _ekos_loaded_at DESC)")
        .await;
    assert_eq!(newest, ["1|a", "2|b2", "2|b2"]);
    // Nothing new is no snapshot.
    let r = l.load(changes(&[]), &t, "r3").await.0.unwrap();
    assert_eq!((r.rows, r.snapshot_id), (0, None));
}

#[tokio::test]
async fn an_incremental_tables_columns_follow_the_plan_and_rows_keep_their_values() {
    let l = lake().await;
    let t = plan(
        incremental(),
        &[
            ("ID", "integer"),
            ("NOTE", "varchar"),
            ("UPDATED", "timestamp(6)"),
        ],
    );
    l.load(changes(&[(1, "a", 10)]), &t, "r1").await.0.unwrap();
    // ID widens, NOTE is renamed, CITY is new; the source no longer has… nothing: that is the next load.
    let cols = [
        ("ID", "bigint"),
        ("REMARK", "varchar"),
        ("UPDATED", "timestamp(6)"),
        ("CITY", "varchar"),
    ];
    let mut t2 = plan(incremental(), &cols);
    t2.renames = serde_json::from_value(json!([{"from": "NOTE", "to": "REMARK"}])).unwrap();
    let s = || Fake {
        columns: vec![
            ("ID", int()),
            ("REMARK", txt()),
            ("UPDATED", time()),
            ("CITY", txt()),
        ],
        rows: vec![vec![json!(2), json!("b"), json!(DAY0 + 30), json!("X")]],
        ..Default::default()
    };
    l.load(s(), &t2, "r2").await.0.unwrap();
    assert_eq!(l.rows("id, remark, city").await, ["1|a|-", "2|b|X"]);
    // A column the source dropped stays in bronze, empty for new rows.
    let t3 = plan(
        incremental(),
        &[("ID", "bigint"), ("UPDATED", "timestamp(6)")],
    );
    let s = Fake {
        columns: vec![("ID", int()), ("UPDATED", time())],
        rows: vec![vec![json!(3), json!(DAY0 + 40)]],
        ..Default::default()
    };
    l.load(s, &t3, "r3").await.0.unwrap();
    assert_eq!(
        l.rows("id, remark, city").await,
        ["1|a|-", "2|b|X", "3|-|-"]
    );
    // A type the loaded rows cannot take is refused, and says what to do.
    let t4 = plan(
        incremental(),
        &[("ID", "varchar"), ("UPDATED", "timestamp(6)")],
    );
    let e = l
        .load(changes(&[]), &t4, "r4")
        .await
        .0
        .unwrap_err()
        .to_string();
    assert!(e.contains("Reload"), "{e}");
}

#[tokio::test]
async fn a_cdc_table_is_made_and_not_read() {
    let l = lake().await;
    let t = plan(json!({"mode": "cdc"}), &[("ID", "bigint")]);
    let (r, asked) = l.load(orders(&[(1, "a")]), &t, "r1").await;
    assert_eq!((r.unwrap().mode, asked.len()), ("cdc", 0));
    assert!(l.rows("id, _ekos_op").await.is_empty());
}

#[tokio::test]
async fn a_column_the_source_lacks_is_named() {
    let l = lake().await;
    let t = plan(full(), &[("ID", "bigint"), ("GONE", "varchar")]);
    let e = format!(
        "{:#}",
        l.load(orders(&[(1, "a")]), &t, "r1").await.0.unwrap_err()
    );
    assert!(e.contains("GONE"), "{e}");
}
