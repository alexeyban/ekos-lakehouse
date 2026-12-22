//! The graph of a real generated pipeline repository (the lakehouse-docs fixture: Pagila, eight tables, silver, a
//! snapshot and one gold mart), read from files and from git, diffed, and run through the scheduler.

use flow_graph::{AssetKind, Schedule, at_commit, build, diff::diff};
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lakehouse-docs/tests/fixtures/pipeline")
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn the_fixture_has_the_assets_and_edges_its_files_say() {
    let g = build(&fixture()).unwrap();
    let count = |k: AssetKind| g.assets.values().filter(|a| a.kind == k).count();
    assert_eq!(
        (
            count(AssetKind::Bronze),
            count(AssetKind::Silver),
            count(AssetKind::Gold),
            count(AssetKind::Maintenance)
        ),
        (8, 9, 1, 8)
    );
    let gold = g
        .assets
        .values()
        .find(|a| a.kind == AssetKind::Gold)
        .unwrap();
    assert_eq!(
        gold.needs.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "silver/public__customer",
            "silver/public__payment",
            "silver/public__rental"
        ],
        "a mart needs the models it reads, and only those"
    );
    assert_eq!(
        g.assets["silver/public__address"]
            .needs
            .iter()
            .collect::<Vec<_>>(),
        ["bronze/public__address"]
    );
    assert!(
        g.assets.contains_key("silver/public__customer_history"),
        "the snapshot, under its Dagster key"
    );
    // RFC 0312 §4.2 on the Trino profile: an incremental load is not idempotent, a full one is.
    assert!(!g.assets["bronze/public__rental"].idempotent);
    assert!(g.assets["bronze/public__payment"].idempotent);
    let health = &g.assets[flow_graph::HEALTH];
    assert_eq!(
        health.needs.len(),
        8 + 9 + 1,
        "after every bronze, silver and gold asset"
    );
    assert!(
        g.assets
            .values()
            .all(|a| a.kind == AssetKind::Sync || !a.needs.is_empty())
    );
}

#[test]
fn steps_are_in_dependency_order_and_a_run_of_them_finishes() {
    let g = build(&fixture()).unwrap();
    let steps = g.steps(Schedule::Pipeline).unwrap();
    assert_eq!(steps.first().unwrap().id, flow_graph::SYNC);
    assert_eq!(steps.last().unwrap().id, flow_graph::HEALTH);
    flow_core::model::validate("r", &steps, 3).expect("every step after the steps it needs");
    assert_eq!(g.steps(Schedule::Maintenance).unwrap().len(), 8);

    // Through P5.4's scheduler, with steps that succeed at once.
    use flow_core::scheduler::{ExecError, Executor, Poll, Scheduler, Tick};
    use flow_core::{Journal, Key, MemStore, Outcome, StepDef, Store};
    struct Now(std::collections::BTreeSet<Key>);
    impl Executor for Now {
        fn start(&mut self, k: &Key, _: &StepDef) -> Result<(), ExecError> {
            self.0.insert(k.clone());
            Ok(())
        }
        fn poll(&mut self, k: &Key) -> Poll {
            if self.0.contains(k) {
                Poll::Done(Outcome::Succeeded)
            } else {
                Poll::Unknown
            }
        }
    }
    let mut store = MemStore::default();
    store
        .submit(&flow_core::store::RunRequest {
            run: "r".into(),
            steps: steps.clone(),
            max_attempts: 3,
        })
        .unwrap();
    let mut j = Journal::new(store);
    let s = Scheduler {
        holder: "t".into(),
        ttl: 1000,
        pool: 4,
    };
    let mut ex = Now(Default::default());
    while s.tick(&mut j, &mut ex, 1).unwrap() != Tick::Idle {}
    assert_eq!(
        j.state().runs["r"].finished,
        Some(flow_core::RunStatus::Succeeded)
    );
}

#[test]
fn a_commit_is_read_from_git_and_a_change_is_a_diff() {
    let t = tempfile::tempdir().unwrap();
    let repo = t.path();
    let pipe = repo.join("pipeline");
    copy(&fixture(), &pipe);
    git(repo, &["init", "-q"]);
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", "one"]);
    let first = git(repo, &["rev-parse", "HEAD"]);

    // payment: full → incremental; a new silver model reading rental.
    let lock = pipe.join("lakehouse.lock.json");
    let mut l: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&lock).unwrap()).unwrap();
    for t in l["tables"].as_array_mut().unwrap() {
        if t["table"] == "payment" {
            t["decision"]["mode"] = serde_json::json!({ "mode": "incremental", "watermark": "payment_date", "keyset_deletes": false });
        }
    }
    std::fs::write(&lock, serde_json::to_string_pretty(&l).unwrap()).unwrap();
    std::fs::write(
        pipe.join("dbt/models/silver/public/public__late.sql"),
        "select * from {{ ref('public__rental') }}\n",
    )
    .unwrap();

    let from_git = at_commit(&pipe, &first).unwrap();
    assert_eq!(from_git.commit.as_deref(), Some(first.as_str()));
    let on_disk = build(&pipe).unwrap();
    let d = diff(&from_git, &on_disk);
    assert_eq!(d.added, ["public__late"]);
    assert!(d.removed.is_empty());
    let payment = d
        .changed
        .iter()
        .find(|c| c.key == "bronze/public__payment")
        .expect("payment changed");
    assert!(
        payment
            .what
            .contains(&"mode: full → incremental".to_string()),
        "{:?}",
        payment.what
    );
    assert!(
        payment
            .what
            .contains(&"idempotent: true → false".to_string()),
        "{:?}",
        payment.what
    );
    let health = d
        .changed
        .iter()
        .find(|c| c.key == flow_graph::HEALTH)
        .unwrap();
    assert_eq!(health.what, ["needs + public__late"]);

    // Reading a commit leaves the working tree as it was.
    assert!(
        pipe.join("dbt/models/silver/public/public__late.sql")
            .exists()
    );
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-q", "-m", "two"]);
    assert_eq!(
        diff(&at_commit(&pipe, "HEAD").unwrap(), &on_disk),
        Default::default(),
        "HEAD and the tree it came from agree"
    );
    assert!(at_commit(&pipe, "no-such-rev").is_err());
}

#[test]
fn a_source_outside_the_plan_is_external_and_named() {
    let t = tempfile::tempdir().unwrap();
    copy(&fixture(), t.path());
    std::fs::write(
        t.path().join("dbt/models/silver/public/_landed.yml"),
        "version: 2\nsources:\n  - name: landed_files\n    tables:\n      - name: rates_csv\n",
    )
    .unwrap();
    std::fs::write(
        t.path().join("dbt/models/silver/public/public__rates.sql"),
        "select * from {{ source('landed_files', 'rates_csv') }}\n",
    )
    .unwrap();
    let g = build(t.path()).unwrap();
    let ext = &g.assets["source/landed_files.rates_csv"];
    assert_eq!(
        (ext.kind, ext.schedule),
        (AssetKind::External, Schedule::External)
    );
    assert!(
        g.assets["public__rates"]
            .needs
            .contains("source/landed_files.rates_csv")
    );
    assert!(
        g.notes
            .iter()
            .any(|n| n.starts_with("source/landed_files.rates_csv"))
    );
    // The pipeline's steps run it; nothing runs the external source.
    let steps = g.steps(Schedule::Pipeline).unwrap();
    assert!(
        steps
            .iter()
            .find(|s| s.id == "public__rates")
            .unwrap()
            .needs
            .is_empty()
    );
    assert!(!steps.iter().any(|s| s.id.starts_with("source/")));
}

#[test]
fn the_ledger_lineage_is_compared_both_ways() {
    use flow_graph::lineage::{LedgerEdge, LedgerRef, cross_check};
    let g = build(&fixture()).unwrap();
    // Both spellings EKOS writes: a path under an observed `.`, and a `[[sources]]` key (`pipeline:dbt`).
    let model = |n: &str| LedgerRef::Model {
        project: if n.starts_with("gold") {
            "pipeline:dbt"
        } else {
            "pipeline/dbt"
        }
        .into(),
        name: n.into(),
    };
    let source = |t: &str| LedgerRef::Source {
        project: "dbt".into(),
        source: "bronze_public".into(),
        table: t.into(),
    };
    let edge = |from, to| LedgerEdge {
        from,
        to,
        evidence: "models/x.sql:1 ref('x')".into(),
    };
    // What EKOS compiles from the fixture: each silver model from its source, gold from three models. No snapshot.
    let mut edges: Vec<LedgerEdge> = [
        "address",
        "city",
        "customer",
        "film",
        "inventory",
        "language",
        "payment",
        "rental",
    ]
    .iter()
    .map(|t| edge(model(&format!("public__{t}")), source(t)))
    .collect();
    for m in ["public__customer", "public__payment", "public__rental"] {
        edges.push(edge(model("gold__rentals_by_customer_month"), model(m)));
    }
    let c = cross_check(&g, &edges);
    assert_eq!((c.graph_edges, c.agreed), (12, 11));
    assert_eq!(
        c.only_in_graph,
        [(
            "silver/public__customer_history".to_string(),
            "silver/public__customer".to_string()
        )]
    );
    assert!(c.only_in_ledger.is_empty() && c.unresolved.is_empty());

    // An edge the files do not have, and one to a model the graph does not know.
    edges.push(edge(model("public__film"), model("public__language")));
    edges.push(edge(model("public__gone"), source("film")));
    let c = cross_check(&g, &edges);
    assert_eq!(c.only_in_ledger.len(), 1);
    assert_eq!(
        (
            c.only_in_ledger[0].0.as_str(),
            c.only_in_ledger[0].1.as_str()
        ),
        ("silver/public__film", "silver/public__language")
    );
    assert_eq!(c.unresolved.len(), 1);
    assert!(c.unresolved[0].contains("public__gone") && c.unresolved[0].contains("models/x.sql:1"));
    assert!(!c.agrees());
}
