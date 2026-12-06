//! RFC 0278's `dbt parse` gate: a translation, inside the dbt project a real run deploys (the
//! lakehouse's own `dbt_project.yml`, macros and generic tests — no stubs), must parse.
//!
//! - The in-repo Pentaho package (`crates/lakehouse-ext/examples/bench-gold`) is always checked.
//! - Talend fixtures B–E when `EKOS_TALEND_FIXTURE_B` … `_E` are set.
//! - Every project of `corpus.toml` when `EKOS_CORPUS_DIR` is set (`scripts/corpus-fetch.sh`).
//!
//! dbt is `EKOS_DBT`, else `dbt` on PATH, and needs the Trino adapter; without one the test is
//! skipped, saying so.

use ekos_lakehouse_corpus_eval::corpus::Corpus;
use ekos_lakehouse_corpus_eval::scoreboard::{Options, build};
use ekos_lakehouse_corpus_eval::talend::Run;
use ekos_lakehouse_corpus_eval::{dbt, pentaho, talend, with_big_stack};
use std::path::{Path, PathBuf};

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Parse each translated run; the failures, by name.
fn failures(dbt: &Path, runs: Vec<Run>) -> Vec<String> {
    runs.into_iter()
        .filter_map(|r| {
            let o = r.output?;
            match dbt::check(dbt, &o.plan, &o.files) {
                ekos_lakehouse_corpus_eval::score::DbtParse::Pass => None,
                other => Some(format!("{}: {other:?}", r.name)),
            }
        })
        .collect()
}

fn dbt_or_skip() -> Option<PathBuf> {
    match dbt::find() {
        Ok(p) => Some(p),
        Err(why) => {
            eprintln!("skipped: {why}");
            None
        }
    }
}

#[test]
fn the_checked_in_corpus_list_is_valid() {
    let c = Corpus::load(&manifest_dir().join("corpus.toml")).unwrap();
    assert!(c.project.len() >= 29, "{} projects", c.project.len());
}

#[test]
fn the_in_repo_pentaho_package_parses() {
    let Some(dbt) = dbt_or_skip() else { return };
    let dir = manifest_dir().join("../../crates/lakehouse-ext/examples/bench-gold");
    let fails = with_big_stack(move || {
        let run = pentaho::run("bench-gold", &pentaho::kettle_files(&dir, false));
        assert!(
            run.output.is_some(),
            "bench-gold did not translate: {:?}",
            run.score
        );
        failures(&dbt, vec![run])
    });
    assert!(fails.is_empty(), "{fails:#?}");
}

#[test]
fn the_talend_fixtures_parse() {
    let Some(dbt) = dbt_or_skip() else { return };
    let mut ran = 0;
    for f in ["B", "C", "D", "E"] {
        let Ok(dir) = std::env::var(format!("EKOS_TALEND_FIXTURE_{f}")) else {
            eprintln!("skipped fixture {f}: EKOS_TALEND_FIXTURE_{f} is not set");
            continue;
        };
        ran += 1;
        let dbt = dbt.clone();
        let fails = with_big_stack(move || {
            let runs = talend::projects(Path::new(&dir), false)
                .into_iter()
                .map(|(rel, files)| talend::run(&rel, &files))
                .collect();
            failures(&dbt, runs)
        });
        assert!(fails.is_empty(), "fixture {f}: {fails:#?}");
    }
    eprintln!("{ran} Talend fixtures parsed");
}

#[test]
fn every_corpus_package_parses() {
    let Ok(corpus_dir) = std::env::var("EKOS_CORPUS_DIR") else {
        eprintln!("skipped: EKOS_CORPUS_DIR is not set (scripts/corpus-fetch.sh <dir>)");
        return;
    };
    let Some(dbt) = dbt_or_skip() else { return };
    let corpus = Corpus::load(&manifest_dir().join("corpus.toml")).unwrap();
    let board = with_big_stack(move || {
        build(
            &corpus,
            Path::new(&corpus_dir),
            &Options {
                out: None,
                dbt: Some(dbt),
                only: vec![],
            },
        )
    })
    .unwrap();
    // A ratchet, not an allowance: a listed package that parses now must leave the list, and RFC
    // 0278's S2 empties it.
    let known: Vec<String> =
        std::fs::read_to_string(manifest_dir().join("known-dbt-parse-failures.txt"))
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_string)
            .collect();
    let mut problems = Vec::new();
    for (key, s) in &board.projects {
        let failed = matches!(
            s.dbt_parse,
            ekos_lakehouse_corpus_eval::score::DbtParse::Fail(_)
        );
        let listed = known.contains(key);
        if failed && !listed {
            problems.push(format!("{key} fails dbt parse: {:?}", s.dbt_parse));
        }
        if !failed && listed {
            problems.push(format!(
                "{key} is listed as a known failure but {:?}: remove it",
                s.dbt_parse
            ));
        }
    }
    for key in known.iter().filter(|k| !board.projects.contains_key(*k)) {
        problems.push(format!(
            "{key} is listed as a known failure but is not in the corpus"
        ));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
