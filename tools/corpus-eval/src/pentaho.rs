//! Pentaho: one package per corpus entry → `read_package` → synthetic plan → `pentaho-dbt` →
//! counts, with root causes separated from cascades.

use crate::score::{GATES, Score, top};
use crate::synth::{Sources, key};
use crate::talend::{Output, Run};
use crate::{panic_message, rootcause};
use ekos_lakehouse_bronze::plan::{PlanSettings, plan};
use ekos_lakehouse_etl_rel::{Op, SourceQuery};
use ekos_lakehouse_kettle::{SourceFile, read_package};
use ekos_lakehouse_kettle_expr::semantics::Fidelity;
use ekos_lakehouse_pentaho_dbt::{Settings, build_irs, translate};
use std::collections::BTreeMap;
use std::path::Path;

/// Files larger than this are not Kettle files a person wrote (the harness's limit).
const MAX_FILE: u64 = 20 << 20;

/// Database types `--pg-mode` turns into PostgreSQL: every engine the translator does not take
/// as a source today (the list of the harness's `to_pg.py`).
const SWITCHED: &[&str] = &[
    "MYSQL",
    "ORACLE",
    "MSSQL",
    "MSSQLNATIVE",
    "H2",
    "NETEZZA",
    "MONETDB",
    "HYPERSONIC",
    "GENERIC",
    "SQLITE",
    "MSACCESS",
    "KETTLETHIN",
    "INFOBRIGHT",
    "DB2",
    "SYBASE",
    "INFORMIX",
];

/// In every `<connection>…</connection>`, the first `<type>X</type>` becomes `POSTGRESQL` when
/// `X` is in [`SWITCHED`]. In memory only: the corpus files are never changed.
pub fn to_pg(text: &str) -> String {
    const OPEN: &str = "<connection>";
    const CLOSE: &str = "</connection>";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let Some(len) = rest[start..].find(CLOSE) else {
            break;
        };
        let end = start + len + CLOSE.len();
        out.push_str(&rest[..start]);
        out.push_str(&switch_type(&rest[start..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// The first `<type>NAME</type>` whose NAME is upper-case letters, digits and `_` (the harness's
/// `<type>([A-Z0-9_]+)</type>`, first match) is switched when NAME is in [`SWITCHED`].
fn switch_type(block: &str) -> String {
    let mut from = 0;
    while let Some(open) = block[from..].find("<type>") {
        let value_start = from + open + "<type>".len();
        let Some(len) = block[value_start..].find("</type>") else {
            break;
        };
        let value = &block[value_start..value_start + len];
        let is_name = !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
        if is_name {
            return if SWITCHED.contains(&value) {
                format!(
                    "{}POSTGRESQL{}",
                    &block[..value_start],
                    &block[value_start + len..]
                )
            } else {
                block.to_string()
            };
        }
        from = value_start;
    }
    block.to_string()
}

/// Every `.ktr`, `.kjb` and `kettle.properties` under `root`, in path order.
pub fn kettle_files(root: &Path, pg_mode: bool) -> Vec<SourceFile> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            // Symbolic links are not followed: a link to a directory inside the checkout would count
            // its files twice (tranSMART-ETL has one), and one outside would leave the corpus.
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if p.file_name().is_some_and(|n| n != ".git") {
                    stack.push(p);
                }
                continue;
            }
            let lower = p.to_string_lossy().to_ascii_lowercase();
            if !(lower.ends_with(".ktr")
                || lower.ends_with(".kjb")
                || lower.ends_with("kettle.properties"))
            {
                continue;
            }
            if e.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let Ok(rel) = p.strip_prefix(root) else {
                continue;
            };
            out.push(SourceFile {
                path: rel.to_string_lossy().replace('\\', "/"),
                text: if pg_mode && !lower.ends_with(".properties") {
                    to_pg(&text)
                } else {
                    text
                },
            });
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Read and translate one package. A panic is caught and recorded.
pub fn run(name: &str, files: &[SourceFile]) -> Run {
    let package = read_package(files, &[]);
    let mut score = Score {
        jobs: package.transformations.len() + package.jobs.len(),
        components: package.transformations.iter().map(|t| t.steps.len()).sum(),
        ..Score::default()
    };
    if !package.diagnostics.is_empty() {
        score
            .diagnostics
            .insert("all".into(), package.diagnostics.len());
    }
    if package.transformations.is_empty() {
        return Run {
            name: name.to_string(),
            score,
            output: None,
        };
    }
    let res = std::panic::catch_unwind(|| {
        let settings = Settings {
            package: name.to_string(),
            empty_string_is_null: true,
            ..Settings::default()
        };
        // Pass 1: what each transformation reads, per engine, and writes.
        let empty = plan(&[], &PlanSettings::default());
        let mut reads = Sources::default();
        for (_, ir) in build_irs(&package, &empty, &settings) {
            for n in &ir.nodes {
                match &n.op {
                    Op::Sink { sink } => {
                        reads
                            .written
                            .insert(key(sink.target.schema.as_deref(), &sink.target.table));
                    }
                    Op::Source {
                        query: SourceQuery::Sql { tables, .. },
                    } => {
                        for (t, engine) in tables.iter().filter_map(|t| {
                            let e = t.connection.as_ref()?.engine().lakehouse()?;
                            Some((t, e))
                        }) {
                            reads.add_read(
                                engine,
                                key(t.schema.as_deref(), &t.table),
                                n.schema.iter().map(|f| (f.name.clone(), f.ty)),
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
        let synth = reads.plans();
        let settings = Settings {
            sources: synth.extras,
            ..settings
        };
        (translate(&package, &synth.own, &settings), synth.union)
    });
    let (t, plan) = match res {
        Ok(x) => x,
        Err(e) => {
            score.panic = Some(panic_message(e.as_ref()));
            return Run {
                name: name.to_string(),
                score,
                output: None,
            };
        }
    };
    let r = &t.report;
    let (mut root, mut types, mut reasons) = (0, BTreeMap::new(), BTreeMap::new());
    for s in &r.steps {
        *score
            .fidelity
            .entry(s.fidelity.as_str().to_string())
            .or_default() += 1;
        if s.fidelity != Fidelity::Gap {
            score.translated += 1;
            continue;
        }
        let g = s.gap.as_deref().unwrap_or_default();
        if rootcause::is_cascade(g) {
            continue;
        }
        root += 1;
        *types.entry(s.step_type.clone()).or_default() += 1;
        *reasons.entry(rootcause::fold(g, 85)).or_default() += 1;
    }
    score.root_cause = Some(root);
    score.root_cause_types = top(types, 15);
    score.gap_reasons = top(reasons, 15);
    for m in &r.models {
        let layer = score
            .models
            .entry(format!("{:?}", m.layer).to_lowercase())
            .or_default();
        layer.total += 1;
        layer.enabled += usize::from(m.enabled);
        if !m.enabled && m.gaps.iter().any(|g| GATES.iter().any(|x| g.contains(x))) {
            score.gate_hits += 1;
        }
    }
    score.questions = r.questions.len();
    let report_json = serde_json::to_string_pretty(&t.report).unwrap_or_default();
    Run {
        name: name.to_string(),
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
    use super::to_pg;

    #[test]
    fn pg_mode_switches_the_connection_type_only() {
        let ktr = "<transformation><connection><name>src</name><type>MYSQL</type><access>Native</access></connection>\
                   <step><type>TableInput</type></step>\
                   <connection><type>POSTGRESQL</type></connection>\
                   <connection><type>CASSANDRA</type></connection></transformation>";
        let pg = to_pg(ktr);
        assert!(pg.contains("<name>src</name><type>POSTGRESQL</type><access>Native</access>"));
        assert!(
            pg.contains("<step><type>TableInput</type></step>"),
            "a step's type is untouched"
        );
        assert!(
            pg.contains("<type>CASSANDRA</type>"),
            "an engine outside the list is untouched"
        );
        assert_eq!(pg.matches("POSTGRESQL").count(), 2);
    }

    #[test]
    fn text_without_connections_is_unchanged() {
        let ktr = "<job><entry><type>TRANS</type></entry><connection>unterminated";
        assert_eq!(to_pg(ktr), ktr);
    }
}
