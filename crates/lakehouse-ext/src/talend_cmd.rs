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
use std::collections::BTreeMap;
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
    // The project is translated as `corpus-eval` translates it (EKOS RFC 0284): against one
    // synthetic lakehouse source per engine its jobs read, whose every table is landed from the
    // run's own dump of the sandbox databases, taken before any job ran. A project whose jobs read
    // no table (fixture B reads files) gets empty plans: nothing changes for it.
    let synth = ekos_lakehouse_talend_dbt::verify::synthetic_plans(&project);
    let s = ekos_lakehouse_talend_dbt::Settings {
        project: o.project.clone(),
        source_database: settings.source_database.clone(),
        sources: synth.extras.clone(),
        faithful: o.faithful.clone(),
        locale,
        // The drafts `translate` kept, so what is verified is what it produced.
        drafts: saved_drafts(&state_dir(ctx), &o.project),
        // EKOS RFC 0286: the components the run probed, each compared like a target.
        probes: serde_json::from_value(plan_doc["probes"].clone()).unwrap_or_default(),
    };
    let own = synth.own;
    let plan = synth.union;
    let options = ekos_lakehouse_talend_rel::Options {
        locale,
        drafts: s.drafts.clone(),
    };
    let (t, specs) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, || {
                (
                    ekos_lakehouse_talend_dbt::translate(&project, &own, &s),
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
    let mut wanted: std::collections::BTreeSet<String> = [
        "talend_files",
        "silver_talend",
        "gold_talend",
        "snapshots_talend",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    wanted.extend(plan.tables.iter().map(ekos_lakehouse_silver::silver_schema));
    for sc in &wanted {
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
        union: &plan,
        setup: out_dir.join("dumps").join("r1_00_setup"),
    };
    let outputs = std::cell::RefCell::new(BTreeMap::new());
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
        outputs: &outputs,
    };
    // A VM run saw Windows paths; a Linux run (RFC 0284) records the paths its jobs saw.
    let posix = manifest["path_style"] == "posix";
    let legacy_dir = |to: &str| {
        if posix {
            to.to_string()
        } else {
            to.replace('/', "\\")
        }
    };
    let rd = vr::RunDir {
        run: &o.run,
        out_dir: &out_dir,
        manifest: &manifest,
        plan_doc: &plan_doc,
        legacy_dir: &legacy_dir,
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
    // EKOS RFC 0287: the translation and the run as ledger facts — what the evidence pack reads.
    let jobs: std::collections::BTreeSet<String> =
        targets.iter().flat_map(|t| t.jobs.clone()).collect();
    record_verification_facts(
        ctx,
        &o.run,
        &report,
        &outputs.borrow(),
        jobs,
        "talend",
        &t.report.project,
        |store| crate::migration_facts::record_talend_translation(store, &t),
    );
    if o.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        vr::print_report(&report);
    }
    Ok(())
}

/// Records a translation and its verification run in the ledger (EKOS RFC 0287). A ledger that
/// cannot be opened is reported, not fatal: the report file is written either way.
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_verification_facts(
    ctx: &ekos::extension::CommandContext<'_>,
    run_dir: &std::path::Path,
    report: &serde_json::Value,
    outputs: &BTreeMap<String, (usize, String)>,
    jobs: std::collections::BTreeSet<String>,
    engine: &str,
    project: &str,
    translation: impl FnOnce(&dyn ekos_ledger::KnowledgeStore) -> anyhow::Result<String>,
) {
    let done = crate::facts::open_store_waiting(ctx.config, ctx.cwd).and_then(|store| {
        let hash = translation(store.as_ref())?;
        crate::migration_facts::record_verification(
            store.as_ref(),
            &crate::migration_facts::Verification {
                engine,
                project,
                run_dir,
                report,
                outputs,
                translation: &hash,
                jobs: jobs.into_iter().collect(),
            },
        )
    });
    match done {
        Ok(id) => eprintln!("recorded verification run {} in the ledger", id.0),
        Err(e) => eprintln!("warning: the verification run is not in the ledger: {e:#}"),
    }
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
            arrival: None,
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

/// EKOS RFC 0285: what `talend land` and `talend check-built` read the lakehouse through.
pub struct LakehouseOptions {
    pub project: String,
    pub trino_url: String,
    /// The Iceberg catalog the pipeline's dbt profile writes to.
    pub catalog: String,
    pub locale: Option<String>,
    pub json: bool,
}

/// The project translated as `verify` translates it, with its file specs and synthetic plan.
fn translated(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &LakehouseOptions,
) -> anyhow::Result<(
    ekos_lakehouse_talend_dbt::Translation,
    Vec<ekos_lakehouse_etl_verify::FileSpec>,
    ekos_lakehouse_bronze::plan::Plan,
)> {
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
    let synth = ekos_lakehouse_talend_dbt::verify::synthetic_plans(&project);
    let s = ekos_lakehouse_talend_dbt::Settings {
        project: o.project.clone(),
        source_database: settings.source_database.clone(),
        sources: synth.extras.clone(),
        faithful: Default::default(),
        locale,
        drafts: saved_drafts(&state_dir(ctx), &o.project),
        probes: Vec::new(),
    };
    let options = ekos_lakehouse_talend_rel::Options {
        locale,
        drafts: s.drafts.clone(),
    };
    let own = synth.own;
    let (t, specs) = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, || {
                (
                    ekos_lakehouse_talend_dbt::translate(&project, &own, &s),
                    ekos_lakehouse_talend_dbt::verify::file_specs(&project, &options),
                )
            })
            .map(|h| h.join())
    })
    .map_err(|e| anyhow::anyhow!("cannot start the translation: {e}"))?
    .map_err(|_| anyhow::anyhow!("the translation failed"))?;
    Ok((t, specs, synth.union))
}

/// `talend land` (EKOS RFC 0285): one partition's files into the lakehouse's `talend_files`
/// tables, each replaced, parsed as each file component reads it — the code `verify` lands with.
/// `folder` is the partition's folder; `seen_as` the path the jobs would have read it from
/// (`ekos_file`), when it differs.
pub fn land(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &LakehouseOptions,
    folder: &Path,
    seen_as: Option<&str>,
) -> anyhow::Result<()> {
    use crate::verify_run as vr;
    let (mut t, specs, plan) = translated(settings, ctx, o)?;
    // Only the sources the folder has files for are replaced: a partition's folder holds that
    // day's files, and another source (a workbook read from a fixed path) keeps what it has.
    let names: Vec<String> = std::fs::read_dir(folder)?
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .collect();
    t.report.files.retain(|(_, file)| {
        names.iter().any(|n| {
            if file.contains('*') || file.contains('?') {
                ekos_lakehouse_talend_dbt::verify::mask_matches(file, n)
            } else {
                file.rsplit(['/', '\\']).next() == Some(n.as_str())
            }
        })
    });
    let client = ekos_lakehouse_trino::Client::new(ekos_lakehouse_trino::Connection {
        base_url: o.trino_url.clone(),
        user: "ekos".into(),
        catalog: None,
        schema: None,
    })?;
    let catalog = o.catalog.clone();
    let schema = |s: &str| format!("{}.{}", vr::q(&catalog), vr::q(s));
    let exec = |sql: &str| client.execute(sql).map_err(|e| e.to_string());
    exec(&format!(
        "CREATE SCHEMA IF NOT EXISTS {}",
        schema("talend_files")
    ))
    .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
    let reasons = BTreeMap::new();
    let tolerance = ekos_lakehouse_etl_verify::Tolerance::default();
    let checking = vr::Checking {
        tolerance: &tolerance,
        reasons: &reasons,
        mutants: false,
        data: ekos_lakehouse_etl_verify::DataOrigin::Own,
    };
    let lander = TalendLander {
        t: &t,
        specs: &specs,
        union: &ekos_lakehouse_bronze::plan::Plan {
            tables: Vec::new(),
            ..plan.clone()
        },
        setup: folder.join("no-setup-dump"),
    };
    let surrogates = std::collections::BTreeSet::new();
    let outputs = std::cell::RefCell::new(BTreeMap::new());
    let h = vr::Harness {
        nodes: &[],
        targets: &[],
        surrogates: &surrogates,
        files_source: "talend_files",
        plan: &plan,
        exec: &exec,
        schema: &schema,
        prefix: "",
        checking: &checking,
        lander: &lander,
        outputs: &outputs,
    };
    let as_dir = seen_as.map_or_else(|| folder.display().to_string(), str::to_string);
    let landed =
        crate::verify_run::Lander::land(&lander, &h, &[(folder.to_path_buf(), as_dir)], true)?;
    if o.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "landed": landed }))?
        );
    } else {
        for l in &landed {
            println!(
                "{}: {} row(s) from {}",
                l["source"].as_str().unwrap_or_default(),
                l["rows"],
                l["files"]
            );
        }
    }
    Ok(())
}

/// `talend check-built` (EKOS RFC 0285): the tables dbt built in the lakehouse compared with the
/// tables the project's own jobs left after run `run` of a sandbox run.
pub fn check_built(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &LakehouseOptions,
    run_dir: &Path,
    run: &str,
) -> anyhow::Result<()> {
    use crate::verify_run as vr;
    let (t, specs, plan) = translated(settings, ctx, o)?;
    let out_dir = run_dir.join("out");
    let manifest: serde_json::Value = serde_json::from_str(
        std::fs::read_to_string(out_dir.join("manifest.json"))?.trim_start_matches('\u{feff}'),
    )?;
    let plan_doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(run_dir.join("plan.json"))?)?;
    let client = ekos_lakehouse_trino::Client::new(ekos_lakehouse_trino::Connection {
        base_url: o.trino_url.clone(),
        user: "ekos".into(),
        catalog: None,
        schema: None,
    })?;
    let catalog = o.catalog.clone();
    let schema = |s: &str| format!("{}.{}", vr::q(&catalog), vr::q(s));
    let exec = |sql: &str| client.execute(sql).map_err(|e| e.to_string());
    let reasons = BTreeMap::new();
    let tolerance = ekos_lakehouse_etl_verify::Tolerance::default();
    let checking = vr::Checking {
        tolerance: &tolerance,
        reasons: &reasons,
        mutants: false,
        data: if plan_doc["data"] == "generated" {
            ekos_lakehouse_etl_verify::DataOrigin::Generated
        } else {
            ekos_lakehouse_etl_verify::DataOrigin::Own
        },
    };
    let (nodes, targets, surrogates) = talend_nodes(&t);
    let lander = TalendLander {
        t: &t,
        specs: &specs,
        union: &plan,
        setup: out_dir.join("dumps").join("r1_00_setup"),
    };
    let outputs = std::cell::RefCell::new(BTreeMap::new());
    let h = vr::Harness {
        nodes: &nodes,
        targets: &targets,
        surrogates: &surrogates,
        files_source: "talend_files",
        plan: &plan,
        exec: &exec,
        schema: &schema,
        prefix: "",
        checking: &checking,
        lander: &lander,
        outputs: &outputs,
    };
    let posix = manifest["path_style"] == "posix";
    let legacy_dir = |to: &str| {
        if posix {
            to.to_string()
        } else {
            to.replace('/', "\\")
        }
    };
    let rd = vr::RunDir {
        run: run_dir,
        out_dir: &out_dir,
        manifest: &manifest,
        plan_doc: &plan_doc,
        legacy_dir: &legacy_dir,
        project: &t.report.project,
        scope_one: "",
        scope_two: "",
    };
    let report = vr::compare_built(&h, &rd, run)?;
    if o.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        for m in report["models"].as_array().into_iter().flatten() {
            println!(
                "{:<12} {} → {}",
                m["result"].as_str().unwrap_or_default(),
                m["model"].as_str().unwrap_or_default(),
                m["table"].as_str().unwrap_or_default()
            );
        }
        println!("{}", report["summary"].as_str().unwrap_or_default());
    }
    Ok(())
}

/// Talend's file sources, parsed as each file component reads them and landed typed.
struct TalendLander<'a> {
    t: &'a ekos_lakehouse_talend_dbt::Translation,
    specs: &'a [ekos_lakehouse_etl_verify::FileSpec],
    /// Every table of the synthetic sources (EKOS RFC 0284).
    union: &'a ekos_lakehouse_bronze::plan::Plan,
    /// The runner's dump of the sandbox databases before any job ran, with `catalog.json`.
    setup: PathBuf,
}

impl TalendLander<'_> {
    /// Each synthetic source table under its silver model's name, from the setup dump: both sides
    /// read the same rows by construction. Types from the runner's catalog, else text.
    fn land_tables(
        &self,
        h: &crate::verify_run::Harness<'_>,
        replace: bool,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        use crate::verify_run::q;
        let catalog: BTreeMap<String, Vec<(String, String)>> =
            std::fs::read_to_string(self.setup.join("catalog.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
        let mut landed = Vec::new();
        for t in &self.union.tables {
            let key = format!("{}.{}", t.schema, t.table).to_lowercase();
            let target = format!(
                "{}.{}",
                (h.schema)(&ekos_lakehouse_silver::silver_schema(t)),
                q(&t.table)
            );
            if replace {
                let _ = h.run(&format!("DROP TABLE IF EXISTS {target}"));
            }
            let Ok(text) = std::fs::read_to_string(self.setup.join(format!("{key}.csv"))) else {
                landed.push(json!({"source": key, "landed": false, "reason": "the run dumped no such source table"}));
                continue;
            };
            let (header, rows) = ekos_lakehouse_etl_verify::parse_pg_csv(&text);
            let types = catalog.get(&key);
            let cols: Vec<(String, String)> = header
                .iter()
                .map(|c| {
                    let ty = types
                        .and_then(|ts| ts.iter().find(|(n, _)| n == c))
                        .map(|(_, t)| crate::pentaho_verify::trino_type_of_pg(t))
                        .unwrap_or_else(|| "varchar".into());
                    (c.clone(), ty)
                })
                .collect();
            let c: Vec<(String, &str)> =
                cols.iter().map(|(n, t)| (n.clone(), t.as_str())).collect();
            h.insert_rows(&target, &c, &rows, &key)?;
            landed.push(json!({"source": key, "rows": rows.len(), "landed": true, "when": "before the run"}));
        }
        Ok(landed)
    }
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
                    // `ekos_file` as the job saw it (Java's `getAbsolutePath`): the VM's Windows
                    // path, or the Linux runner's (RFC 0284).
                    let sep = if to.contains('\\') { '\\' } else { '/' };
                    let vm_path = format!("{to}{sep}{fname}");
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
        landed.extend(self.land_tables(h, replace)?);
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
        probes: Vec::new(),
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
    // EKOS RFC 0287: the translation as ledger facts (the evidence pack's mapping and questions).
    match crate::facts::open_store_waiting(ctx.config, ctx.cwd)
        .and_then(|store| crate::migration_facts::record_talend_translation(store.as_ref(), &t))
    {
        Ok(h) => eprintln!("recorded translation {h} in the ledger"),
        Err(e) => eprintln!("warning: the translation is not in the ledger: {e:#}"),
    }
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
    pub like: Option<PathBuf>,
    /// The sandbox databases' relations and column types (`run.py --catalog`): every table the
    /// jobs read and do not write gets rows (EKOS RFC 0284).
    pub catalog: Option<PathBuf>,
    /// The database a relation no catalog database holds is created in (with its DDL). With
    /// `plan`, the plan's `create_in` when not given.
    pub create_in: Option<String>,
    /// A sandbox plan and its project root (EKOS RFC 0290): `out` becomes a project root for
    /// `run.py`, the root's entries linked into it, the plan's inputs generated, and
    /// `out/plan.json` the plan rewritten for that root. Replaces `like`.
    pub plan: Option<PathBuf>,
    pub root: Option<PathBuf>,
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
    match (&o.plan, &o.root) {
        (Some(plan), Some(root)) => gen_root(ctx, o, plan, root),
        (None, None) => gen_files(ctx, o),
        _ => anyhow::bail!("--plan and --root go together"),
    }
}

/// `gen-inputs --plan --root` (EKOS RFC 0290): what `gen-inputs.sh` did, once, in Rust.
fn gen_root(
    ctx: &CommandContext<'_>,
    o: &GenInputsOptions,
    plan_path: &Path,
    root: &Path,
) -> anyhow::Result<()> {
    if o.out.exists() {
        anyhow::bail!("{} exists: give a new directory", o.out.display());
    }
    let plan: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(plan_path)?)
        .map_err(|e| anyhow::anyhow!("{}: {e}", plan_path.display()))?;
    let like = o.out.with_extension("like");
    if like.exists() {
        anyhow::bail!("{} exists: remove it or give another --out", like.display());
    }
    std::fs::create_dir_all(&o.out)?;
    std::fs::create_dir_all(&like)?;
    let inputs = plan_inputs(&plan);
    let mut entries: Vec<PathBuf> = std::fs::read_dir(root)?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for entry in &entries {
        let name = entry.file_name().unwrap_or_default();
        let to = if inputs.contains(name.to_string_lossy().as_ref()) {
            like.join(name)
        } else {
            o.out.join(name)
        };
        link(entry, &to)?;
    }
    let mut generated = run_one(&plan);
    let result = gen_files(
        ctx,
        &GenInputsOptions {
            project: o.project.clone(),
            like: Some(like.clone()),
            catalog: o.catalog.clone(),
            create_in: o
                .create_in
                .clone()
                .or_else(|| plan["create_in"].as_str().map(str::to_string)),
            plan: None,
            root: None,
            out: o.out.clone(),
            max_rows: o.max_rows,
            locale: o.locale.clone(),
            json: o.json,
        },
    );
    // Only links: removing them leaves what they point to.
    std::fs::remove_dir_all(&like)?;
    result?;
    let plan_dir = plan_path.parent().unwrap_or(Path::new("."));
    finish_plan(&mut generated, &o.out, plan_dir)?;
    std::fs::write(
        o.out.join("plan.json"),
        serde_json::to_string_pretty(&generated)? + "\n",
    )?;
    if !o.json {
        println!(
            "project root: {} (plan: {}); next: run.py {} {} <run-dir>",
            o.out.display(),
            o.out.join("plan.json").display(),
            o.out.display(),
            o.out.join("plan.json").display()
        );
    }
    Ok(())
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> anyhow::Result<()> {
    std::os::unix::fs::symlink(from, to)
        .map_err(|e| anyhow::anyhow!("cannot link {}: {e}", to.display()))
}

#[cfg(not(unix))]
fn link(_: &Path, _: &Path) -> anyhow::Result<()> {
    anyhow::bail!(
        "gen-inputs --root links the project's files: it needs Unix (the sandbox runs on Linux)"
    )
}

/// The root entries a plan's inputs come from: the first component of each `inputs[].from`.
fn plan_inputs(plan: &serde_json::Value) -> std::collections::BTreeSet<String> {
    plan["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["from"].as_str())
        .filter_map(|f| Path::new(f).components().next())
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect()
}

/// The plan for a generated root: run 1 only (run 2's edits name lines of the original files),
/// marked `"data": "generated"`.
fn run_one(plan: &serde_json::Value) -> serde_json::Value {
    let mut one = plan.clone();
    let first = plan["runs"]
        .as_array()
        .and_then(|r| r.first().cloned())
        .unwrap_or_else(|| json!({"name": "r1"}));
    one["runs"] = json!([first]);
    one["data"] = json!("generated");
    one["data_why"] = json!(
        "inputs written by `lakehouse talend gen-inputs` from the jobs' IR (EKOS RFC 0281); run 1 only"
    );
    one
}

/// Each database of a generated root's plan: `@plan/` scripts copied beside it, the generated
/// `create.sql` before the database's own scripts (which may seed what it creates), `load` set
/// when rows were written for it.
fn finish_plan(plan: &mut serde_json::Value, out: &Path, plan_dir: &Path) -> anyhow::Result<()> {
    // `get_mut`, not indexing: `plan["databases"]` would add a null to a plan without one.
    let Some(dbs) = plan
        .get_mut("databases")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return Ok(());
    };
    for d in dbs {
        let name = d["name"].as_str().unwrap_or_default().to_string();
        if let Some(sql) = d["sql"].as_array_mut() {
            for f in sql.iter_mut() {
                let Some(rest) = f.as_str().and_then(|t| t.strip_prefix("@plan/")) else {
                    continue;
                };
                let rest = rest.to_string();
                std::fs::create_dir_all(out.join("ekos-plan"))?;
                std::fs::copy(plan_dir.join(&rest), out.join("ekos-plan").join(&rest))
                    .map_err(|e| anyhow::anyhow!("@plan/{rest}: {e}"))?;
                *f = json!(format!("ekos-plan/{rest}"));
            }
        }
        let here = out.join("tables").join(&name);
        if !here.is_dir() {
            continue;
        }
        if here.join("create.sql").is_file() {
            let mut sql = vec![json!(format!("tables/{name}/create.sql"))];
            sql.extend(d["sql"].as_array().cloned().unwrap_or_default());
            d["sql"] = json!(sql);
        }
        d["load"] = json!(format!("tables/{name}"));
    }
    Ok(())
}

fn gen_files(ctx: &CommandContext<'_>, o: &GenInputsOptions) -> anyhow::Result<()> {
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
    let catalog = match &o.catalog {
        Some(path) => Some(SandboxCatalog::read(path)?),
        None => None,
    };
    let not_null = not_null_columns(&project, &irs);
    let data = v::generate::generate(
        &irs,
        &v::generate::GenOptions {
            max_rows: o.max_rows,
            date_only: v::date_only_columns(&specs),
            types: catalog
                .as_ref()
                .map(SandboxCatalog::types)
                .unwrap_or_default(),
            not_null: not_null.clone(),
        },
    );
    let tables = match &catalog {
        Some(c) => write_tables(&irs, &data, c, o)?,
        None => json!([]),
    };
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<PathBuf> = o.like.iter().cloned().collect();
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
        let rel = f.strip_prefix(o.like.as_deref().unwrap_or(Path::new("")))?;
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
        // The generator's columns in the file's order; `ekos_file` is the reader's.
        let order: Vec<usize> = spec
            .columns
            .iter()
            .filter(|(n, _)| n != ekos_lakehouse_etl_rel::LANDED_FILE)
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
        "tables": tables,
        "not_null": not_null.iter().map(|(s, c)| format!("{s}.{c}")).collect::<Vec<_>>(),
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

/// The sandbox's databases as `run.py --catalog` wrote them: per database, each relation
/// (`schema.table`, lower case) with its columns' PostgreSQL types.
struct SandboxCatalog {
    databases: BTreeMap<String, BTreeMap<String, Vec<(String, String)>>>,
}

impl SandboxCatalog {
    fn read(path: &Path) -> anyhow::Result<Self> {
        let doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let databases = serde_json::from_value(doc["databases"].clone())
            .map_err(|e| anyhow::anyhow!("{}: no `databases` ({e})", path.display()))?;
        Ok(Self { databases })
    }

    /// Column names some catalog relation declares `uuid` (oVirt: every id the history tables
    /// copy from the engine).
    fn uuid_columns(&self) -> std::collections::BTreeSet<String> {
        self.databases
            .values()
            .flat_map(|rels| rels.values())
            .flatten()
            .filter(|(_, ty)| ty == "uuid")
            .map(|(c, _)| c.to_lowercase())
            .collect()
    }

    /// The database holding `key`, when one does.
    fn database_of(&self, key: &str) -> Option<&str> {
        self.databases
            .iter()
            .find(|(_, rels)| rels.contains_key(key))
            .map(|(db, _)| db.as_str())
    }

    /// The column types the generator takes over the IR's guesses (a table named without a
    /// schema is PostgreSQL's `public` one).
    fn types(
        &self,
    ) -> Vec<(
        ekos_lakehouse_etl_verify::generate::SourceId,
        String,
        ekos_lakehouse_etl_expr::KType,
    )> {
        use ekos_lakehouse_etl_verify::generate::SourceId;
        let mut out = Vec::new();
        for rels in self.databases.values() {
            for (rel, cols) in rels {
                let Some((schema, table)) = rel.split_once('.') else {
                    continue;
                };
                for (col, pg) in cols {
                    let ty = crate::pentaho_verify::ktype_of_pg(pg);
                    if schema == "public" {
                        out.push((
                            SourceId {
                                schema: None,
                                table: table.to_string(),
                            },
                            col.clone(),
                            ty,
                        ));
                    }
                    out.push((
                        SourceId {
                            schema: Some(schema.to_string()),
                            table: table.to_string(),
                        },
                        col.clone(),
                        ty,
                    ));
                }
            }
        }
        out
    }
}

/// The columns a query reads, per table (`schema.table`, lower case; `public` when it names no
/// schema), and the column names it could not place: in a query over one table every unqualified
/// column is that table's; a qualified one is its alias's table's; an unqualified one in a join is
/// only listed. Output aliases (`… AS x`, read again by `ORDER BY x`) are not columns.
pub fn columns_read(
    sql: &str,
) -> (
    BTreeMap<String, std::collections::BTreeSet<String>>,
    Vec<String>,
) {
    columns_read_in(sql, &sqlparser::dialect::PostgreSqlDialect {})
}

/// [`columns_read`] in another SQL dialect (EKOS RFC 0288: MySQL's backticks).
pub fn columns_read_in(
    sql: &str,
    dialect: &dyn sqlparser::dialect::Dialect,
) -> (
    BTreeMap<String, std::collections::BTreeSet<String>>,
    Vec<String>,
) {
    use sqlparser::ast::{Expr, SelectItem, TableFactor, Visit, Visitor};
    use std::ops::ControlFlow;
    #[derive(Default)]
    struct Walk {
        tables: Vec<(String, Option<String>)>,
        idents: Vec<Vec<String>>,
        aliases: std::collections::BTreeSet<String>,
    }
    impl Visitor for Walk {
        type Break = ();
        fn pre_visit_table_factor(&mut self, t: &TableFactor) -> ControlFlow<()> {
            if let TableFactor::Table { name, alias, .. } = t {
                let parts: Vec<String> = name.0.iter().map(|i| i.value.to_lowercase()).collect();
                let key = match parts.as_slice() {
                    [t] => format!("public.{t}"),
                    [.., s, t] => format!("{s}.{t}"),
                    [] => return ControlFlow::Continue(()),
                };
                self.tables
                    .push((key, alias.as_ref().map(|a| a.name.value.to_lowercase())));
            }
            ControlFlow::Continue(())
        }
        fn pre_visit_expr(&mut self, e: &Expr) -> ControlFlow<()> {
            match e {
                Expr::Identifier(i) => self.idents.push(vec![i.value.to_lowercase()]),
                Expr::CompoundIdentifier(parts) => self
                    .idents
                    .push(parts.iter().map(|i| i.value.to_lowercase()).collect()),
                _ => {}
            }
            ControlFlow::Continue(())
        }
        fn pre_visit_query(&mut self, q: &sqlparser::ast::Query) -> ControlFlow<()> {
            if let sqlparser::ast::SetExpr::Select(s) = q.body.as_ref() {
                for item in &s.projection {
                    if let SelectItem::ExprWithAlias { alias, .. } = item {
                        self.aliases.insert(alias.value.to_lowercase());
                    }
                }
            }
            ControlFlow::Continue(())
        }
    }
    let Ok(stmts) = sqlparser::parser::Parser::parse_sql(dialect, sql) else {
        return (BTreeMap::new(), Vec::new());
    };
    let mut w = Walk::default();
    let _ = stmts.visit(&mut w);
    let mut out: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
    let mut unplaced = Vec::new();
    let distinct: std::collections::BTreeSet<&String> = w.tables.iter().map(|(t, _)| t).collect();
    for id in &w.idents {
        match id.as_slice() {
            [col] if w.aliases.contains(col) => {}
            [col] if distinct.len() == 1 => {
                out.entry((*distinct.iter().next().expect("one")).clone())
                    .or_default()
                    .insert(col.clone());
            }
            [col] => unplaced.push(col.clone()),
            [.., q, col] => {
                let hit = w.tables.iter().find(|(t, a)| {
                    a.as_deref() == Some(q.as_str()) || t.rsplit('.').next() == Some(q.as_str())
                });
                match hit {
                    Some((t, _)) => {
                        out.entry(t.clone()).or_default().insert(col.clone());
                    }
                    None => unplaced.push(id.join(".")),
                }
            }
            [] => {}
        }
    }
    for t in distinct {
        out.entry(t.clone()).or_default();
    }
    (out, unplaced)
}

/// The database columns each SQL input's own Talend schema declares not nullable, or that its job
/// copies into a non-nullable Java primitive (EKOS RFC 0284): the generator gives them no null.
/// File inputs keep every trap: a file can hold an empty field.
fn not_null_columns(
    project: &Project,
    irs: &[ekos_lakehouse_etl_rel::Ir],
) -> Vec<(ekos_lakehouse_etl_verify::generate::SourceId, String)> {
    use ekos_lakehouse_etl_rel::{Op, SourceQuery};
    let mut out = Vec::new();
    for ir in irs {
        let Some(job) = project
            .jobs
            .iter()
            // An IR is named by its job's path (`talend-rel`).
            .find(|j| j.latest && j.path == ir.transformation)
        else {
            continue;
        };
        let expanded = project.expand(job).job;
        for n in &ir.nodes {
            let Op::Source {
                query: SourceQuery::Sql { tables, .. },
            } = &n.op
            else {
                continue;
            };
            let [t] = tables.as_slice() else { continue };
            if t.schema.as_deref() == Some("files") {
                continue;
            }
            let Some(c) = expanded.components.iter().find(|c| c.unique_name == n.step) else {
                continue;
            };
            // A column of the job copied, under its name, into a non-nullable Java primitive
            // (`id_Short` …): unboxing a null there kills the job (oVirt's ConfigurationSync,
            // `storage_domain_type`), so the source cannot have held one.
            let primitive_not_null = |name: &str| {
                expanded
                    .components
                    .iter()
                    .flat_map(|c| c.schemas.iter())
                    .flat_map(|s| &s.columns)
                    .any(|k| {
                        !k.nullable
                            && k.name == name
                            && matches!(
                                k.talend_type.as_deref(),
                                Some(
                                    "id_Short"
                                        | "id_Integer"
                                        | "id_Long"
                                        | "id_Byte"
                                        | "id_Boolean"
                                        | "id_Double"
                                        | "id_Float"
                                        | "id_Character"
                                )
                            )
                    })
            };
            for col in c
                .schemas
                .iter()
                .flat_map(|s| &s.columns)
                .filter(|k| !k.nullable || primitive_not_null(&k.name))
            {
                let sid = ekos_lakehouse_etl_verify::generate::SourceId {
                    schema: t.schema.clone(),
                    table: t.table.clone(),
                };
                if !out.contains(&(sid.clone(), col.name.clone())) {
                    out.push((sid, col.name.clone()));
                }
            }
        }
    }
    out
}

/// A column's type from one more query or sink: a known type wins over text (a query that only
/// filters on `var_datetime` says nothing of its type; the sink that writes it does).
pub(crate) fn keep_typed(
    cols: &mut BTreeMap<String, ekos_lakehouse_etl_expr::KType>,
    name: String,
    ty: ekos_lakehouse_etl_expr::KType,
) {
    use ekos_lakehouse_etl_expr::KType;
    let slot = cols.entry(name).or_insert(ty);
    if matches!(*slot, KType::String | KType::Unknown) {
        *slot = ty;
    }
}

/// A created column's type: `uuid` when a catalog relation declares a column of that name so,
/// else the generated type's.
fn column_type(
    name: &str,
    ty: ekos_lakehouse_etl_expr::KType,
    uuids: &std::collections::BTreeSet<String>,
) -> &'static str {
    if uuids.contains(&name.to_lowercase()) {
        "uuid"
    } else {
        pg_type_of(ty)
    }
}

/// A UUID-shaped text derived from a generated value (its SHA-256, version-4 layout).
fn uuid_of(v: &str) -> String {
    let h = sha256(v);
    format!(
        "{}-{}-4{}-8{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

/// A generated column's PostgreSQL type, for a relation the sandbox creates.
fn pg_type_of(t: ekos_lakehouse_etl_expr::KType) -> &'static str {
    use ekos_lakehouse_etl_expr::KType;
    match t {
        KType::Integer => "bigint",
        KType::Number => "double precision",
        KType::BigNumber => "numeric(38,10)",
        KType::Timestamp => "timestamp",
        KType::Date => "date",
        KType::Boolean => "boolean",
        _ => "text",
    }
}

/// `gen-inputs --catalog` (EKOS RFC 0284): rows for every table the jobs read and do not write,
/// as `<out>/tables/<database>/<schema>.<table>.csv`; a relation no catalog database holds goes to
/// `--create-in`, whose `create.sql` creates it with the generated columns.
fn write_tables(
    irs: &[ekos_lakehouse_etl_rel::Ir],
    data: &ekos_lakehouse_etl_verify::generate::Dataset,
    catalog: &SandboxCatalog,
    o: &GenInputsOptions,
) -> anyhow::Result<serde_json::Value> {
    use ekos_lakehouse_etl_dbt::synth::key;
    use ekos_lakehouse_etl_rel::Op;
    let written: std::collections::BTreeSet<(String, String)> = irs
        .iter()
        .flat_map(|ir| ir.nodes.iter())
        .filter_map(|n| match &n.op {
            Op::Sink { sink } => Some(key(sink.target.schema.as_deref(), &sink.target.table)),
            _ => None,
        })
        .collect();
    // Every table a source query names, with the columns it reads and the IR's types for them.
    let mut read: BTreeMap<String, BTreeMap<String, ekos_lakehouse_etl_expr::KType>> =
        BTreeMap::new();
    let mut unplaced: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for n in irs.iter().flat_map(|ir| ir.nodes.iter()) {
        if let Op::Source {
            query: ekos_lakehouse_etl_rel::SourceQuery::Sql { text, .. },
        } = &n.op
        {
            let (cols, lost) = columns_read(text);
            unplaced.extend(lost);
            for (t, cs) in cols {
                let entry = read.entry(t).or_default();
                for c in cs {
                    let ty = n
                        .schema
                        .iter()
                        .find(|f| f.name.eq_ignore_ascii_case(&c))
                        .map_or(ekos_lakehouse_etl_expr::KType::String, |f| f.ty);
                    keep_typed(entry, c, ty);
                }
            }
        }
    }
    // A table a job writes, with the columns its sink writes: created when no database holds it
    // (oVirt's engine-side `audit_log` and `dwh_history_timekeeping`), never given rows.
    for n in irs.iter().flat_map(|ir| ir.nodes.iter()) {
        if let Op::Sink { sink } = &n.op {
            let k = key(sink.target.schema.as_deref(), &sink.target.table);
            let entry = read.entry(format!("{}.{}", k.0, k.1)).or_default();
            for f in &n.schema {
                keep_typed(entry, f.name.to_lowercase(), f.ty);
            }
        }
    }
    let uuids = catalog.uuid_columns();
    let mut out = Vec::new();
    let mut create: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let generated: std::collections::BTreeSet<String> = data
        .sources
        .iter()
        .filter(|s| s.source.schema.as_deref() != Some("files"))
        .map(|s| {
            let k = key(s.source.schema.as_deref(), &s.source.table);
            format!("{}.{}", k.0, k.1)
        })
        .collect();
    // A table some query reads that the generator has no rows for: created empty when no
    // sandbox database holds it, so the job's query runs.
    for (name, cols) in &read {
        let (schema, table) = name.split_once('.').expect("schema.table");
        let is_written = written.contains(&(schema.to_string(), table.to_string()));
        if (generated.contains(name) && !is_written) || catalog.database_of(name).is_some() {
            continue;
        }
        let Some(db) = o.create_in.clone() else {
            out.push(json!({"table": name, "written": false, "why": "no sandbox database holds it and no --create-in names one"}));
            continue;
        };
        let defs: Vec<String> = cols
            .iter()
            .map(|(c, ty)| format!("\"{c}\" {}", column_type(c, *ty, &uuids)))
            .collect();
        create.entry(db.clone()).or_default().push(format!(
            "CREATE SCHEMA IF NOT EXISTS \"{schema}\";\nCREATE TABLE \"{schema}\".\"{table}\" ({});",
            defs.join(", ")
        ));
        let why = if is_written {
            "a job writes it and no setup script defines it: created empty"
        } else {
            "read by a query, no generated rows: created empty"
        };
        out.push(json!({"table": name, "database": db, "rows": 0, "written": true, "why": why}));
    }
    for s in data
        .sources
        .iter()
        .filter(|s| s.source.schema.as_deref() != Some("files"))
    {
        let k = key(s.source.schema.as_deref(), &s.source.table);
        let name = format!("{}.{}", k.0, k.1);
        if written.contains(&k) {
            out.push(json!({"table": name, "written": false, "why": "a job writes this table: it is not a source, and rows loaded into it would change the run"}));
            continue;
        }
        let db = match catalog.database_of(&name) {
            Some(db) => db.to_string(),
            None => {
                let Some(db) = o.create_in.clone() else {
                    out.push(json!({"table": name, "written": false, "why": "no sandbox database holds it and no --create-in names one"}));
                    continue;
                };
                let mut cols: Vec<String> = s
                    .columns
                    .iter()
                    .map(|c| format!("\"{}\" {}", c.name, column_type(&c.name, c.ty, &uuids)))
                    .collect();
                // Columns the queries read and the generator did not fill (a column inside an
                // expression, `cast(cluster_id as char(36))`), so every query runs.
                for (c, ty) in read.get(&name).into_iter().flatten() {
                    if !s.columns.iter().any(|g| g.name.eq_ignore_ascii_case(c)) {
                        cols.push(format!("\"{c}\" {}", column_type(c, *ty, &uuids)));
                    }
                }
                create.entry(db.clone()).or_default().push(format!(
                    "CREATE SCHEMA IF NOT EXISTS \"{}\";\nCREATE TABLE \"{}\".\"{}\" ({});",
                    k.0,
                    k.0,
                    k.1,
                    cols.join(", ")
                ));
                db
            }
        };
        let dir = o.out.join("tables").join(&db);
        std::fs::create_dir_all(&dir)?;
        let header: Vec<String> = s.columns.iter().map(|c| c.name.clone()).collect();
        // A column created `uuid` takes a UUID derived from each generated value: equal values
        // stay equal, distinct ones distinct, so keys and joins hold.
        let created = catalog.database_of(&name).is_none();
        let rows: Vec<Vec<Option<String>>> = s
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .zip(&s.columns)
                    .map(|(v, c)| match v {
                        Some(v) if created && uuids.contains(&c.name.to_lowercase()) => {
                            Some(uuid_of(v))
                        }
                        other => other.clone(),
                    })
                    .collect()
            })
            .collect();
        std::fs::write(
            dir.join(format!("{name}.csv")),
            ekos_lakehouse_etl_verify::write_pg_csv(&header, &rows),
        )?;
        out.push(json!({"table": name, "database": db, "rows": s.rows.len(), "written": true}));
    }
    for (db, stmts) in create {
        let dir = o.out.join("tables").join(&db);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("create.sql"),
            "-- EKOS RFC 0284: relations the jobs read that no sandbox database defines, with the generated columns.\n"
                .to_string()
                + &stmts.join("\n")
                + "\n",
        )?;
    }
    Ok(json!({"tables": out, "unplaced_columns": unplaced}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_root_plan_keeps_run_one_and_says_generated() {
        let plan = json!({"runs": [{"name": "r1"}, {"name": "r2", "edits": []}], "data": null});
        let one = run_one(&plan);
        assert_eq!(one["runs"], json!([{"name": "r1"}]));
        assert_eq!(one["data"], "generated");
        assert!(one["data_why"].as_str().unwrap().contains("run 1 only"));
        assert_eq!(run_one(&json!({}))["runs"], json!([{"name": "r1"}]));
    }

    #[test]
    fn the_inputs_are_the_first_component_of_each_from() {
        let plan = json!({"inputs": [{"from": "in/a.csv", "to": "x"}, {"from": "in/b.csv"}, {"from": "data"}]});
        let got: Vec<String> = plan_inputs(&plan).into_iter().collect();
        assert_eq!(got, vec!["data".to_string(), "in".to_string()]);
    }

    #[test]
    fn finishing_a_plan_copies_plan_scripts_and_puts_create_first() {
        let tmp = tempfile::tempdir().unwrap();
        let (out, plan_dir) = (tmp.path().join("out"), tmp.path().join("plan"));
        std::fs::create_dir_all(out.join("tables/engine")).unwrap();
        std::fs::create_dir_all(out.join("tables/history")).unwrap();
        std::fs::create_dir_all(&plan_dir).unwrap();
        std::fs::write(out.join("tables/engine/create.sql"), "--").unwrap();
        std::fs::write(plan_dir.join("seed.sql"), "INSERT 1").unwrap();
        let mut plan = json!({"databases": [
            {"name": "engine", "sql": ["@plan/seed.sql"]},
            {"name": "history", "sql": ["a.sql"]},
            {"name": "empty", "sql": ["@plan/seed.sql"]},
        ]});
        finish_plan(&mut plan, &out, &plan_dir).unwrap();
        let d = &plan["databases"];
        assert_eq!(
            d[0]["sql"],
            json!(["tables/engine/create.sql", "ekos-plan/seed.sql"])
        );
        assert_eq!(d[0]["load"], "tables/engine");
        // Rows but nothing created: its own scripts only.
        assert_eq!(d[1]["sql"], json!(["a.sql"]));
        assert_eq!(d[1]["load"], "tables/history");
        // No rows: the script is still copied, nothing is loaded.
        assert_eq!(d[2]["sql"], json!(["ekos-plan/seed.sql"]));
        assert!(d[2].get("load").is_none());
        assert_eq!(
            std::fs::read_to_string(out.join("ekos-plan/seed.sql")).unwrap(),
            "INSERT 1"
        );
        // A plan with one database (fixture B) gains no `databases` key.
        let mut single = json!({"database": "vente_db", "sql": ["a.sql"]});
        finish_plan(&mut single, &out, &plan_dir).unwrap();
        assert_eq!(single, json!({"database": "vente_db", "sql": ["a.sql"]}));
    }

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
