//! EKOS RFC 0308 live: Pagila on PostgreSQL → bronze by `lakehouse load`, planned, loaded and compared
//! with no Trino configured, then a cycle of changes and deletes with the mass-delete guard, a paused table
//! and a reload.
//!
//! Needs a PostgreSQL with Pagila (`deploy/fixtures/pagila.sh`), `EKOS_LAKEHOUSE_LIVE=1`,
//! `EKOS_LH_PG_PASSWORD` and `EKOS_LAKE_BIN`, a built `ekos-lake`. It writes to the sandbox source and puts
//! it back.

use ekos_lakehouse_bronze::plan::Plan;
use ekos_lakehouse_ext::native::{Load, TableRun, load};
use ekos_lakehouse_ext::plan_cmd;
use ekos_lakehouse_ext::reconcile::Verdict;
use ekos_lakehouse_ext::settings::{NativeSettings, Settings};
use std::collections::BTreeMap;
use std::path::Path;

fn settings(base: &Path, bin: &str) -> Settings {
    Settings {
        source: Some("127.0.0.1:55433".into()),
        source_database: Some("pagila".into()),
        source_user: Some("ekos".into()),
        source_password_env: Some("EKOS_LH_PG_PASSWORD".into()),
        source_catalog: Some("pagila".into()),
        namespace_prefix: Some("native_m4_".into()),
        watermarks: BTreeMap::from([
            ("public.film".into(), "last_update".into()),
            ("public.rental".into(), "last_update".into()),
        ]),
        native: NativeSettings {
            enabled: true,
            silver: false,
            program: Some(bin.into()),
            config: None,
            base: base.to_path_buf(),
        },
        ..Default::default()
    }
}

struct Native {
    dir: tempfile::TempDir,
    settings: Settings,
    plan: Plan,
}

impl Native {
    fn load(&self, run: &str, only: &[&str]) -> anyhow::Result<BTreeMap<String, TableRun>> {
        let mut out = BTreeMap::new();
        load(
            &Load {
                settings: &self.settings,
                plan: &self.plan,
                repo: self.dir.path(),
                cdc_dir: self.dir.path(),
                tables: only.iter().map(|t| t.to_string()).collect(),
                run: run.into(),
                jobs: 4,
                checked: BTreeMap::new(),
            },
            |d| {
                assert_eq!(d.run.is_some(), d.line.status != "paused", "{:?}", d.line);
                out.insert(d.line.table.clone(), d.line);
            },
        )?;
        Ok(out)
    }

    fn film(&self, run: &str) -> TableRun {
        let mut r = self.load(run, &["public.film"]).unwrap();
        assert_eq!(r.len(), 1);
        r.remove("public.film").unwrap()
    }
}

fn writer() -> postgres::Client {
    let pw = std::env::var("EKOS_LH_PG_PASSWORD").unwrap();
    let c = format!("host=127.0.0.1 port=55433 user=ekos dbname=pagila password={pw}");
    postgres::Client::connect(&c, postgres::NoTls).unwrap()
}

#[test]
fn pagila_is_loaded_reconciled_and_kept_in_step_without_trino() {
    let (true, Ok(bin)) = (
        std::env::var("EKOS_LAKEHOUSE_LIVE").is_ok_and(|v| v == "1"),
        std::env::var("EKOS_LAKE_BIN"),
    ) else {
        eprintln!("skipped: needs the sandbox, Pagila, EKOS_LAKEHOUSE_LIVE=1 and EKOS_LAKE_BIN");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let at = dir.path().display().to_string();
    // A catalog and a warehouse of this run's own, with no other service.
    std::fs::write(
        dir.path().join("lake.toml"),
        format!("[catalog]\nkind = \"embedded\"\npath = \"{at}/c.db\"\nwarehouse = \"{at}/wh\"\n"),
    )
    .unwrap();
    let settings = settings(dir.path(), &bin);
    let plan = plan_cmd::build_plan(&settings, &Default::default()).unwrap();
    assert!(
        plan.tables.len() == 16 && plan.refused.is_empty(),
        "{:?}",
        plan.refused
    );
    let n = Native {
        dir,
        settings,
        plan,
    };
    let lock = n.dir.path().join("lakehouse.lock.json");
    std::fs::write(lock, serde_json::to_string(&n.plan).unwrap()).unwrap();

    let first = n.load("n1", &[]).unwrap();
    assert_eq!(first.len(), 16);
    for r in first.values() {
        assert_eq!(r.verdict, Some(Verdict::Green), "{r:?}");
        assert_eq!(r.status, "ok", "{r:?}");
    }
    let e = n.load("n1", &["public.nothing"]).unwrap_err().to_string();
    assert!(
        e.contains("public.nothing is not in the deployed plan"),
        "{e}"
    );

    let mut pg = writer();
    pg.batch_execute(
        "UPDATE film SET rental_rate = rental_rate + 1 WHERE film_id = 1; \
         INSERT INTO film (film_id, title, language_id, fulltext) \
         SELECT 900000 + i, 'EKOS TEST FILM ' || i, 1, to_tsvector('ekos') FROM generate_series(1, 60) i",
    )
    .unwrap();
    // The source is put back whatever this finds.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let ok = |r: &TableRun, deleted: Option<usize>| {
            assert_eq!(
                (r.status.as_str(), r.verdict, r.deleted),
                ("ok", Some(Verdict::Green), deleted),
                "{r:?}"
            );
        };
        ok(&n.film("n2"), Some(0));
        // One row gone: marked by the same load, and bronze agrees with the source.
        let mut pg = writer();
        pg.batch_execute("DELETE FROM film WHERE film_id = 900001")
            .unwrap();
        ok(&n.film("n3"), Some(1));
        // 59 of 1,059 keys, 5.6 %: the guard. Nothing is marked, and the table has failed.
        pg.batch_execute("DELETE FROM film WHERE film_id > 900001")
            .unwrap();
        let r = n.film("n4");
        assert_eq!((r.status.as_str(), r.deleted), ("failed", Some(0)), "{r:?}");
        assert!(r.message.unwrap().contains("need the operator"));
        // Twenty-one of them back at the source: the other 38 are within the guard.
        pg.batch_execute(
            "INSERT INTO film (film_id, title, language_id, fulltext) \
             SELECT 900000 + i, 'BACK', 1, to_tsvector('ekos') FROM generate_series(40, 60) i",
        )
        .unwrap();
        ok(&n.film("n5"), Some(38));

        // A paused table is left alone and said to be; the others go on.
        let state = n.dir.path().join(".lakehouse");
        std::fs::write(
            state.join("status.json"),
            r#"{"public.film": ["paused", "lakehouse/narrower"]}"#,
        )
        .unwrap();
        let r = n.load("n6", &["public.film", "public.actor"]).unwrap();
        assert_eq!(r["public.film"].status, "paused");
        assert_eq!(r["public.film"].rows, None);
        ok(&r["public.actor"], None);
        std::fs::remove_file(state.join("status.json")).unwrap();

        // A reload reads every row again, whatever the watermark, once.
        let asked = state.join("reload/public.film");
        std::fs::create_dir_all(asked.parent().unwrap()).unwrap();
        std::fs::write(&asked, "").unwrap();
        let r = n.film("n7");
        ok(&r, None);
        assert_eq!((r.mode.as_deref(), r.rows), (Some("whole"), Some(1021)));
        assert!(!asked.exists());
        assert_eq!(n.film("n8").mode.as_deref(), Some("incremental"));
    }));
    pg.batch_execute(
        "DELETE FROM film WHERE film_id > 900000; \
         UPDATE film SET rental_rate = rental_rate - 1 WHERE film_id = 1",
    )
    .unwrap();
    if let Err(e) = outcome {
        std::panic::resume_unwind(e);
    }
}
