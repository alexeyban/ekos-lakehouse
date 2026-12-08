//! `lakehouse talend …` (EKOS RFC 0268): Talend projects into silver and gold dbt models.
//!
//! This module is a raw-content entry point (RFC 0043): every file is checked against the
//! excluded-path globs and redacted before the model sees it, as `pentaho_cmd` does.

use crate::pentaho_cmd::{WriteOutcome, write_translation_of};
use crate::plan_cmd::{read_lock, sha256};
use crate::settings::Settings;
use crate::sync::git;
use ekos::extension::CommandContext;
use ekos_common::redaction::{RedactionConfig, is_excluded_path, redact};
use ekos_talend::{PROJECT_MARKER, Project, ProjectFile, Role, read_project, role};
use serde_json::json;
use std::path::{Path, PathBuf};

/// A file larger than this is skipped (a job item is rarely over a few MB).
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// A Talend project of the workspace: its name (the directory's) and directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDir {
    pub name: String,
    pub path: PathBuf,
}

/// Whether a pipeline-repository path belongs to a Talend translation: `generate` leaves these
/// alone, `talend translate` owns them per project.
pub fn is_talend_path(path: &str) -> bool {
    path.starts_with("talend/")
        || path.starts_with("proposals/talend-")
        || path.contains("/talend/")
}

fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || ekos_talend::SKIPPED_DIRS.contains(&name)
}

/// Every directory holding `talend.project` under the workspace's observed directories.
pub fn projects(ctx: &CommandContext<'_>) -> Vec<ProjectDir> {
    let mut out = Vec::new();
    for base in ctx.config.observe_bases(ctx.cwd) {
        let mut stack = vec![base.path.clone()];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if p.is_dir() {
                    if !skip_dir(&name) {
                        stack.push(p);
                    }
                } else if name == PROJECT_MARKER {
                    let name = d
                        .file_name()
                        .map_or_else(|| base.key.clone(), |n| n.to_string_lossy().into_owned());
                    if !out.iter().any(|x: &ProjectDir| x.path == d) {
                        out.push(ProjectDir {
                            name,
                            path: d.clone(),
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// A project's files, excluded paths dropped and every text redacted (RFC 0043).
pub fn read_dir(root: &Path, redaction: &RedactionConfig) -> Project {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !skip_dir(&name) {
                    stack.push(p);
                }
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if role(&rel) == Role::Other
                || is_excluded_path(&rel, redaction)
                || e.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE_BYTES
            {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&p) {
                files.push(ProjectFile {
                    path: rel,
                    text: redact(&text, redaction),
                });
            }
        }
    }
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    read_project(&name, &files)
}

/// `lakehouse talend scan`: the projects and their jobs. Reads the source files only.
pub fn scan(ctx: &CommandContext<'_>, as_json: bool) -> anyhow::Result<()> {
    let redaction = ctx.config.redaction_config();
    let rows: Vec<serde_json::Value> = projects(ctx)
        .iter()
        .map(|d| {
            let p = read_dir(&d.path, &redaction);
            json!({
                "project": d.name,
                "path": d.path.display().to_string(),
                "jobs": p.jobs.iter().filter(|j| j.latest).count(),
                "joblets": p.joblets.len(),
            })
        })
        .collect();
    if as_json {
        println!("{}", serde_json::to_string(&rows)?);
    } else if rows.is_empty() {
        println!("no Talend project (a directory holding talend.project) under the sources");
    } else {
        for r in &rows {
            println!(
                "{}: {} jobs, {} joblets ({})",
                r["project"].as_str().unwrap_or(""),
                r["jobs"],
                r["joblets"],
                r["path"].as_str().unwrap_or("")
            );
        }
    }
    Ok(())
}

/// Options of `lakehouse talend translate`.
pub struct TranslateOptions {
    pub project: String,
    /// Write into this directory instead of proposing a branch.
    pub out: Option<PathBuf>,
    /// Plan every enabled model on Trino (when a Trino URL is configured).
    pub explain: bool,
    pub json: bool,
    /// Jobs translated without pattern recognition (`*` for every job).
    pub faithful: std::collections::BTreeSet<String>,
    /// The JVM locale the jobs ran under.
    pub locale: Option<String>,
    /// Let a metered model draft the gaps (RFC 0205); an Ollama route needs no permission.
    pub allow_metered: bool,
}

/// The names of a project's jobs, from its item files (`process/…/<name>_<version>.item`).
fn project_jobs(root: &Path) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let mut stack = vec![root.join("process")];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Some(stem) = p
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".item"))
                && let Some((name, _version)) = stem.rsplit_once('_')
            {
                out.insert(name.to_string());
            }
        }
    }
    out
}

/// Where the latest translation of each project is kept: `<state>/lakehouse/talend/<pkg>.json`.
pub fn state_dir(ctx: &CommandContext<'_>) -> PathBuf {
    ctx.config
        .ekos_dir(ctx.cwd)
        .join("lakehouse")
        .join("talend")
}

/// The report, each model's SQL and the proposal, as one file.
pub fn save_report(
    dir: &Path,
    project: &str,
    where_: &str,
    t: &ekos_lakehouse_talend_dbt::Translation,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let pkg = ekos_lakehouse_etl_dbt::slug(project);
    let sql: std::collections::BTreeMap<&str, &str> = t
        .report
        .models
        .iter()
        .filter_map(|m| t.files.get(&m.path).map(|f| (m.name.as_str(), f.as_str())))
        .collect();
    let doc = json!({
        "project": project,
        "where": where_,
        "report": t.report,
        "sql": sql,
        "proposal": t.files.get(&format!("proposals/talend-{pkg}.md")),
    });
    std::fs::write(
        dir.join(format!("{pkg}.json")),
        serde_json::to_string(&doc)? + "\n",
    )?;
    Ok(())
}

/// The checked drafts and what drafting did, kept beside the report for `verify` and a reviewer:
/// `<state>/lakehouse/talend/<pkg>.drafts.json`.
fn save_drafts(
    dir: &Path,
    project: &str,
    drafts: &std::collections::BTreeMap<(String, String, String), ekos_lakehouse_etl_rel::Draft>,
    outcomes: &[crate::pentaho_cmd::DraftOutcome],
) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let pkg = ekos_lakehouse_etl_dbt::slug(project);
    let list: Vec<serde_json::Value> = drafts
        .iter()
        .map(|((job, component, port), d)| json!({"job": job, "component": component, "port": port, "draft": d}))
        .collect();
    std::fs::write(
        dir.join(format!("{pkg}.drafts.json")),
        serde_json::to_string_pretty(&json!({"drafts": list, "outcomes": outcomes}))? + "\n",
    )?;
    Ok(())
}

/// The drafts `translate` kept for `project`, if any.
fn saved_drafts(
    dir: &Path,
    project: &str,
) -> std::collections::BTreeMap<(String, String, String), ekos_lakehouse_etl_rel::Draft> {
    let pkg = ekos_lakehouse_etl_dbt::slug(project);
    let Ok(text) = std::fs::read_to_string(dir.join(format!("{pkg}.drafts.json"))) else {
        return Default::default();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Default::default();
    };
    v["drafts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let d: ekos_lakehouse_etl_rel::Draft =
                serde_json::from_value(e["draft"].clone()).ok()?;
            Some((
                (
                    e["job"].as_str()?.to_string(),
                    e["component"].as_str()?.to_string(),
                    e["port"].as_str()?.to_string(),
                ),
                d,
            ))
        })
        .collect()
}

/// `lakehouse talend report`: the latest translation of each project (one, with `project`; one
/// component of it, with `component` = `JOB:COMPONENT`). Reads the files `translate` saved.
pub fn report_json(
    dir: &Path,
    project: Option<&str>,
    component: Option<&str>,
) -> anyhow::Result<serde_json::Value> {
    let mut docs: Vec<serde_json::Value> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .filter(|p| {
                let n = p.to_string_lossy();
                !n.ends_with(".verification.json") && !n.ends_with(".drafts.json")
            })
            .collect();
        paths.sort();
        for p in paths {
            let text = std::fs::read_to_string(&p)?;
            docs.push(serde_json::from_str(&text)?);
        }
    }
    let summary = |d: &serde_json::Value| {
        let r = &d["report"];
        let models = r["models"].as_array().cloned().unwrap_or_default();
        let count = |f: &dyn Fn(&serde_json::Value) -> bool| models.iter().filter(|m| f(m)).count();
        json!({
            "models": models.len(),
            "enabled": count(&|m| m["enabled"] == true),
            "snapshots": count(&|m| m["layer"] == "snapshot"),
            "exact": count(&|m| m["fidelity"] == "exact"),
            "rewritten": count(&|m| m["fidelity"] == "rewritten"),
            "gap": count(&|m| m["fidelity"] == "gap"),
            "questions": r["questions"].as_array().map_or(0, Vec::len),
            "patterns": r["patterns"].as_array().map_or(0, Vec::len),
            "statements": r["statements"].as_array().map_or(0, Vec::len),
        })
    };
    let projects: Vec<serde_json::Value> = docs
        .iter()
        .map(|d| {
            json!({
                "project": d["project"],
                "translation": "translated",
                "where": d["where"],
                "summary": summary(d),
            })
        })
        .collect();
    let Some(name) = project else {
        return Ok(json!({ "projects": projects }));
    };
    let Some(d) = docs.iter().find(|d| d["project"] == name) else {
        return Ok(json!({ "projects": projects, "state": "not translated" }));
    };
    let r = &d["report"];
    let models: Vec<serde_json::Value> = r["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let mut m = m.clone();
            m["why"] = json!(m["gaps"].as_array().and_then(|g| g.first()).cloned());
            m
        })
        .collect();
    let components: Vec<serde_json::Value> = r["components"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let mut c = c.clone();
            c["notes_text"] = json!(c["notes"].as_array().map(|n| {
                n.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            }));
            c
        })
        .collect();
    // The data flow, component by component: an edge from each input.
    let nodes: Vec<serde_json::Value> = components
        .iter()
        .map(|c| json!({ "id": c["id"], "label": c["component"], "group": c["job"], "fidelity": c["fidelity"] }))
        .collect();
    let edges: Vec<serde_json::Value> = components
        .iter()
        .flat_map(|c| {
            c["inputs"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|i| json!({ "from": i, "to": c["id"] }))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut out = json!({
        "projects": projects,
        "state": "translated",
        "graph": { "nodes": nodes, "edges": edges },
        "project": d["project"],
        "where": d["where"],
        "summary": summary(d),
        "models": models,
        "components": components,
        "patterns": r["patterns"],
        "questions": r["questions"],
        "statements": r["statements"],
        "proposal": d["proposal"],
        // The latest differential run's comparison, when there is one (RFC 0268 phase 3).
        "verification": verification_of(dir, name),
    });
    if let Some(id) = component {
        let Some(c) = components.iter().find(|c| c["id"] == id) else {
            anyhow::bail!("`{name}` has no component `{id}` (as JOB:COMPONENT)");
        };
        let sql: Vec<String> = c["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let m = m.as_str()?;
                Some(format!("-- {m}\n{}", d["sql"][m].as_str()?))
            })
            .collect();
        let mut c = c.clone();
        c["sql"] = json!(sql.join("\n\n"));
        out["component"] = c;
    }
    Ok(out)
}

/// Options of `lakehouse talend verify`.
pub struct VerifyOptions {
    pub project: String,
    /// The runner's output directory (`scripts/talend-sandbox/run.sh`).
    pub run: PathBuf,
    /// A Trino used only for this: its `memory` catalog holds the landed files and the models.
    pub trino_url: String,
    pub faithful: std::collections::BTreeSet<String>,
    pub locale: Option<String>,
    pub json: bool,
    /// RFC 0281 §3: what equality allows; exact by default, always written into the report.
    pub tolerance: ekos_lakehouse_etl_verify::Tolerance,
    /// RFC 0281 §4: run the mutation check on every model that compares equal with rows.
    pub mutants: bool,
}

/// `lakehouse talend verify <project> --run <dir>`: EKOS RFC 0268 phase 3's comparison. The models'
/// first build, on the same input as the sandbox run, against the tables the jobs wrote.
pub fn verify(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &VerifyOptions,
) -> anyhow::Result<()> {
    use crate::verify_run as vr;
    use ekos_lakehouse_talend_dbt::verify as v;
    let all = projects(ctx);
    let Some(dir) = all.iter().find(|p| p.name == o.project) else {
        anyhow::bail!("no Talend project `{}`", o.project);
    };
    let out_dir = o.run.join("out");
    let manifest: serde_json::Value = serde_json::from_str(
        std::fs::read_to_string(out_dir.join("manifest.json"))?.trim_start_matches('\u{feff}'),
    )?;
    let plan_doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(o.run.join("plan.json"))?)?;
    let locale = match o.locale.as_deref() {
        None => None,
        Some(tag) => Some(
            ekos_lakehouse_talend_dbt::Locale::parse(tag)
                .ok_or_else(|| anyhow::anyhow!("unknown locale `{tag}`"))?,
        ),
    };
    let project = read_dir(&dir.path, &ctx.config.redaction_config());
    let s = ekos_lakehouse_talend_dbt::Settings {
        project: o.project.clone(),
        source_database: settings.source_database.clone(),
        sources: Vec::new(),
        faithful: o.faithful.clone(),
        locale,
        // The drafts `translate` kept, so what is verified is what it produced.
        drafts: saved_drafts(&state_dir(ctx), &o.project),
    };
    // An empty plan: a model reading a lakehouse table is not verified, by name.
    let plan = ekos_lakehouse_bronze::plan::plan(&[], &Default::default());
    let options = ekos_lakehouse_talend_rel::Options {
        locale,
        drafts: s.drafts.clone(),
    };
    let (t, specs) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, || {
                (
                    ekos_lakehouse_talend_dbt::translate(&project, &plan, &s),
                    v::file_specs(&project, &options),
                )
            })
            .map(|h| h.join())
    })
    .map_err(|e| anyhow::anyhow!("cannot start the translation: {e}"))?
    .map_err(|_| anyhow::anyhow!("the translation failed"))?;

    let client = ekos_lakehouse_trino::Client::new(ekos_lakehouse_trino::Connection {
        base_url: o.trino_url.clone(),
        user: "ekos".into(),
        catalog: None,
        schema: None,
    })?;
    let id = &sha256(&format!("{}{:?}", o.project, std::time::SystemTime::now()))[..8];
    let schema = |s: &str| format!("\"memory\".\"v{id}_{s}\"");
    let exec = |sql: &str| client.execute(sql).map_err(|e| e.to_string());
    let mut created: Vec<String> = Vec::new();
    for sc in [
        "talend_files",
        "silver_talend",
        "gold_talend",
        "snapshots_talend",
    ] {
        exec(&format!("CREATE SCHEMA {}", schema(sc)))
            .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
        created.push(schema(sc));
    }
    let prefix = format!("v{id}_");
    let pkg = ekos_lakehouse_etl_dbt::slug(&o.project);
    let reasons = vr::read_reasons(&state_dir(ctx).join(format!("{pkg}.mutation-reasons.json")))?;
    // `gen-inputs` marks the plan of a run it wrote the inputs of.
    let data = if plan_doc["data"] == "generated" {
        ekos_lakehouse_etl_verify::DataOrigin::Generated
    } else {
        ekos_lakehouse_etl_verify::DataOrigin::Own
    };
    let checking = vr::Checking {
        tolerance: &o.tolerance,
        reasons: &reasons,
        mutants: o.mutants,
        data,
    };
    let (nodes, targets, surrogates) = talend_nodes(&t);
    let lander = TalendLander {
        t: &t,
        specs: &specs,
    };
    let h = vr::Harness {
        nodes: &nodes,
        targets: &targets,
        surrogates: &surrogates,
        files_source: "talend_files",
        plan: &plan,
        exec: &exec,
        schema: &schema,
        prefix: &prefix,
        checking: &checking,
        lander: &lander,
    };
    let rd = vr::RunDir {
        run: &o.run,
        out_dir: &out_dir,
        manifest: &manifest,
        plan_doc: &plan_doc,
        legacy_dir: &|to: &str| to.replace('/', "\\"),
        project: &t.report.project,
        scope_one: "one Talend run from empty tables against each model's first build; incremental runs are not compared",
        scope_two: "run 1 from empty tables against each model's first build; run 2 on the tables run 1 left against each model's second (incremental) build",
    };
    let result = vr::verify_in(&h, &rd);
    vr::drop_schemas(&client, &created);
    let report = result?;
    let dir_state = state_dir(ctx);
    std::fs::create_dir_all(&dir_state)?;
    std::fs::write(
        dir_state.join(format!("{pkg}.verification.json")),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    if o.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        vr::print_report(&report);
    }
    Ok(())
}

/// The harness's nodes and targets from a Talend translation: every model of the report in its
/// order, built where its layer's schema and its alias say; the gold models with a target table.
fn talend_nodes(
    t: &ekos_lakehouse_talend_dbt::Translation,
) -> (
    Vec<crate::verify_run::Node>,
    Vec<crate::verify_run::Target>,
    std::collections::BTreeSet<String>,
) {
    use crate::verify_run::{Node, NodeLayer, Target, config_value};
    use ekos_lakehouse_talend_dbt::Layer;
    let nodes = t
        .report
        .models
        .iter()
        .map(|m| {
            let sql = t.files.get(&m.path).cloned().unwrap_or_default();
            let (layer, location) = match m.layer {
                Layer::Silver => (
                    NodeLayer::Silver,
                    (
                        "silver_talend".to_string(),
                        config_value(&sql, "alias").unwrap_or(m.name.clone()),
                    ),
                ),
                Layer::Gold => (
                    NodeLayer::Gold,
                    (
                        "gold_talend".to_string(),
                        config_value(&sql, "alias").unwrap_or(m.name.clone()),
                    ),
                ),
                Layer::Snapshot => (
                    NodeLayer::Snapshot,
                    ("snapshots_talend".to_string(), m.name.clone()),
                ),
            };
            Node {
                name: m.name.clone(),
                layer,
                sql,
                enabled: m.enabled,
                materialization: m.materialization.clone(),
                location,
            }
        })
        .collect();
    let targets = t
        .report
        .models
        .iter()
        .filter(|m| m.layer == Layer::Gold && m.target.is_some())
        .map(|m| Target {
            model: m.name.clone(),
            table: m.target.clone().unwrap_or_default(),
            enabled: m.enabled,
            disabled: m.gaps.first().cloned().unwrap_or_default(),
            jobs: m.job.split(", ").map(str::to_string).collect(),
            clock: m.clock.clone(),
            sql: t.files.get(&m.path).cloned().unwrap_or_default(),
        })
        .collect();
    let surrogates = t
        .report
        .models
        .iter()
        .filter_map(|m| m.surrogate.as_ref().map(|s| s.to_lowercase()))
        .collect();
    (nodes, targets, surrogates)
}

/// Talend's file sources, parsed as each file component reads them and landed typed.
struct TalendLander<'a> {
    t: &'a ekos_lakehouse_talend_dbt::Translation,
    specs: &'a [ekos_lakehouse_etl_verify::FileSpec],
}

impl crate::verify_run::Lander for TalendLander<'_> {
    fn land(
        &self,
        h: &crate::verify_run::Harness<'_>,
        inputs: &[(PathBuf, String)],
        replace: bool,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        use crate::verify_run::{q, trino_type_name};
        use ekos_lakehouse_talend_dbt::verify as v;
        let mut landed = Vec::new();
        for (name, file) in &self.t.report.files {
            let Some(spec) = self.specs.iter().find(|s| &s.file == file) else {
                landed.push(json!({"source": name, "landed": false, "reason": "no file component reads it"}));
                continue;
            };
            let mut rows = Vec::new();
            let mut matched = Vec::new();
            for (from, to) in inputs {
                let candidates: Vec<PathBuf> = if from.is_dir() {
                    std::fs::read_dir(from)?
                        .flatten()
                        .map(|e| e.path())
                        .collect()
                } else {
                    vec![from.clone()]
                };
                for f in candidates {
                    let fname = f
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or_default()
                        .to_string();
                    let hit = if file.contains('*') || file.contains('?') {
                        v::mask_matches(file, &fname)
                    } else {
                        file.rsplit(['/', '\\']).next() == Some(fname.as_str())
                    };
                    if !hit {
                        continue;
                    }
                    // `$path` as the job saw it: the VM's absolute path (Java's `getAbsolutePath`).
                    let vm_path = format!("{to}\\{fname}");
                    rows.extend(
                        v::parse_file(&std::fs::read(&f)?, spec, &vm_path)
                            .map_err(|e| anyhow::anyhow!(e))?,
                    );
                    matched.push(fname);
                }
            }
            let target = format!("{}.{}", (h.schema)("talend_files"), q(name));
            if replace {
                let _ = h.run(&format!("DROP TABLE IF EXISTS {target}"));
            }
            let cols: Vec<(String, &str)> = spec
                .columns
                .iter()
                .map(|(c, ty)| (c.clone(), trino_type_name(*ty)))
                .collect();
            h.insert_rows(&target, &cols, &rows, name)?;
            landed.push(json!({"source": name, "file": file, "component": format!("{}:{}", spec.job, spec.component), "files": matched, "rows": rows.len(), "landed": true}));
        }
        Ok(landed)
    }
}

/// The saved verification of `project`, flattened for a table: one row per model.
fn verification_of(dir: &Path, project: &str) -> serde_json::Value {
    let pkg = ekos_lakehouse_etl_dbt::slug(project);
    let Ok(text) = std::fs::read_to_string(dir.join(format!("{pkg}.verification.json"))) else {
        return serde_json::Value::Null;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return serde_json::Value::Null;
    };
    let rows: Vec<serde_json::Value> = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            json!({
                "model": m["model"],
                "table": m["table"],
                "result": m["result"],
                // Reports written before RFC 0281 spell the legacy side `talend`.
                "rows": m["rows"].as_u64().or(m["legacy_rows"].as_u64()).or(m["talend_rows"].as_u64()),
                "only_legacy": if m["only_legacy_count"].is_null() { m["only_talend_count"].clone() } else { m["only_legacy_count"].clone() },
                "columns": m["by_column"]["columns"].as_array().map(|x| x.iter().filter_map(|c| c["column"].as_str()).collect::<Vec<_>>().join(", ")),
                "mutants": m["mutation"]["scored"].as_u64().map(|n| format!("{}/{n} killed", m["mutation"]["killed"])),
                "only_dbt": m["only_dbt_count"],
                "excluded": m["excluded"].as_array().map(|x| x.iter().filter_map(|e| e[0].as_str()).collect::<Vec<_>>().join(", ")),
                "reason": m["reason"],
            })
        })
        .collect();
    json!({
        "summary": v["summary"],
        "run": v["run"],
        "run_day": v["run_day"],
        "scope": v["scope"],
        "control": v["control"],
        "mutation_score": v["mutation_score"],
        "tolerance": v["tolerance_in_words"],
        "models": rows,
    })
}

/// `lakehouse talend translate <project>`.
pub async fn translate(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &TranslateOptions,
    repo: &Path,
) -> anyhow::Result<()> {
    let all = projects(ctx);
    let Some(dir) = all.iter().find(|p| p.name == o.project) else {
        anyhow::bail!(
            "no Talend project `{}` (have: {})",
            o.project,
            all.iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    let plan = read_lock(repo).map_err(|e| {
        anyhow::anyhow!(
            "{e}: run `lakehouse generate` first — Talend tables resolve to the deployed silver models"
        )
    })?;
    let locale = match o.locale.as_deref() {
        None => None,
        Some(tag) => Some(
            ekos_lakehouse_talend_dbt::Locale::parse(tag).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown locale `{tag}` (known: {})",
                    ekos_lakehouse_talend_dbt::Locale::KNOWN.join(", ")
                )
            })?,
        ),
    };
    let unknown: Vec<&String> = o
        .faithful
        .iter()
        .filter(|j| *j != "*" && !project_jobs(&dir.path).contains(*j))
        .collect();
    if !unknown.is_empty() {
        anyhow::bail!("--faithful names no job of `{}`: {unknown:?}", o.project);
    }
    let project = read_dir(&dir.path, &ctx.config.redaction_config());
    let mut s = ekos_lakehouse_talend_dbt::Settings {
        project: o.project.clone(),
        source_database: settings.source_database.clone(),
        sources: crate::settings::etl_sources(settings, ctx.cwd, &plan)?,
        faithful: o.faithful.clone(),
        locale,
        drafts: Default::default(),
    };
    // A long Java concatenation is a deep SQL expression: the parser needs more stack than an
    // async worker thread has.
    let run = |s: &ekos_lakehouse_talend_dbt::Settings| {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(scope, || {
                    let options = ekos_lakehouse_talend_rel::Options {
                        locale: s.locale,
                        drafts: s.drafts.clone(),
                    };
                    (
                        ekos_lakehouse_talend_dbt::translate(&project, &plan, s),
                        ekos_lakehouse_talend_dbt::draft::requests(&project, &options),
                    )
                })
                .map(|h| h.join())
        })
        .map_err(|e| anyhow::anyhow!("cannot start the translation: {e}"))?
        .map_err(|_| anyhow::anyhow!("the translation failed"))
    };
    let (mut t, requests) = run(&s)?;
    // RFC 0205 for Talend (RFC 0268 phase 3): the gaps a model may draft, by the configured
    // `translate` route. An Ollama route needs no permission; any other needs --allow-metered.
    let mut draft_outcomes = Vec::new();
    if !requests.is_empty() {
        let router = ekos_recovery::LlmRouter::new(&ctx.config.llm, &ctx.config.ekos_dir(ctx.cwd));
        let route = router.route(ekos_recovery::Task::Translate);
        if route.provider != "ollama" && !o.allow_metered {
            println!(
                "{} gaps could be drafted by {} ({}, metered): rerun with --allow-metered",
                requests.len(),
                route.models.join(" → "),
                route.provider
            );
        } else {
            let provider = router
                .provider(ekos_recovery::Task::Translate)
                .map_err(|e| anyhow::anyhow!("the translate model: {e}"))?;
            let (drafts, outcomes) = crate::pentaho_cmd::draft_all_with(
                &requests,
                provider.as_ref(),
                3,
                &ekos_lakehouse_talend_dbt::draft::prompt,
                ekos_lakehouse_talend_dbt::draft::PROMPT_VERSION,
            )
            .await;
            println!(
                "{} of {} gaps drafted by {}",
                drafts.len(),
                requests.len(),
                provider.model_name()
            );
            s.drafts = drafts
                .into_iter()
                .map(
                    |((job, step), d): ((String, String), ekos_lakehouse_etl_rel::Draft)| {
                        (ekos_lakehouse_talend_dbt::draft::key_of(&job, &step), d)
                    },
                )
                .collect();
            draft_outcomes = outcomes;
            t = run(&s)?.0;
        }
    }
    let pkg = ekos_lakehouse_etl_dbt::slug(&o.project);
    // Gate 4: Trino plans every enabled model; one it refuses is disabled with its message. A
    // model reading a landed file is not planned (where the file lands is a question).
    let mut explained = 0usize;
    let mut not_planned = 0usize;
    if o.explain && settings.trino_url.is_some() {
        let names: Vec<String> = t
            .report
            .models
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.name.clone())
            .collect();
        let mut checks = Vec::new();
        for n in &names {
            let path = &t
                .report
                .models
                .iter()
                .find(|m| &m.name == n)
                .expect("listed")
                .path;
            if t.files[path].contains("{{ source('talend_files'") {
                not_planned += 1;
                continue;
            }
            checks.push((
                n.clone(),
                ekos_lakehouse_etl_dbt::plannable_sql(n, &t.files, &plan),
            ));
        }
        let conn = settings.trino_connection()?;
        let results = tokio::task::spawn_blocking(move || {
            let client = ekos_lakehouse_trino::Client::new(conn).map_err(|e| e.to_string())?;
            Ok::<_, String>(
                checks
                    .into_iter()
                    .map(|(n, sql)| {
                        let r = sql.and_then(|s| {
                            client
                                .execute(&format!("EXPLAIN {s}"))
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        });
                        (n, r)
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .await?
        .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
        let mut refused = false;
        for (n, r) in results {
            match r {
                Ok(()) => explained += 1,
                Err(e) => {
                    refused = true;
                    ekos_lakehouse_talend_dbt::disable_model(
                        &mut t,
                        &n,
                        &format!("Trino cannot plan it: {e}"),
                    );
                }
            }
        }
        if refused {
            ekos_lakehouse_talend_dbt::rewrite_report(&mut t);
        }
    }
    let (where_, outcome) = match &o.out {
        Some(out) => {
            let w = write_translation_of(out, "talend", &pkg, &t.files)?;
            (out.display().to_string(), w)
        }
        None => propose(repo, &pkg, &t)?,
    };
    // The latest translation, for `talend report` and the console, before anyone merges it.
    save_report(&state_dir(ctx), &o.project, &where_, &t)?;
    save_drafts(&state_dir(ctx), &o.project, &s.drafts, &draft_outcomes)?;
    let enabled = t.report.models.iter().filter(|m| m.enabled).count();
    if o.json {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "project": o.project,
                "where": where_,
                "jobs": t.report.jobs.len(),
                "models": t.report.models.len(),
                "enabled": enabled,
                "questions": t.report.questions.len(),
                "statements": t.report.statements.len(),
                "watermarks": t.report.watermarks.len(),
                "explained": explained,
                "not_planned": not_planned,
                "write": outcome,
            }))?
        );
    } else {
        println!(
            "{}: {} jobs; {} models ({enabled} enabled), {} questions, {} statements → {where_}",
            o.project,
            t.report.jobs.len(),
            t.report.models.len(),
            t.report.questions.len(),
            t.report.statements.len()
        );
        if o.explain && settings.trino_url.is_some() {
            println!(
                "  Trino planned {explained} models; {not_planned} read a landed file and were not planned"
            );
        }
        for k in &outcome.kept {
            println!("  kept (edited by hand): {k}");
        }
    }
    Ok(())
}

/// Writes the translation on branch `ekos/talend/<project>/<id>` (a worktree, as `pentaho
/// translate` does).
fn propose(
    repo: &Path,
    pkg: &str,
    t: &ekos_lakehouse_talend_dbt::Translation,
) -> anyhow::Result<(String, WriteOutcome)> {
    anyhow::ensure!(
        repo.join(".git").exists(),
        "{} is not a git repository: run `lakehouse generate` first",
        repo.display()
    );
    let id = &sha256(&t.files.values().cloned().collect::<Vec<_>>().join("\u{0}"))[..12];
    let branch = format!("ekos/talend/{pkg}/{id}");
    for other in git(
        repo,
        &[
            "branch",
            "--list",
            "--format=%(refname:short)",
            &format!("ekos/talend/{pkg}/*"),
        ],
    )?
    .lines()
    {
        if other != branch {
            git(repo, &["branch", "-D", other])?;
        }
    }
    if git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
    {
        return Ok((
            format!("branch {branch} (unchanged)"),
            WriteOutcome::default(),
        ));
    }
    let wt = std::env::temp_dir().join(format!("ekos-lh-talend-{pkg}-{id}"));
    let _ = std::fs::remove_dir_all(&wt);
    git(repo, &["worktree", "prune"])?;
    git(
        repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &branch,
            wt.to_str().expect("utf-8"),
            "HEAD",
        ],
    )?;
    let built = (|| -> anyhow::Result<(bool, WriteOutcome)> {
        let w = write_translation_of(&wt, "talend", pkg, &t.files)?;
        let changed = crate::sync::commit_all_pub(
            &wt,
            &format!(
                "lakehouse: translate Talend project {pkg}\n\nOpen proposals/talend-{pkg}.md. Merging is the approval."
            ),
        )?;
        Ok((changed, w))
    })();
    git(
        repo,
        &["worktree", "remove", "--force", wt.to_str().expect("utf-8")],
    )?;
    let (changed, w) = built?;
    if !changed {
        git(repo, &["branch", "-D", &branch])?;
        return Ok((
            "nothing new: the repository already has this translation".into(),
            w,
        ));
    }
    Ok((format!("branch {branch}"), w))
}

/// Options of `lakehouse talend gen-inputs`.
pub struct GenInputsOptions {
    pub project: String,
    /// The inputs as the plan names them (`scripts/talend-sandbox` project root, or a run's `inputs`).
    pub like: PathBuf,
    /// Where the generated files go, in the same layout.
    pub out: PathBuf,
    pub max_rows: usize,
    pub locale: Option<String>,
    pub json: bool,
}

/// `lakehouse talend gen-inputs <project> --like <dir> --out <dir>`: EKOS RFC 0281 §5. Every file in
/// `--like` that a job's file component reads is written again in `--out` from rows the generator built
/// from the jobs' IR, in that component's format; other files are copied as they are. A row a delimited
/// file cannot hold (a null text field, a separator inside a value) is left out and listed. Writes
/// `generated.json` beside the files: the sources written, the rows and why each exists, what was left
/// out, and the IR facts no row could be built for.
pub fn gen_inputs(ctx: &CommandContext<'_>, o: &GenInputsOptions) -> anyhow::Result<()> {
    use ekos_lakehouse_etl_verify as v;
    let all = projects(ctx);
    let Some(dir) = all.iter().find(|p| p.name == o.project) else {
        anyhow::bail!("no Talend project `{}`", o.project);
    };
    let locale = match o.locale.as_deref() {
        None => None,
        Some(tag) => Some(
            ekos_lakehouse_talend_dbt::Locale::parse(tag)
                .ok_or_else(|| anyhow::anyhow!("unknown locale `{tag}`"))?,
        ),
    };
    let project = read_dir(&dir.path, &ctx.config.redaction_config());
    let options = ekos_lakehouse_talend_rel::Options {
        locale,
        drafts: saved_drafts(&state_dir(ctx), &o.project),
    };
    let (irs, specs) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, || {
                (
                    ekos_lakehouse_talend_dbt::verify::lowered_irs(&project, &options),
                    ekos_lakehouse_talend_dbt::verify::file_specs(&project, &options),
                )
            })
            .map(|h| h.join())
    })
    .map_err(|e| anyhow::anyhow!("cannot start the lowering: {e}"))?
    .map_err(|_| anyhow::anyhow!("the lowering failed"))?;
    let data = v::generate::generate(
        &irs,
        &v::generate::GenOptions {
            max_rows: o.max_rows,
            date_only: v::date_only_columns(&specs),
            types: Vec::new(),
        },
    );
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![o.like.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d)?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut written = Vec::new();
    let mut copied = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&o.like)?;
        let dest = o.out.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let spec = specs.iter().find(|s| v::mask_matches(&s.file, name));
        let generated = spec.and_then(|s| {
            data.sources
                .iter()
                .find(|g| g.source.schema.as_deref() == Some("files") && g.source.table == s.file)
        });
        let (Some(spec), Some(g)) = (spec, generated) else {
            std::fs::copy(f, &dest)?;
            copied.push(json!({"file": rel, "why": match spec {
                None => "no file component of the latest jobs reads it",
                Some(_) => "the generator has no rows for its source",
            }}));
            continue;
        };
        if let Err(e) = v::write_file(spec, &[]) {
            std::fs::copy(f, &dest)?;
            copied.push(json!({"file": rel, "why": e}));
            continue;
        }
        // The generator's columns in the file's order; `$path` is the reader's.
        let order: Vec<usize> = spec
            .columns
            .iter()
            .filter(|(n, _)| n != "$path")
            .map(|(n, _)| g.columns.iter().position(|c| c.name == *n))
            .collect::<Option<Vec<usize>>>()
            .ok_or_else(|| anyhow::anyhow!("{}: the IR's columns are not the file's", spec.file))?;
        let mut rows = Vec::new();
        let mut purposes = Vec::new();
        let mut left_out = Vec::new();
        for (row, purpose) in g.rows.iter().zip(&g.purposes) {
            let r: Vec<Option<String>> = order.iter().map(|i| row[*i].clone()).collect();
            match v::write_file(spec, std::slice::from_ref(&r)) {
                Ok(_) => {
                    rows.push(r);
                    purposes.push(purpose.clone());
                }
                Err(e) => left_out.push(json!({"purpose": purpose, "why": e})),
            }
        }
        std::fs::write(
            &dest,
            v::write_file(spec, &rows).map_err(|e| anyhow::anyhow!(e))?,
        )?;
        written.push(json!({
            "file": rel,
            "component": format!("{} / {}", spec.job, spec.component),
            "rows": rows.len(),
            "purposes": purposes,
            "left_out": left_out,
        }));
    }
    let report = json!({
        "about": "EKOS RFC 0281: input files generated from the jobs' relational IR. Each row's purpose says which filter, key or trap it is for.",
        "project": o.project,
        "max_rows": o.max_rows,
        "written": written,
        "copied": copied,
        "untraced": data.untraced,
        "cut": data.cut,
    });
    std::fs::write(
        o.out.join("generated.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    if o.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        for w in &written {
            println!(
                "generated  {} ({} rows, {} left out)",
                w["file"].as_str().unwrap_or_default(),
                w["rows"],
                w["left_out"].as_array().map_or(0, Vec::len)
            );
        }
        for c in &copied {
            println!(
                "copied     {}: {}",
                c["file"].as_str().unwrap_or_default(),
                c["why"].as_str().unwrap_or_default()
            );
        }
        println!(
            "{} IR facts had no row (see generated.json: untraced)",
            data.untraced.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talend_paths_are_the_translations_own() {
        assert!(is_talend_path("talend/shop/translation.json"));
        assert!(is_talend_path("proposals/talend-shop.md"));
        assert!(is_talend_path("dbt/models/gold/talend/shop/x.sql"));
        assert!(!is_talend_path("dbt/models/gold/pentaho/shop/x.sql"));
    }

    /// A one-job project: a file into a cleared table.
    fn shop() -> ekos_lakehouse_talend_dbt::Translation {
        let item = r#"<talendfile:ProcessType xmlns:talendfile="platform:/resource/org.talend.model/model/TalendFile.xsd" defaultContext="Default"><context name="Default"/><node componentName="tFileInputDelimited"><elementParameter field="TEXT" name="UNIQUE_NAME" value="tFileInputDelimited_1"/><elementParameter field="TEXT" name="FILENAME" value="&quot;/in/a.csv&quot;"/><metadata connector="FLOW" name="x"><column name="id" type="id_Integer" key="true"/></metadata></node><node componentName="tPostgresqlOutput"><elementParameter field="TEXT" name="UNIQUE_NAME" value="tDBOutput_1"/><elementParameter field="TEXT" name="TABLE" value="&quot;t&quot;"/><elementParameter field="TEXT" name="DATA_ACTION" value="INSERT"/><elementParameter field="TEXT" name="TABLE_ACTION" value="CLEAR"/><metadata connector="FLOW" name="x"><column name="id" type="id_Integer" key="true"/></metadata></node><connection connectorName="FLOW" label="row1" metaname="row1" source="tFileInputDelimited_1" target="tDBOutput_1"/></talendfile:ProcessType>"#;
        let p = read_project(
            "",
            &[ProjectFile {
                path: "process/jLoad_0.1.item".into(),
                text: item.into(),
            }],
        );
        let plan = ekos_lakehouse_bronze::plan::plan(&[], &Default::default());
        ekos_lakehouse_talend_dbt::translate(
            &p,
            &plan,
            &ekos_lakehouse_talend_dbt::Settings {
                project: "Shop".into(),
                ..Default::default()
            },
        )
    }

    #[test]
    fn the_report_serves_the_saved_translation_by_project_and_component() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            report_json(dir.path(), None, None).unwrap()["projects"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        save_report(dir.path(), "Shop", "ekos/talend/shop/x", &shop()).unwrap();
        let all = report_json(dir.path(), None, None).unwrap();
        assert_eq!(all["projects"][0]["project"], "Shop");
        assert_eq!(all["projects"][0]["where"], "ekos/talend/shop/x");
        let one = report_json(dir.path(), Some("Shop"), None).unwrap();
        assert_eq!(one["state"], "translated");
        assert!(!one["models"].as_array().unwrap().is_empty());
        assert!(
            one["graph"]["edges"]
                .as_array()
                .is_some_and(|e| !e.is_empty()),
            "{}",
            one["graph"]
        );
        assert!(one["proposal"].as_str().unwrap().contains("Talend project"));
        let c = report_json(dir.path(), Some("Shop"), Some("jLoad:tDBOutput_1")).unwrap();
        assert!(
            c["component"]["sql"]
                .as_str()
                .unwrap()
                .contains("materialized='table'"),
            "{}",
            c["component"]
        );
        assert!(report_json(dir.path(), Some("Shop"), Some("jLoad:tX")).is_err());
        assert_eq!(
            report_json(dir.path(), Some("Other"), None).unwrap()["state"],
            "not translated"
        );
        // A verification beside it is attached, never read as a translation.
        std::fs::write(
            dir.path().join("shop.verification.json"),
            r#"{"summary":"1 equal","models":[{"model":"m","table":"T","result":"equal","rows":3,"excluded":[["DT","set from the clock"]]}]}"#,
        )
        .unwrap();
        let all = report_json(dir.path(), None, None).unwrap();
        assert_eq!(all["projects"].as_array().unwrap().len(), 1);
        let one = report_json(dir.path(), Some("Shop"), None).unwrap();
        assert_eq!(one["verification"]["models"][0]["result"], "equal");
        assert_eq!(one["verification"]["models"][0]["excluded"], "DT");
    }
}
