//! `tests/shop` built step by step, held to what dbt-trino did with it (`record.py`): every row of every
//! table, every test's answer, and dbt's own ids and edges.

use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::write::{append, schema_of};
use ekos_lakehouse_engine::{session, text};
use ekos_lakehouse_lake_run::{Options, Project, Report, build, write};
use iceberg::TableIdent;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn shop() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/shop")
}

fn recorded() -> Value {
    serde_json::from_str(include_str!("dbt-trino.json")).unwrap()
}

fn vars(step: u64) -> Map<String, Value> {
    json!({"step": step}).as_object().unwrap().clone()
}

async fn lake(dir: &Path) -> Arc<Engine> {
    let c: LakeConfig = toml::from_str(&format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.display()
    ))
    .unwrap();
    Arc::new(Engine::open(&c).await.unwrap())
}

async fn table(e: &Engine, ns: &str, name: &str, sql: &str) {
    let df = e.query(sql).await.unwrap();
    let s = schema_of(&session::columns(&df).await.unwrap()).unwrap();
    let id = TableIdent::from_strs([ns, name]).unwrap();
    let t = e.catalog.create(&id, s, None).await.unwrap();
    append(e.catalog.as_ref(), &t, df.execute_stream().await.unwrap())
        .await
        .unwrap();
}

async fn run(e: &Arc<Engine>, root: &Path, step: u64, o: &Options) -> (Arc<Project>, Report) {
    let p = Arc::new(Project::read(root, vars(step)).unwrap());
    let r = build(e.clone(), p.clone(), o, |_| {}).await.unwrap();
    (p, r)
}

/// The run's own moments are told apart by their order, not their values: `run 1` is the first one, and a
/// hash made of one is only a hash.
fn settled(mut rows: Vec<Vec<Option<String>>>, columns: &[String]) -> Vec<Vec<Option<String>>> {
    let at = |n: &str| columns.iter().position(|c| c == n);
    let now = |v: &Option<String>| v.as_ref().is_some_and(|v| !v.starts_with("2024-"));
    let of: Vec<usize> = ["dbt_updated_at", "dbt_valid_from", "dbt_valid_to"]
        .iter()
        .filter_map(|n| at(n))
        .collect();
    let moments: BTreeSet<String> = rows
        .iter()
        .flat_map(|r| of.iter().map(|i| r[*i].clone()))
        .filter(now)
        .flatten()
        .collect();
    for r in &mut rows {
        if let (Some(id), Some(from)) = (at("dbt_scd_id"), at("dbt_updated_at"))
            && now(&r[from])
        {
            assert_eq!(r[id].as_ref().unwrap().len(), 32);
            r[id] = None;
        }
        for i in &of {
            if now(&r[*i]) {
                let n = moments
                    .iter()
                    .position(|m| Some(m) == r[*i].as_ref())
                    .unwrap();
                r[*i] = Some(format!("run {}", n + 1));
            }
        }
    }
    rows.sort();
    rows
}

#[tokio::test(flavor = "multi_thread")]
async fn every_step_leaves_what_dbt_trino_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let e = lake(dir.path()).await;
    table(
        &e,
        "run_src",
        "codes",
        "SELECT * FROM (VALUES ('n'), ('s')) AS t (code)",
    )
    .await;
    let want = recorded();
    for (i, step) in want["steps"].as_array().unwrap().iter().enumerate() {
        let (_, r) = run(&e, &shop(), i as u64 + 1, &Options::default()).await;
        let got: BTreeMap<String, Value> = r
            .outcomes
            .iter()
            .map(|o| (o.id.clone(), json!([o.status.name(), o.failures])))
            .collect();
        let results: BTreeMap<String, Value> =
            serde_json::from_value(step["results"].clone()).unwrap();
        let said: Vec<_> = r
            .outcomes
            .iter()
            .filter(|o| !o.message.is_empty())
            .collect();
        assert_eq!(got, results, "step {}: {said:#?}", i + 1);
        for (t, want) in step["tables"].as_object().unwrap() {
            let columns: Vec<String> = serde_json::from_value(want["columns"].clone()).unwrap();
            let list: Vec<String> = columns
                .iter()
                .map(|c| format!("ekos_text(\"{c}\")"))
                .collect();
            let name = format!("iceberg.run_shop.{}", t.to_lowercase());
            let df = e.query(&format!("SELECT * FROM {name}")).await.unwrap();
            let have: Vec<String> = df
                .schema()
                .fields()
                .iter()
                .map(|f| f.name().clone())
                .collect();
            assert_eq!(have, columns, "step {}, {t}", i + 1);
            let df = e
                .query(&format!("SELECT {} FROM {name}", list.join(", ")))
                .await
                .unwrap();
            let got = text::rows(&df.collect().await.unwrap()).unwrap();
            let want: Vec<Vec<Option<String>>> =
                serde_json::from_value(want["rows"].clone()).unwrap();
            assert_eq!(
                settled(got, &columns),
                settled(want, &columns),
                "step {}, {t}",
                i + 1
            );
        }
    }
}

#[test]
fn the_manifest_has_dbts_ids_and_edges() {
    let p = Project::read(&shop(), vars(5)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let p = Project {
        root: dir.path().into(),
        ..p
    };
    let target = dir.path().join("elsewhere");
    let nothing = Report {
        outcomes: vec![],
        seconds: 0.0,
    };
    write(&p, &nothing, &target).unwrap();
    let got: Value =
        serde_json::from_str(&std::fs::read_to_string(target.join("manifest.json")).unwrap())
            .unwrap();
    let want = recorded();
    let (got, want) = (
        got["nodes"].as_object().unwrap(),
        want["nodes"].as_object().unwrap(),
    );
    let ids = |m: &Map<String, Value>| m.keys().cloned().collect::<BTreeSet<_>>();
    assert_eq!(ids(got), ids(want));
    for (id, w) in want {
        let g = &got[id];
        for k in [
            "name",
            "schema",
            "alias",
            "resource_type",
            "original_file_path",
            "column_name",
        ] {
            if let Some(w) = w.get(k) {
                assert_eq!(&g[k], w, "{id}: {k}");
            }
        }
        let mut edges: Vec<String> =
            serde_json::from_value(g["depends_on"]["nodes"].clone()).unwrap();
        edges.sort();
        assert_eq!(json!(edges), w["depends_on"], "{id}");
        if w["resource_type"] != "test" {
            assert_eq!(g["config"]["materialized"], w["materialized"], "{id}");
        }
    }
}

/// A copy of the project with some files changed, or removed.
fn altered(files: &[(&str, Option<&str>)]) -> tempfile::TempDir {
    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let (p, at) = (e.as_ref().unwrap().path(), to.join(e.unwrap().file_name()));
            if p.is_dir() {
                copy(&p, &at)
            } else {
                assert!(std::fs::copy(&p, &at).is_ok())
            }
        }
    }
    let d = tempfile::tempdir().unwrap();
    copy(&shop(), d.path());
    for (f, t) in files {
        let f = d.path().join(f);
        match t {
            Some(t) => {
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, t).unwrap();
            }
            None => std::fs::remove_file(f).unwrap(),
        }
    }
    d
}

#[test]
fn what_it_does_not_have_stops_it_and_is_named() {
    let main = std::fs::read_to_string(shop().join("dbt_project.yml")).unwrap();
    let trino = main.replace("ekos_lake", "ekos_lakehouse");
    let hook = format!("{main}on-run-start: \"drop table x\"\n");
    let macro_ = "{% macro generate_schema_name(a, b) %}elsewhere{% endmacro %}";
    for (file, content, what) in [
        ("dbt_project.yml", trino.as_str(), "translate"),
        ("dbt_project.yml", &hook, "on-run-start"),
        ("packages.yml", "packages: []", "packages"),
        (
            "macros/mine.sql",
            "{% macro x() %}1{% endmacro %}",
            "macros/mine.sql",
        ),
        (
            "macros/generate_schema_name.sql",
            macro_,
            "macros/generate_schema_name.sql",
        ),
        (
            "models/x.sql",
            "{{ config(post_hook='drop table t') }} select 1 as a",
            "post_hook",
        ),
        (
            "models/x.sql",
            "select {{ dbt_utils.x() }} as a",
            "models/x.sql",
        ),
        (
            "models/x.sql",
            "select * from {{ ref('nothing') }}",
            "nothing",
        ),
        (
            "models/x.sql",
            "select * from {{ source('a', 'b') }}",
            "a.b",
        ),
        (
            "models/x.sql",
            "select * from {{ ref('x') }}",
            "wait for each other",
        ),
        (
            "models/x.sql",
            "{{ config(alias='TOTALS') }} select 1 as a",
            "both write",
        ),
        ("models/x.py", "def model(dbt, s): ...", "Python"),
        ("models/y.yml", "models: [{name: totals}]", "twice"),
        (
            "models/y.yml",
            "models: [{name: raw_customer, data_tests: [my_test]}]",
            "my_test",
        ),
        (
            "models/y.yml",
            "models: [{name: raw_customer, columns: [{name: id, data_tests: [{not_null: {config: {where: 'id > 1'}}}]}]}]",
            "where",
        ),
        ("models/y.yml", "unit_tests: [{name: a}]", "unit_tests"),
        ("seeds/a.csv", "a\n1\n", "seeds"),
    ] {
        let d = altered(&[(file, Some(content))]);
        let e = format!("{:#}", Project::read(d.path(), vars(1)).expect_err(file));
        assert!(e.contains(what), "{file} {content}: {e}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failure_stops_what_reads_it_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let e = lake(dir.path()).await;
    table(
        &e,
        "run_src",
        "codes",
        "SELECT * FROM (VALUES ('n'), ('s')) AS t (code)",
    )
    .await;
    // `totals` cannot be built; the test of `inc_some` fails as an error.
    let d = altered(&[
        (
            "models/totals.sql",
            Some(
                "{{ config(alias='Totals') }} select no_such as region, 1 as total from {{ ref('customer') }}",
            ),
        ),
        (
            "models/late.sql",
            Some("select * from {{ ref('inc_some') }}"),
        ),
        (
            "models/other.sql",
            Some("select * from {{ ref('inc_merge') }}"),
        ),
        (
            "models/z.yml",
            Some("models: [{name: inc_some, columns: [{name: name, data_tests: [not_null]}]}]"),
        ),
    ]);
    let (p, r) = run(&e, d.path(), 1, &Options::default()).await;
    assert!(r.failed());
    let status = |n: &str| {
        let o = r
            .outcomes
            .iter()
            .find(|o| o.id.contains(n))
            .unwrap_or_else(|| panic!("{n}"));
        (o.status.name(), o.failures)
    };
    assert_eq!(status("model.shop.totals"), ("error", None));
    assert_eq!(status("test.shop.totals_reconcile"), ("skipped", None));
    assert_eq!(status("test.shop.unique_totals"), ("skipped", None));
    assert_eq!(
        status("test.shop.not_null_inc_some_name"),
        ("fail", Some(1))
    );
    assert_eq!(status("model.shop.late"), ("skipped", None));
    assert_eq!(status("model.shop.other"), ("success", None));
    assert_eq!(status("snapshot.shop.customer_by_time"), ("success", None));
    let t = p.root.join("target");
    write(&p, &r, &t).unwrap();
    let rr: Value =
        serde_json::from_str(&std::fs::read_to_string(t.join("run_results.json")).unwrap())
            .unwrap();
    assert_eq!(rr["results"].as_array().unwrap().len(), r.outcomes.len());

    let only = |s: &[&str]| Options {
        select: s.iter().map(|s| s.to_string()).collect(),
        tests: false,
        ..Default::default()
    };
    let names = async |s: &[&str]| {
        let (_, r) = run(&e, &shop(), 1, &only(s)).await;
        let n: BTreeSet<String> = r
            .outcomes
            .iter()
            .map(|o| o.id.rsplit('.').next().unwrap().to_string())
            .collect();
        n.into_iter().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(names(&["totals"]).await, "totals");
    assert_eq!(names(&["+totals"]).await, "customer raw_customer totals");
    assert_eq!(
        names(&["customer+"]).await,
        "customer customer_by_time customer_by_values customer_names totals"
    );
    // A full refresh makes an incremental table anew.
    let full = Options {
        full_refresh: true,
        ..only(&["inc_append"])
    };
    run(&e, &shop(), 1, &full).await;
    let n = e
        .query("SELECT count(*) FROM iceberg.run_shop.inc_append")
        .await
        .unwrap();
    assert_eq!(
        text::rows(&n.collect().await.unwrap()).unwrap()[0][0].as_deref(),
        Some("5")
    );
}
