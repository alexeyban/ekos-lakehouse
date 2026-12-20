//! The engine offline: an embedded catalog and a warehouse in a temporary directory.

use anyhow::Result;
use ekos_lakehouse_engine::catalog::{Embedded, LakeCatalog, Outcome};
use ekos_lakehouse_engine::commit::{Change, Staged, commit, stage};
use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::write::{append, live_files, replace, schema_of};
use ekos_lakehouse_engine::{session, text};
use iceberg::spec::{NestedField, Operation, PrimitiveType, Transform, Type, UnboundPartitionSpec};
use iceberg::table::Table;
use iceberg::{TableIdent, TableRequirement, TableUpdate};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

struct Lake {
    dir: tempfile::TempDir,
    engine: Engine,
}

fn config(dir: &Path) -> LakeConfig {
    toml::from_str(&format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.display()
    ))
    .unwrap()
}

async fn lake() -> Lake {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::open(&config(dir.path())).await.unwrap();
    Lake { dir, engine }
}

fn id(name: &str) -> TableIdent {
    TableIdent::from_strs(["s", name]).unwrap()
}

impl Lake {
    fn cat(&self) -> &dyn LakeCatalog {
        self.engine.catalog.as_ref()
    }

    async fn table(&self, name: &str, sql: &str, by: Option<&str>) -> Table {
        let df = self.engine.query(sql).await.unwrap();
        let schema = schema_of(&session::columns(&df).await.unwrap()).unwrap();
        let spec = by.map(|c| {
            UnboundPartitionSpec::builder()
                .add_partition_field(schema.field_by_name(c).unwrap().id, c, Transform::Identity)
                .unwrap()
                .build()
        });
        self.cat().create(&id(name), schema, spec).await.unwrap();
        self.append(name, sql).await;
        self.cat().load(&id(name)).await.unwrap()
    }

    async fn append(&self, name: &str, sql: &str) {
        let t = self.cat().load(&id(name)).await.unwrap();
        let rows = self.engine.query(sql).await.unwrap();
        append(self.cat(), &t, rows.execute_stream().await.unwrap())
            .await
            .unwrap();
    }

    async fn rows(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>> {
        text::rows(&self.engine.query(sql).await?.collect().await?)
    }

    async fn one(&self, sql: &str) -> String {
        self.rows(sql).await.unwrap()[0][0]
            .clone()
            .unwrap_or_default()
    }
}

const ROWS: &str = "SELECT value AS id, CASE WHEN value % 3 = 0 THEN 'a' ELSE 'b' END AS part, \
     CAST(value AS DECIMAL(12, 2)) AS amount FROM generate_series(1, 100)";

#[tokio::test]
async fn rows_are_appended_and_replaced_in_one_snapshot_each() {
    let l = lake().await;
    for by in [None, Some("part")] {
        let name = if by.is_some() { "parts" } else { "plain" };
        l.table(name, ROWS, by).await;
        l.append(name, ROWS).await;
        assert_eq!(
            l.one(&format!("SELECT count(*) FROM iceberg.s.{name}"))
                .await,
            "200"
        );
        let t = l.cat().load(&id(name)).await.unwrap();
        let new = l
            .engine
            .query("SELECT 7 AS id, 'c' AS part, CAST('1.50' AS DECIMAL(12, 2)) AS amount");
        let w = replace(
            l.cat(),
            &t,
            new.await.unwrap().execute_stream().await.unwrap(),
        )
        .await
        .unwrap();
        assert_eq!((w.rows, w.files), (1, 1));
        let got = l
            .rows(&format!("SELECT id, part, amount FROM iceberg.s.{name}"))
            .await
            .unwrap();
        assert_eq!(
            got,
            vec![vec![
                Some("7".into()),
                Some("c".into()),
                Some("1.50".into())
            ]]
        );
        let t = l.cat().load(&id(name)).await.unwrap();
        assert_eq!(t.metadata().snapshots().len(), 3);
        let sum = &t
            .metadata()
            .current_snapshot()
            .unwrap()
            .summary()
            .additional_properties;
        assert_eq!(sum["total-records"], "1");
    }
}

#[tokio::test]
async fn replacing_with_no_rows_empties_the_table_and_appending_none_does_nothing() {
    let l = lake().await;
    let t = l.table("t", ROWS, None).await;
    let none = format!("SELECT * FROM ({ROWS}) WHERE id < 0");
    let q = async || {
        l.engine
            .query(&none)
            .await
            .unwrap()
            .execute_stream()
            .await
            .unwrap()
    };
    assert_eq!(
        append(l.cat(), &t, q().await).await.unwrap().snapshot_id,
        None
    );
    replace(l.cat(), &t, q().await).await.unwrap();
    assert_eq!(l.one("SELECT count(*) FROM iceberg.s.t").await, "0");
}

#[tokio::test]
async fn a_value_the_column_cannot_hold_is_an_error() {
    let l = lake().await;
    let t = l.table("t", "SELECT CAST(1 AS INT) AS n", None).await;
    let big = l.engine.query("SELECT 5000000000 AS n").await.unwrap();
    let e = append(l.cat(), &t, big.execute_stream().await.unwrap()).await;
    assert!(format!("{:#}", e.unwrap_err()).contains("column n"));
    let other = l.engine.query("SELECT 1 AS n, 2 AS extra").await.unwrap();
    assert!(
        append(l.cat(), &t, other.execute_stream().await.unwrap())
            .await
            .is_err()
    );
}

/// The commit rules of RFC 0308 §4.2, each with a writer that got in first.
#[tokio::test]
async fn only_what_is_safe_is_staged_again() {
    let l = lake().await;
    let base = l.table("t", ROWS, None).await;
    let files = async |t: &Table| live_files(t).await.unwrap().0;
    let count = async || l.one("SELECT count(*) FROM iceberg.s.t").await;

    // An append over an append.
    l.append("t", ROWS).await;
    let extra = l.table("other", ROWS, None).await;
    let mut ch = Change::new(Operation::Append);
    ch.add_data = files(&extra).await;
    commit(l.cat(), &base, ch).await.unwrap();
    assert_eq!(count().await, "300");

    // A compaction over an append: the same rows in other files, the appended ones untouched.
    let base = l.cat().load(&id("t")).await.unwrap();
    let compaction = async |t: &Table| {
        let mut c = Change::new(Operation::Replace);
        c.remove = files(t)
            .await
            .iter()
            .map(|f| f.file_path().to_string())
            .collect();
        let copy = l.table("copy", "SELECT * FROM iceberg.s.t", None).await;
        c.add_data = files(&copy).await;
        l.cat().drop_table(&id("copy")).await.unwrap();
        c.data_sequence = Some(t.metadata().current_snapshot().unwrap().sequence_number());
        c
    };
    let ch = compaction(&base).await;
    l.append("t", ROWS).await;
    commit(l.cat(), &base, ch).await.unwrap();
    assert_eq!(count().await, "400");

    // A compaction over a change of rows: refused, or the replaced rows would come back.
    let base = l.cat().load(&id("t")).await.unwrap();
    let ch = compaction(&base).await;
    let one = l.engine.query(&format!("{ROWS} LIMIT 1")).await.unwrap();
    replace(l.cat(), &base, one.execute_stream().await.unwrap())
        .await
        .unwrap();
    let e = commit(l.cat(), &base, ch).await.unwrap_err().to_string();
    assert!(e.contains("run the step again"), "{e}");
    assert_eq!(count().await, "1");

    // A replace over an append: refused, its rows were computed without the appended ones.
    let base = l.cat().load(&id("t")).await.unwrap();
    l.append("t", ROWS).await;
    let one = l.engine.query(&format!("{ROWS} LIMIT 1")).await.unwrap();
    assert!(
        replace(l.cat(), &base, one.execute_stream().await.unwrap())
            .await
            .is_err()
    );
    assert_eq!(count().await, "101");
}

/// A catalog that loses its first answer, before or after it committed.
#[derive(Debug)]
struct Flaky {
    inner: Embedded,
    calls: AtomicU32,
    committed_first: bool,
}

#[async_trait::async_trait]
impl LakeCatalog for Flaky {
    async fn find(&self, id: &TableIdent) -> Result<Option<Table>> {
        self.inner.find(id).await
    }
    async fn create(
        &self,
        id: &TableIdent,
        s: iceberg::spec::Schema,
        p: Option<UnboundPartitionSpec>,
    ) -> Result<Table> {
        self.inner.create(id, s, p).await
    }
    async fn drop_table(&self, id: &TableIdent) -> Result<()> {
        self.inner.drop_table(id).await
    }
    async fn namespaces(&self) -> Result<Vec<String>> {
        self.inner.namespaces().await
    }
    async fn tables(&self, n: &str) -> Result<Vec<String>> {
        self.inner.tables(n).await
    }
    async fn register(&self, id: &TableIdent, m: &str) -> Result<()> {
        self.inner.register(id, m).await
    }
    async fn commit(&self, base: &Table, c: &Staged) -> Result<Outcome> {
        if self.calls.fetch_add(1, Ordering::SeqCst) > 0 {
            return self.inner.commit(base, c).await;
        }
        if self.committed_first {
            self.inner.commit(base, c).await?;
        }
        Ok(Outcome::Unknown("HTTP 502".into()))
    }
}

#[tokio::test]
async fn a_lost_answer_never_appends_twice_or_not_at_all() {
    for committed_first in [true, false] {
        let l = lake().await;
        let t = l.table("t", ROWS, None).await;
        let wh = format!("{}/wh", l.dir.path().display());
        let flaky = Flaky {
            inner: Embedded::open(&l.dir.path().join("c.db"), &wh, Default::default()).unwrap(),
            calls: AtomicU32::new(0),
            committed_first,
        };
        let rows = l
            .engine
            .query(ROWS)
            .await
            .unwrap()
            .execute_stream()
            .await
            .unwrap();
        append(&flaky, &t, rows).await.unwrap();
        assert_eq!(
            l.one("SELECT count(*) FROM iceberg.s.t").await,
            "200",
            "{committed_first}"
        );
    }
}

#[tokio::test]
async fn a_new_column_is_read_before_the_next_write() {
    let l = lake().await;
    let t = l.table("t", ROWS, None).await;
    let mut fields = t.metadata().current_schema().as_struct().fields().to_vec();
    fields.push(Arc::new(NestedField::optional(
        99,
        "extra",
        Type::Primitive(PrimitiveType::Long),
    )));
    let schema = iceberg::spec::Schema::builder()
        .with_fields(fields)
        .build()
        .unwrap();
    let change = Staged {
        snapshot_id: 0,
        written: vec![],
        updates: vec![
            TableUpdate::AddSchema { schema },
            TableUpdate::SetCurrentSchema { schema_id: -1 },
        ],
        requirements: vec![TableRequirement::UuidMatch {
            uuid: t.metadata().uuid(),
        }],
    };
    assert_eq!(
        l.cat().commit(&t, &change).await.unwrap(),
        Outcome::Committed
    );
    let t = l.cat().load(&id("t")).await.unwrap();
    // When this fails, iceberg-rust reads the current schema itself: drop `with_current_schema`.
    assert!(t.scan().select(["extra"]).build().is_err());
    assert!(
        session::with_current_schema(&t)
            .unwrap()
            .scan()
            .select(["extra"])
            .build()
            .is_ok()
    );
    assert_eq!(
        l.one("SELECT count(*) - count(extra) FROM iceberg.s.t")
            .await,
        "100"
    );
}

/// Each would change something; `COPY` wrote a file on the host in the spike.
#[tokio::test]
async fn the_read_path_takes_only_queries() {
    let l = lake().await;
    l.table("t", ROWS, None).await;
    let f = l.dir.path().join("written.csv");
    for sql in [
        format!("COPY (SELECT 1 AS x) TO '{}'", f.display()),
        format!("COPY (SELECT 1 AS x) TO '{}' STORED AS CSV", f.display()),
        format!(
            "EXPLAIN ANALYZE COPY (SELECT 1 AS x) TO '{}' STORED AS CSV",
            f.display()
        ),
        format!(
            "CREATE EXTERNAL TABLE x STORED AS CSV LOCATION '{}/c.db'",
            l.dir.path().display()
        ),
        "CREATE TABLE x AS SELECT 1 AS a".into(),
        "CREATE VIEW v AS SELECT 1 AS a".into(),
        "INSERT INTO iceberg.s.t SELECT * FROM iceberg.s.t".into(),
        "DELETE FROM iceberg.s.t".into(),
        "DROP TABLE iceberg.s.t".into(),
        "SET datafusion.sql_parser.dialect = 'postgres'".into(),
        format!("SELECT * FROM '{}/c.db'", l.dir.path().display()),
        "SELECT 1; SELECT 2".into(),
    ] {
        assert!(l.rows(&sql).await.is_err(), "accepted: {sql}");
    }
    assert!(!f.exists());
    assert_eq!(l.one("SELECT count(*) FROM iceberg.s.t").await, "100");
}

#[tokio::test]
async fn a_staged_change_names_files_that_are_there() {
    let l = lake().await;
    let t = l.table("t", ROWS, None).await;
    let mut ch = Change::new(Operation::Overwrite);
    ch.remove.insert("file:///not/a/file.parquet".into());
    let e = stage(&t, ch).await.unwrap_err().to_string();
    assert!(e.contains("not in the table's current snapshot"), "{e}");
}

/// iceberg-datafusion takes a cast off a column, and half of an `AND` out of a `NOT`, before it gives the
/// condition to the scan; the rows lost there are lost for good.
#[tokio::test]
async fn a_condition_the_scan_would_misread_is_not_given_to_it() {
    let l = lake().await;
    let sql = "SELECT * FROM (VALUES (1, CAST('3.40' AS DECIMAL(5,2)), CAST('2024-01-31 10:00:00' AS TIMESTAMP)), \
               (2, CAST('3.00' AS DECIMAL(5,2)), CAST('2024-01-31 00:00:00' AS TIMESTAMP)), \
               (3, CAST('7.00' AS DECIMAL(5,2)), CAST('2024-02-01 00:00:00' AS TIMESTAMP))) AS t(id, amount, at)";
    l.table("casts", sql, None).await;
    for (condition, rows) in [
        ("CAST(amount AS INTEGER) = 3", "2"),
        ("CAST(amount AS DOUBLE) = 3.4", "1"),
        ("CAST(at AS VARCHAR) LIKE '2024-01%'", "2"),
        ("CAST(at AS DATE) = DATE '2024-01-31'", "2"),
        ("NOT (id < 3 AND amount * 2 > 6.5)", "2"),
        ("id = 2 OR CAST(amount AS INTEGER) = 3", "2"),
        ("id IN (1, 3) AND amount > 3.10", "2"),
        ("CAST(amount AS DECIMAL(5, 1)) = 3.4", "1"),
        ("CAST(amount AS INTEGER) IN (3, 9)", "2"),
        (
            "CAST(at AS TIMESTAMP(0)) = TIMESTAMP '2024-01-31 10:00:00'",
            "1",
        ),
    ] {
        let sql = format!("SELECT count(*) FROM iceberg.s.casts WHERE {condition}");
        let got = l
            .rows(&sql)
            .await
            .map(|r| r[0][0].clone().unwrap_or_default());
        assert_eq!(
            got.map_err(|e| format!("{e:#}")),
            Ok(rows.into()),
            "{condition}"
        );
    }
}
