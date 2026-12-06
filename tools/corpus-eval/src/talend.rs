//! Talend: every project (a directory holding `talend.project`) of a corpus entry → read →
//! synthetic plan → `talend-dbt` → counts.

use crate::score::{GATES, Score, top};
use crate::synth::{Reads, key};
use crate::{panic_message, rootcause};
use ekos_lakehouse_bronze::plan::Plan;
use ekos_lakehouse_etl_expr::Fidelity;
use ekos_lakehouse_etl_rel::{NoCatalog, Op, SourceQuery};
use ekos_lakehouse_talend_dbt::{Settings, translate};
use ekos_lakehouse_talend_rel::lower_job;
use ekos_talend::{PROJECT_MARKER, Project, ProjectFile, Role, read_project, role};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One translated project: its counts and, when it translated, what a run would deploy.
pub struct Run {
    /// The project's directory under the entry, or its technical label when that is the root.
    pub name: String,
    pub score: Score,
    pub output: Option<Output>,
}

/// What the translator produced, for the dbt gate and the out directory.
pub struct Output {
    pub plan: Plan,
    pub files: BTreeMap<String, String>,
    pub report_json: String,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        // Symbolic links are not followed: a link to a directory inside the checkout would count
        // its files twice (tranSMART-ETL has one), and one outside would leave the corpus.
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if name != ".git" && !ekos_talend::SKIPPED_DIRS.contains(&name.as_str()) {
                walk(&p, out);
            }
        } else {
            out.push(p);
        }
    }
}

/// The export layout's job folders, read as if they were under `process/` (`relay = true`; the
/// D4 workaround of RFC 0278): `chapter…Completed/<item>` → `process/chapter…Completed/<item>`.
fn relaid(rel: &str) -> Option<String> {
    let (dir, file) = rel.split_once('/')?;
    let item = file.ends_with(".item") || file.ends_with(".properties");
    (dir.starts_with("chapter") && dir.ends_with("Completed") && !file.contains('/') && item)
        .then(|| format!("process/{rel}"))
}

/// Every project under `root`, with the files its reader takes, in path order.
pub fn projects(root: &Path, relay: bool) -> Vec<(String, Vec<ProjectFile>)> {
    let mut files = Vec::new();
    walk(root, &mut files);
    let mut out = Vec::new();
    for marker in files
        .iter()
        .filter(|p| p.file_name().is_some_and(|n| n == PROJECT_MARKER))
    {
        let Some(dir) = marker.parent() else { continue };
        let mut inside = Vec::new();
        walk(dir, &mut inside);
        let pf: Vec<ProjectFile> = inside
            .iter()
            .filter_map(|p| {
                let rel = p
                    .strip_prefix(dir)
                    .ok()?
                    .to_string_lossy()
                    .replace('\\', "/");
                let rel = if relay {
                    relaid(&rel).unwrap_or(rel)
                } else {
                    rel
                };
                (role(&rel) != Role::Other).then_some(())?;
                let bytes = std::fs::read(p).ok()?;
                Some(ProjectFile {
                    text: String::from_utf8_lossy(&bytes).into_owned(),
                    path: rel,
                })
            })
            .collect();
        let rel = dir
            .strip_prefix(root)
            .unwrap_or(dir)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((rel, pf));
    }
    out
}

fn synthetic_plan(p: &Project) -> Plan {
    let mut reads = Reads::default();
    for job in p.jobs.iter().filter(|j| j.latest) {
        let l = lower_job(&p.expand(job).job, &p.routines, &NoCatalog);
        for n in &l.ir.nodes {
            match &n.op {
                Op::Sink { sink } => {
                    reads
                        .written
                        .insert(key(sink.target.schema.as_deref(), &sink.target.table));
                }
                Op::Source {
                    query: SourceQuery::Sql { tables, .. },
                } => {
                    for t in tables.iter().filter(|t| {
                        t.connection
                            .as_ref()
                            .is_some_and(|c| c.db_type.eq_ignore_ascii_case("postgresql"))
                    }) {
                        reads.add_read(
                            key(t.schema.as_deref(), &t.table),
                            n.schema.iter().map(|f| (f.name.clone(), f.ty)),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    reads.plan()
}

/// Read one project and count what was read.
fn read_score(p: &Project) -> Score {
    let latest: Vec<_> = p.jobs.iter().filter(|j| j.latest).collect();
    let mut diagnostics = BTreeMap::new();
    for d in &p.diagnostics {
        *diagnostics.entry(d.code.clone()).or_default() += 1;
    }
    Score {
        jobs: latest.len(),
        components: latest.iter().map(|j| j.components.len()).sum(),
        not_read: p.not_read.clone(),
        diagnostics,
        ..Score::default()
    }
}

/// Read and translate one project. A panic is caught and recorded.
pub fn run(rel: &str, files: &[ProjectFile]) -> Run {
    let p = read_project(rel, files);
    let name = if rel.is_empty() {
        p.technical_label.clone()
    } else {
        rel.to_string()
    };
    let mut score = read_score(&p);
    if score.jobs == 0 {
        return Run {
            name,
            score,
            output: None,
        };
    }
    let res = std::panic::catch_unwind(|| {
        let plan = synthetic_plan(&p);
        let settings = Settings {
            project: p.technical_label.clone(),
            ..Settings::default()
        };
        let t = translate(&p, &plan, &settings);
        (t, plan)
    });
    let (t, plan) = match res {
        Ok(x) => x,
        Err(e) => {
            score.panic = Some(panic_message(e.as_ref()));
            return Run {
                name,
                score,
                output: None,
            };
        }
    };
    let r = &t.report;
    let mut reasons = BTreeMap::new();
    for c in &r.components {
        *score
            .fidelity
            .entry(c.fidelity.as_str().to_string())
            .or_default() += 1;
        if c.fidelity == Fidelity::Gap {
            if let Some(g) = &c.gap {
                *reasons.entry(rootcause::fold(g, 90)).or_default() += 1;
            }
        } else {
            score.translated += 1;
        }
    }
    score.gap_reasons = top(reasons, 15);
    for m in &r.models {
        let layer = score
            .models
            .entry(format!("{:?}", m.layer).to_lowercase())
            .or_default();
        layer.total += 1;
        layer.enabled += usize::from(m.enabled);
        let rule = score.rules.entry(format!("{:?}", m.rule)).or_default();
        rule.total += 1;
        rule.enabled += usize::from(m.enabled);
        if !m.enabled && m.gaps.iter().any(|g| GATES.iter().any(|x| g.contains(x))) {
            score.gate_hits += 1;
        }
    }
    score.questions = r.questions.len();
    let report_json = serde_json::to_string_pretty(&t.report).unwrap_or_default();
    Run {
        name,
        score,
        output: Some(Output {
            plan,
            files: t.files.into_iter().collect(),
            report_json,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::relaid;

    #[test]
    fn relay_moves_only_completed_chapter_items() {
        assert_eq!(
            relaid("chapter3Completed/job_0.1.item").as_deref(),
            Some("process/chapter3Completed/job_0.1.item")
        );
        assert_eq!(relaid("chapter3/job_0.1.item"), None);
        assert_eq!(relaid("chapter3Completed/sub/job_0.1.item"), None);
        assert_eq!(relaid("chapter3Completed/readme.txt"), None);
        assert_eq!(relaid("talend.project"), None);
    }
}
