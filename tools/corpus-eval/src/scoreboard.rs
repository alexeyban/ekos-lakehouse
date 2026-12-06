//! The scoreboard: every corpus project translated and counted, in one deterministic file.

use crate::corpus::{Corpus, Engine, Entry, Role};
use crate::score::{DbtParse, Score};
use crate::talend::Run;
use crate::{dbt, pentaho, talend};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Translated over counted, for a set of projects.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Share {
    pub projects: usize,
    pub translated: usize,
    /// Talend: components in the translation report; Pentaho: `translated + root_cause`.
    pub of: usize,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parsed {
    pub pass: usize,
    pub fail: usize,
    pub skipped: usize,
}

impl Parsed {
    fn add(&mut self, d: &DbtParse) {
        match d {
            DbtParse::Pass => self.pass += 1,
            DbtParse::Fail(_) => self.fail += 1,
            DbtParse::Skipped => self.skipped += 1,
        }
    }
}

/// The headline numbers, over role `corpus` projects (fixtures are scored, not totalled).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub talend: Share,
    /// PostgreSQL mode: the share once every engine has a source (C2).
    pub pentaho_pg: Share,
    pub pentaho: Share,
    /// Generated packages, every role: `talend`, `pentaho`, `pentaho-pg`.
    pub dbt_parse: BTreeMap<String, Parsed>,
    pub panics: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scoreboard {
    /// What made it: EKOS RFC 0278's harness.
    pub harness: String,
    pub totals: Totals,
    /// `talend/<entry>/<project>`, `pentaho/<entry>`, `pentaho-pg/<entry>` → counts.
    pub projects: BTreeMap<String, Score>,
}

/// How a scoreboard run is set up.
pub struct Options {
    /// Where generated packages and reports are written (`<key>/…`), if anywhere.
    pub out: Option<PathBuf>,
    /// The dbt to parse packages with; `None` records `skipped`.
    pub dbt: Option<PathBuf>,
    /// Only entries whose name is listed (all when empty).
    pub only: Vec<String>,
}

fn record(
    board: &mut Scoreboard,
    opts: &Options,
    role: Role,
    mode: &str,
    key: String,
    mut run: Run,
) {
    if let Some(output) = &run.output {
        if let Some(dbt) = &opts.dbt {
            run.score.dbt_parse = dbt::check(dbt, &output.plan, &output.files);
        }
        if let Some(out) = &opts.out {
            let dir = out.join(&key);
            // The repository a run would deploy, so `corpus-eval dbt-parse <out>` parses it as is.
            let mut files = dbt::assemble(&output.plan, &output.files);
            files.insert("_report.json".into(), output.report_json.clone());
            if let Err(e) = dbt::write(&dir, &files) {
                eprintln!("{key}: writing the package: {e}");
            }
        }
        board
            .totals
            .dbt_parse
            .entry(mode.to_string())
            .or_default()
            .add(&run.score.dbt_parse);
    }
    let s = &run.score;
    board.totals.panics += usize::from(s.panic.is_some());
    if role == Role::Corpus {
        let share = match mode {
            "talend" => &mut board.totals.talend,
            "pentaho-pg" => &mut board.totals.pentaho_pg,
            _ => &mut board.totals.pentaho,
        };
        share.projects += 1;
        share.translated += s.translated;
        share.of += match s.root_cause {
            Some(root) => s.translated + root,
            None => s.fidelity.values().sum::<usize>(),
        };
    }
    eprintln!(
        "{key}: jobs {} translated {} dbt {:?}{}",
        s.jobs,
        s.translated,
        s.dbt_parse,
        s.panic
            .as_ref()
            .map(|p| format!(" PANIC {p}"))
            .unwrap_or_default()
    );
    board.projects.insert(key, run.score);
}

fn score_entry(board: &mut Scoreboard, opts: &Options, e: &Entry, root: &Path) {
    match e.engine {
        Engine::Talend => {
            for (rel, files) in talend::projects(root, e.relay) {
                let run = talend::run(&rel, &files);
                let key = format!("talend/{}/{}", e.name, run.name);
                record(board, opts, e.role, "talend", key, run);
            }
        }
        Engine::Pentaho => {
            for (mode, pg) in [("pentaho", false), ("pentaho-pg", true)] {
                let files = pentaho::kettle_files(root, pg);
                let run = pentaho::run(&e.name, &files);
                record(board, opts, e.role, mode, format!("{mode}/{}", e.name), run);
            }
        }
    }
}

/// Translate and count every project of `corpus` fetched under `corpus_dir`. A project that was
/// not fetched is an error: a scoreboard with a hole would compare as a regression later.
pub fn build(corpus: &Corpus, corpus_dir: &Path, opts: &Options) -> anyhow::Result<Scoreboard> {
    let mut board = Scoreboard {
        harness: "EKOS RFC 0278 corpus-eval".into(),
        ..Scoreboard::default()
    };
    for e in &corpus.project {
        if !opts.only.is_empty() && !opts.only.contains(&e.name) {
            continue;
        }
        let root = e.dir(corpus_dir);
        if !root.is_dir() {
            anyhow::bail!(
                "{} is not fetched (expected {}): run scripts/corpus-fetch.sh {}",
                e.name,
                root.display(),
                corpus_dir.display()
            );
        }
        score_entry(&mut board, opts, e, &root);
    }
    Ok(board)
}

impl Scoreboard {
    /// Pretty JSON with a final newline: byte-identical for identical counts.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    pub fn load(path: &Path) -> anyhow::Result<Scoreboard> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
    }
}
