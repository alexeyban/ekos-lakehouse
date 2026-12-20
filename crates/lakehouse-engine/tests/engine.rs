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

/// Pagila has them all; iDempiere had none, and silver failed on them.
#[tokio::test]
async fn a_table_made_from_a_query_keeps_uuids_lists_and_times() {
    let l = lake().await;
    let first = "SELECT arrow_cast(X'000102030405060708090a0b0c0d0e0f', 'FixedSizeBinary(16)') AS u, \
                 make_array('a', NULL, 'b') AS words, \
                 arrow_cast(make_array(1.5), 'List(Float32)') AS vector, \
                 CAST('10:20:30.123456' AS TIME) AS at, 1 AS last";
    l.table("first", first, None).await;
    let t = l
        .table("second", "SELECT * FROM iceberg.s.first", None)
        .await;
    let s = t.metadata().current_schema();
    let types: Vec<String> = s
        .as_struct()
        .fields()
        .iter()
        .map(|f| match f.field_type.as_ref() {
            Type::List(e) => format!("list<{}>", e.element_field.field_type),
            t => t.to_string(),
        })
        .collect();
    assert_eq!(
        types,
        ["uuid", "list<string>", "list<float>", "time", "long"]
    );
    // Replaced again by the same query, the columns are the same ones.
    let df = l.engine.query("SELECT * FROM iceberg.s.first");
    let df = df.await.unwrap();
    let schema = schema_of(&session::columns(&df).await.unwrap()).unwrap();
    assert!(
        ekos_lakehouse_engine::schema::next(&t, &schema)
            .unwrap()
            .is_none()
    );
    for name in ["first", "second"] {
        let sql = format!(
            "SELECT encode(arrow_cast(u, 'Binary'), 'hex'), words[3], vector[1], at FROM iceberg.s.{name}"
        );
        let got = l.rows(&sql).await.unwrap();
        let got: Vec<&str> = got[0].iter().map(|v| v.as_deref().unwrap()).collect();
        let hex = "000102030405060708090a0b0c0d0e0f";
        assert_eq!(got, [hex, "b", "1.5", "10:20:30.123456"], "{name}");
    }
}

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
    async fn forget(&self, id: &TableIdent) -> Result<()> {
        self.inner.forget(id).await
    }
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
            inner: Embedded::sqlite(&l.dir.path().join("c.db"), &wh, Default::default())
                .await
                .unwrap(),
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

/// Every way rows can change, each strategy, with and without partitions, against a model kept in memory.
#[tokio::test]
async fn chosen_rows_change_in_one_snapshot_whatever_the_strategy() {
    use ekos_lakehouse_engine::rewrite::{Rewrite, Strategy, TARGET, rewrite};
    let l = lake().await;
    for by in [None, Some("part")] {
        for s in [Strategy::MergeOnRead, Strategy::CopyOnWrite] {
            let name = format!("rw_{}_{}", s.name(), by.is_some());
            l.table(&name, ROWS, by).await;
            l.append(
                &name,
                "SELECT 200 AS id, 'b' AS part, CAST(1 AS DECIMAL(12, 2)) AS amount",
            )
            .await;
            let run = async |rows: &str, gone: Option<&str>| {
                let t = l.cat().load(&id(&name)).await.unwrap();
                let r = Rewrite {
                    rows,
                    gone,
                    columns: None,
                    strategy: Some(s),
                };
                rewrite(&l.engine, &t, vec![], r).await
            };
            // Ids 1 to 10 get another amount, 5 of them move partition, 300 is new, 11 to 15 go.
            let changed = format!(
                "SELECT id, CASE WHEN id <= 5 THEN 'c' ELSE part END AS part, \
                 CAST(amount + 1000 AS DECIMAL(12, 2)) AS amount, _file, _pos FROM {TARGET} WHERE id <= 10 \
                 UNION ALL SELECT 300, 'z', CAST(3 AS DECIMAL(12, 2)), NULL, NULL"
            );
            let gone = format!("SELECT _file, _pos FROM {TARGET} WHERE id BETWEEN 11 AND 15");
            let r = run(&changed, Some(&gone)).await.unwrap();
            assert_eq!((r.replaced, r.added, r.strategy), (15, 1, s));
            let check = format!(
                "SELECT count(*), count(DISTINCT id), sum(id), sum(amount), \
                 sum(CASE WHEN part = 'c' THEN 1 ELSE 0 END) FROM iceberg.s.{name}"
            );
            let row = |v: &[&str]| vec![v.iter().map(|v| Some(v.to_string())).collect::<Vec<_>>()];
            // 1..100 = 5050, less 65, and 200 and 300.
            let want = row(&["97", "97", "5485", "14989.00", "5"]);
            assert_eq!(l.rows(&check).await.unwrap(), want, "{name}");
            // Over rows deleted by place already: the places of the rest are still right.
            let again = format!(
                "SELECT id, part, CAST(0 AS DECIMAL(12, 2)) AS amount, _file, _pos FROM {TARGET} WHERE id IN (16, 300)"
            );
            run(&again, None).await.unwrap();
            let want = row(&["97", "97", "5485", "14970.00", "5"]);
            assert_eq!(l.rows(&check).await.unwrap(), want, "{name}, again");
            // One row of the table, two new versions.
            let twice = format!(
                "SELECT id, part, amount, _file, _pos FROM {TARGET} WHERE id = 1 UNION ALL \
                                 SELECT id, part, amount, _file, _pos FROM {TARGET} WHERE id = 1"
            );
            let e = run(&twice, None).await.unwrap_err().to_string();
            assert!(e.contains("not unique"), "{e}");
            assert_eq!(l.rows(&check).await.unwrap(), want);
            let none = format!("SELECT id, part, amount, _file, _pos FROM {TARGET} WHERE false");
            assert_eq!(run(&none, None).await.unwrap().written.snapshot_id, None);
        }
    }
}

#[tokio::test]
async fn a_rewrite_that_met_another_writer_is_refused_and_new_columns_are_null_in_old_rows() {
    use ekos_lakehouse_engine::rewrite::{Rewrite, Strategy, TARGET, rewrite};
    use ekos_lakehouse_engine::schema;
    let l = lake().await;
    for s in [Strategy::MergeOnRead, Strategy::CopyOnWrite] {
        let name = format!("wider_{}", s.name());
        let old = l.table(&name, ROWS, None).await;
        l.append(&name, ROWS).await;
        let sql = format!(
            "SELECT id, part, amount, 'new' AS note, _file, _pos FROM {TARGET} WHERE id = 1"
        );
        let mut want: Vec<(String, Type)> = old
            .metadata()
            .current_schema()
            .as_struct()
            .fields()
            .iter()
            .map(|f| (f.name.clone(), (*f.field_type).clone()))
            .collect();
        want.push(("note".into(), Type::Primitive(PrimitiveType::String)));
        let columns = schema::next(&old, &schema::of(&want).unwrap()).unwrap();
        let go = async |t: &Table| {
            let r = Rewrite {
                rows: &sql,
                gone: None,
                columns: columns.clone(),
                strategy: Some(s),
            };
            rewrite(&l.engine, t, vec![], r).await
        };
        // Built on a state the table has left.
        assert!(format!("{:#}", go(&old).await.unwrap_err()).contains("run the step again"));
        let now = l.cat().load(&id(&name)).await.unwrap();
        go(&now).await.unwrap();
        let q = format!("SELECT count(*), count(note), min(note) FROM iceberg.s.{name}");
        let got = l.rows(&q).await.unwrap();
        assert_eq!(got[0], ["200", "2", "new"].map(|v| Some(v.to_string())));
    }
}

#[tokio::test]
async fn is_distinct_from_ends_where_it_ends() {
    let l = lake().await;
    for (sql, want) in [
        ("SELECT false IS DISTINCT FROM true OR false", "true"),
        ("SELECT false IS DISTINCT FROM true AND false", "false"),
        (
            "SELECT true IS NOT DISTINCT FROM true AND true AND false",
            "false",
        ),
        ("SELECT false IS DISTINCT FROM (true AND false)", "false"),
        (
            "SELECT count(*) FROM (VALUES (1, 2), (1, 1)) AS t(a, b) WHERE a IS DISTINCT FROM b OR b = 1",
            "2",
        ),
        (
            "SELECT false OR false IS DISTINCT FROM true OR false",
            "true",
        ),
    ] {
        assert_eq!(l.one(sql).await, want, "{sql}");
    }
}

mod keeping {
    use super::*;
    use ekos_lakehouse_engine::maintain::{Maintained, Policy, Storage, maintain};
    use ekos_lakehouse_engine::rewrite::{Rewrite, Strategy, TARGET, rewrite};
    use std::collections::BTreeSet;
    use std::time::{Duration, SystemTime};

    const DAY: Duration = Duration::from_secs(86_400);

    fn files(dir: &Path) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.extend(files(&p));
            } else {
                out.insert(p.display().to_string());
            }
        }
        out
    }

    fn at_once() -> Policy {
        Policy {
            expire_older_than: Duration::ZERO,
            retain_last: 1,
            ..Default::default()
        }
    }

    async fn run(l: &Lake, name: &str, p: &Policy) -> Maintained {
        let s = Storage::new(&config(l.dir.path())).unwrap();
        maintain(l.cat(), &s, &id(name), p).await.unwrap()
    }

    async fn delete(l: &Lake, name: &str, which: &str) {
        let t = l.cat().load(&id(name)).await.unwrap();
        let r = Rewrite {
            rows: &format!("SELECT id, part, amount, _file, _pos FROM {TARGET} WHERE false"),
            gone: Some(&format!("SELECT _file, _pos FROM {TARGET} WHERE {which}")),
            columns: None,
            strategy: Some(Strategy::MergeOnRead),
        };
        rewrite(&l.engine, &t, vec![], r).await.unwrap();
    }

    #[tokio::test]
    async fn the_rows_stay_and_the_files_go() {
        for by in [None, Some("part")] {
            let l = lake().await;
            l.table("t", ROWS, by).await;
            for i in 0..6 {
                l.append(
                    "t",
                    &format!(
                        "SELECT {i} + 1000 AS id, 'a' AS part, CAST(1 AS DECIMAL(12, 2)) AS amount"
                    ),
                )
                .await;
            }
            delete(&l, "t", "id IN (3, 1002)").await;
            delete(&l, "t", "id BETWEEN 10 AND 40").await;
            let all =
                "SELECT count(*), sum(id), sum(amount), count(DISTINCT part) FROM iceberg.s.t";
            let before = l.rows(all).await.unwrap();
            assert_eq!(before[0][0].as_deref(), Some("73"));
            let on_disk = files(l.dir.path());

            let dry = run(
                &l,
                "t",
                &Policy {
                    dry_run: true,
                    ..at_once()
                },
            )
            .await;
            assert!(dry.compacted > 0 && dry.snapshots_expired == 8, "{dry:?}");
            assert_eq!(files(l.dir.path()), on_disk, "a dry run changed something");

            let seen = l.cat().load(&id("t")).await.unwrap();
            let seen = seen
                .metadata()
                .current_snapshot()
                .unwrap()
                .sequence_number();
            let m = run(&l, "t", &at_once()).await;
            assert!(
                m.compacted >= 6 && m.into <= 2 && m.deletes_applied >= 2,
                "{m:?}"
            );
            assert_eq!((m.snapshots_expired, m.orphans), (9, 0), "{m:?}");
            assert_eq!(l.rows(all).await.unwrap(), before);
            let t = l.cat().load(&id("t")).await.unwrap();
            assert_eq!(t.metadata().snapshots().len(), 1);
            let (data, deletes) = live_files(&t).await.unwrap();
            assert!(deletes.is_empty());
            // The new files are as old as the rows in them: an equality delete another engine commits
            // meanwhile is for those rows too, and would miss a file younger than itself.
            let now = t.metadata().current_snapshot().unwrap();
            let list = t.manifest_list_reader(now).load().await.unwrap();
            for f in list.entries() {
                for e in t.manifest_reader().read(f).await.unwrap().entries() {
                    assert!(!e.is_alive() || e.sequence_number().unwrap() <= seen);
                }
            }
            let parquet = files(l.dir.path())
                .into_iter()
                .filter(|f| f.ends_with(".parquet"));
            assert_eq!(
                parquet.count(),
                data.len(),
                "a file nothing needs is still there"
            );

            // A second time there is nothing to do, and the table still takes rows.
            let again = run(&l, "t", &at_once()).await;
            assert_eq!(again, Maintained::default());
            l.append("t", ROWS).await;
            assert_eq!(l.one("SELECT count(*) FROM iceberg.s.t").await, "173");
        }
    }

    #[tokio::test]
    async fn what_somebody_may_need_is_kept() {
        let l = lake().await;
        l.table("t", ROWS, None).await;
        let first = l.cat().load(&id("t")).await.unwrap();
        // A tag on the first snapshot.
        let tag = Staged {
            snapshot_id: 0,
            written: vec![],
            updates: vec![TableUpdate::SetSnapshotRef {
                ref_name: "audit".into(),
                reference: iceberg::spec::SnapshotReference::new(
                    first.metadata().current_snapshot_id().unwrap(),
                    iceberg::spec::SnapshotRetention::Tag {
                        max_ref_age_ms: None,
                    },
                ),
            }],
            requirements: vec![],
        };
        assert!(matches!(
            l.cat().commit(&first, &tag).await.unwrap(),
            Outcome::Committed
        ));
        for _ in 0..3 {
            l.append("t", ROWS).await;
        }
        let plant = |name: &str, age: Duration| {
            let root = first
                .metadata()
                .location()
                .trim_start_matches("file://")
                .to_string();
            let p = Path::new(&root).join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let f = std::fs::File::create(&p).unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
            p
        };
        let old = plant("data/left-over.parquet", 10 * DAY);
        let old_meta = plant("metadata/left-over-m0.avro", 10 * DAY);
        let young = plant("data/being-written.parquet", DAY);
        let other = plant("notes/readme.txt", 100 * DAY);
        let m = run(&l, "t", &at_once()).await;
        assert!(!old.exists() && !old_meta.exists() && young.exists() && other.exists());
        assert_eq!((m.orphans, m.snapshots_expired), (2, 2), "{m:?}");
        assert!(m.notes.iter().any(|n| n.contains("beside data/")), "{m:?}");
        // The tagged snapshot can still be read.
        let t = l.cat().load(&id("t")).await.unwrap();
        let s = first.metadata().current_snapshot_id().unwrap();
        let rows = t
            .scan()
            .snapshot_id(s)
            .build()
            .unwrap()
            .to_arrow()
            .await
            .unwrap();
        let rows: Vec<_> = futures::TryStreamExt::try_collect(rows).await.unwrap();
        assert_eq!(
            rows.iter()
                .map(|b: &datafusion::arrow::array::RecordBatch| b.num_rows())
                .sum::<usize>(),
            100
        );

        // Young snapshots stay whatever their number.
        l.append("t", ROWS).await;
        let m = run(
            &l,
            "t",
            &Policy {
                retain_last: 1,
                ..Default::default()
            },
        )
        .await;
        assert_eq!(m.snapshots_expired, 0);
        let s = Storage::new(&config(l.dir.path())).unwrap();
        let hasty = Policy {
            orphans_older_than: Duration::from_secs(60),
            ..Default::default()
        };
        assert!(maintain(l.cat(), &s, &id("t"), &hasty).await.is_err());
    }
}
