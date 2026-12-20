//! EKOS RFC 0308 live: Pagila on PostgreSQL → bronze by `ekos-lake`, reconciled with its source through it,
//! then a cycle of changes and deletes, with the mass-delete guard. Trino takes part only in making the
//! plan (it reads the connector's column types).
//!
//! Needs the stack, Pagila (`deploy/fixtures/pagila.sh`), `EKOS_LAKEHOUSE_LIVE=1`, `EKOS_LH_PG_PASSWORD`
//! and `EKOS_LAKE_BIN`, a built `ekos-lake`. It writes to the sandbox source and puts it back.

use ekos_lakehouse_bronze::plan::{Plan, TablePlan};
use ekos_lakehouse_ext::reconcile::{Verdict, reconcile};
use ekos_lakehouse_ext::settings::{NativeSettings, Settings};
use ekos_lakehouse_ext::{deletes, plan_cmd};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn settings(base: &Path, bin: &str) -> Settings {
    Settings {
        trino_url: Some("http://127.0.0.1:58080".into()),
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
    fn lock(&self) -> PathBuf {
        self.dir.path().join("lakehouse.lock.json")
    }

    fn load(&self, run: &str, only: &[&str]) {
        let mut c = Command::new(self.settings.native.program());
        c.args(["load", "--run-id", run]);
        c.arg("--config").arg(self.settings.native.config());
        c.arg("--plan").arg(self.lock());
        c.arg("--source")
            .arg(self.dir.path().join("source.properties"));
        for t in only {
            c.args(["--table", t]);
        }
        let out = c.output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{text}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn source(&self) -> ekos_pg_live::PgSource {
        let conn = ekos_migrate::connection::ConnectionRef::parse("postgres://127.0.0.1/pagila")
            .unwrap()
            .with_secret_env(Some("EKOS_LH_PG_PASSWORD".into()));
        let policy = ekos_pg_live::SessionPolicy::default();
        ekos_pg_live::PgSource::connect(&conn, "127.0.0.1", 55433, "ekos", "native-test", &policy)
            .unwrap()
    }

    fn reconcile(&self, only: &[&str]) -> Vec<String> {
        let (src, tgt) = (self.source(), self.settings.bronze_reader().unwrap());
        assert!(tgt.label().starts_with("ekos-lake:"));
        let mut bad = vec![];
        for t in &self.plan.tables {
            if !only.is_empty() && !only.contains(&t.table.as_str()) {
                continue;
            }
            let r = reconcile(t, &self.plan.settings, &src, tgt.as_ref()).unwrap();
            if r.verdict != Verdict::Green || r.control_fired != Some(true) {
                bad.push(format!(
                    "{}: {:?} {:?} {:?}",
                    t.table, r.verdict, r.control_fired, r.tiers
                ));
            }
        }
        bad
    }

    /// What `lakehouse deletes` does: the diff, the guard, the tombstones. Returns (found, marked).
    fn deletes(&self, t: &TablePlan, run: &str) -> (usize, usize) {
        assert!(deletes::plan_for(t, true).is_some());
        let tgt = self.settings.bronze_reader().unwrap();
        let f = deletes::find(t, &self.plan.settings, &self.source(), tgt.as_ref()).unwrap();
        if f.deleted.is_empty()
            || deletes::guard(f.deleted.len(), f.bronze_keys, 5, 10_000).is_some()
        {
            return (f.deleted.len(), 0);
        }
        let n = ekos_lakehouse_lake_client::tombstone(
            &self.settings.native.program(),
            &self.settings.native.config(),
            &self.lock(),
            &format!("{}.{}", t.schema, t.table),
            "delete",
            run,
            &f.deleted,
        );
        (f.deleted.len(), n.unwrap())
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
    std::fs::write(
        dir.path().join("source.properties"),
        "connector.class=io.debezium.connector.postgresql.PostgresConnector\n\
         database.hostname=127.0.0.1\ndatabase.port=55433\ndatabase.dbname=pagila\n\
         database.user=ekos\ndatabase.password=${env:EKOS_LH_PG_PASSWORD}\n",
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
    std::fs::write(n.lock(), serde_json::to_string(&n.plan).unwrap()).unwrap();

    n.load("n1", &[]);
    let bad = n.reconcile(&[]);
    assert!(bad.is_empty(), "first load:\n{}", bad.join("\n"));

    let film = n.plan.tables.iter().find(|t| t.table == "film").unwrap();
    let mut pg = writer();
    pg.batch_execute(
        "UPDATE film SET rental_rate = rental_rate + 1 WHERE film_id = 1; \
         INSERT INTO film (film_id, title, language_id, fulltext) \
         SELECT 900000 + i, 'EKOS TEST FILM ' || i, 1, to_tsvector('ekos') FROM generate_series(1, 60) i",
    )
    .unwrap();
    // The source is put back whatever this finds.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        n.load("n2", &["public.film"]);
        assert_eq!(
            n.reconcile(&["film"]),
            Vec::<String>::new(),
            "after changes"
        );
        assert_eq!(n.deletes(film, "d0"), (0, 0));
        // One row gone: marked, and bronze agrees with the source again.
        let mut pg = writer();
        pg.batch_execute("DELETE FROM film WHERE film_id = 900001")
            .unwrap();
        assert_ne!(
            n.reconcile(&["film"]),
            Vec::<String>::new(),
            "the delete is not seen"
        );
        assert_eq!(n.deletes(film, "d1"), (1, 1));
        assert_eq!(
            n.reconcile(&["film"]),
            Vec::<String>::new(),
            "after a delete"
        );
        // 59 of 1,059 keys, 5.6 %: the guard, and nothing is marked.
        pg.batch_execute("DELETE FROM film WHERE film_id > 900001")
            .unwrap();
        assert_eq!(n.deletes(film, "d2"), (59, 0));
        // Twenty-one of them back at the source: the other 38 are within the guard.
        pg.batch_execute(
            "INSERT INTO film (film_id, title, language_id, fulltext) \
             SELECT 900000 + i, 'BACK', 1, to_tsvector('ekos') FROM generate_series(40, 60) i",
        )
        .unwrap();
        n.load("n3", &["public.film"]);
        assert_eq!(n.deletes(film, "d3"), (38, 38));
        assert_eq!(
            n.reconcile(&["film"]),
            Vec::<String>::new(),
            "after more deletes"
        );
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
