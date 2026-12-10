//! `lakehouse talend build-inventory` and `lakehouse talend plan-verify` (EKOS RFC 0284): what a
//! Linux run of a project's jobs can start from, printed for a person; nothing is built or run.
//!
//! The inventory follows `scripts/talend-sandbox/build.py`'s order: a jar the Studio built, classes
//! the build left unpackaged, the Java the Studio generated, else not buildable without the
//! Studio's code generator.

use crate::talend_cmd::{ProjectDir, projects, read_dir};
use ekos::extension::CommandContext;
use ekos_talend::{Job, Param, Project};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// How a job can be built for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildKind {
    /// A jar the Studio built (`poms/jobs/**/target`) or a «Build Job» export.
    BuiltJar(PathBuf),
    /// Classes the build compiled and did not package.
    Classes(PathBuf),
    /// The Java the Studio generated, to compile with `javac`.
    GeneratedJava(PathBuf),
    /// Only `.item` files.
    NotBuildable,
}

impl BuildKind {
    fn label(&self) -> &'static str {
        match self {
            BuildKind::BuiltJar(_) => "built jar",
            BuildKind::Classes(_) => "compiled classes",
            BuildKind::GeneratedJava(_) => "generated Java",
            BuildKind::NotBuildable => "not buildable",
        }
    }

    fn path(&self) -> Option<&Path> {
        match self {
            BuildKind::BuiltJar(p) | BuildKind::Classes(p) | BuildKind::GeneratedJava(p) => Some(p),
            BuildKind::NotBuildable => None,
        }
    }
}

/// Every file under `root`, skipping `.git`.
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name() != ".git" {
                    stack.push(p);
                }
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// `jodscategorie_0.1` or `jodscategorie_0_1` → `jodscategorie`: a Talend version is
/// major.minor, as `build.py` reads it.
fn job_of_dir(name: &str) -> Option<&str> {
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    let (head, minor) = name.rsplit_once(['.', '_'])?;
    let (job, major) = head.rsplit_once('_')?;
    (digits(minor) && digits(major) && !job.is_empty()).then_some(job)
}

fn file_name(p: &Path) -> &str {
    p.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}

/// How each job can be built, from the files under the project's directory and, for generated
/// Java kept elsewhere (oVirt's `etl_export`), under `root`, in the package named after the
/// project's technical label.
pub fn inventory(project: &Project, dir: &Path, root: &Path) -> Vec<(Job, BuildKind)> {
    let files = walk(dir);
    let elsewhere = if root == dir { Vec::new() } else { walk(root) };
    let package = project.technical_label.to_lowercase();
    let mut out = Vec::new();
    for job in project.jobs.iter().filter(|j| j.latest) {
        let low = job.name.to_lowercase();
        let parent_job = |p: &Path, up: usize| {
            let mut a = Some(p);
            for _ in 0..up {
                a = a.and_then(Path::parent);
            }
            a.map(file_name).and_then(job_of_dir) == Some(low.as_str())
        };
        let jar = files.iter().find(|p| {
            let s = p.to_string_lossy();
            let name = file_name(p);
            name.ends_with(".jar")
                && name != "classpath.jar"
                && ((s.contains("/poms/jobs/") && s.contains("/target/") && parent_job(p, 2))
                    || (name.starts_with(&format!("{low}_"))
                        && p.parent()
                            .is_some_and(|d| d.join(format!("{}_run.sh", job.name)).is_file())))
        });
        let classes = || {
            files.iter().find_map(|p| {
                let s = p.to_string_lossy();
                (s.contains("/poms/jobs/") && s.contains("/target/classes/"))
                    .then(|| {
                        let i = s.find("/target/classes/")?;
                        let target = PathBuf::from(&s[..i + "/target/classes".len()]);
                        parent_job(&target, 2).then_some(target)
                    })
                    .flatten()
            })
        };
        let java_name = format!("{}.java", job.name);
        let generated = || {
            files
                .iter()
                .find(|p| {
                    file_name(p) == java_name
                        && p.to_string_lossy().contains("/src/main/java/")
                        && p.ancestors()
                            .filter_map(|a| a.file_name().and_then(|n| n.to_str()))
                            .filter_map(job_of_dir)
                            .any(|j| j == low)
                })
                .or_else(|| {
                    elsewhere.iter().find(|p| {
                        file_name(p) == java_name
                            && p.parent()
                                .and_then(|d| d.file_name())
                                .and_then(|n| n.to_str())
                                .and_then(job_of_dir)
                                == Some(low.as_str())
                            && p.parent()
                                .and_then(Path::parent)
                                .map(file_name)
                                .is_some_and(|pkg| pkg == package)
                    })
                })
                .cloned()
        };
        let kind = if let Some(j) = jar {
            BuildKind::BuiltJar(j.clone())
        } else if let Some(c) = classes() {
            BuildKind::Classes(c)
        } else if let Some(g) = generated() {
            BuildKind::GeneratedJava(g)
        } else {
            BuildKind::NotBuildable
        };
        out.push((job.clone(), kind));
    }
    out.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    out
}

/// The observed directory that holds `dir` (oVirt's generated Java sits beside its project): the
/// root a sandbox plan's paths are relative to.
pub(crate) fn base_of(ctx: &CommandContext<'_>, dir: &Path) -> PathBuf {
    ctx.config
        .observe_bases(ctx.cwd)
        .into_iter()
        .map(|b| b.path)
        .filter(|b| dir.starts_with(b))
        .max_by_key(|b| b.components().count())
        .unwrap_or_else(|| dir.to_path_buf())
}

fn find(ctx: &CommandContext<'_>, name: &str) -> anyhow::Result<ProjectDir> {
    projects(ctx)
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| anyhow::anyhow!("no Talend project `{name}`"))
}

/// `lakehouse talend build-inventory`: per job, how a Linux run would build it.
pub fn build_inventory(ctx: &CommandContext<'_>, name: &str, as_json: bool) -> anyhow::Result<()> {
    let dir = find(ctx, name)?;
    let project = read_dir(&dir.path, &ctx.config.redaction_config());
    let root = base_of(ctx, &dir.path);
    let rows = inventory(&project, &dir.path, &root);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, k) in &rows {
        *counts.entry(k.label()).or_default() += 1;
    }
    if as_json {
        let jobs: Vec<serde_json::Value> = rows
            .iter()
            .map(|(j, k)| {
                json!({
                    "job": j.name,
                    "version": j.version,
                    "kind": k.label(),
                    "from": k.path().map(|p| p.strip_prefix(&root).unwrap_or(p).to_string_lossy().into_owned()),
                })
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string(&json!({"project": name, "counts": counts, "jobs": jobs}))?
        );
    } else {
        for (j, k) in &rows {
            let from = k.path().map_or_else(
                || "only .item files: needs the Studio's code generator".to_string(),
                |p| p.strip_prefix(&root).unwrap_or(p).display().to_string(),
            );
            println!("{:32} {:17} {from}", j.name, k.label());
        }
        let parts: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
        println!("{} jobs: {}", rows.len(), parts.join(", "));
    }
    Ok(())
}

/// Components ordered as their triggers run them: a component no trigger reaches first, then
/// each one after the components it waits for; line order breaks ties.
fn trigger_order(job: &Job) -> Vec<&ekos_talend::Component> {
    let mut depth: BTreeMap<&str, usize> = job
        .components
        .iter()
        .map(|c| (c.unique_name.as_str(), 0))
        .collect();
    for _ in 0..job.components.len() {
        let mut changed = false;
        for t in &job.triggers {
            let d = depth.get(t.from.as_str()).copied().unwrap_or(0) + 1;
            if let Some(x) = depth.get_mut(t.to.as_str())
                && *x < d
            {
                *x = d;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut cs: Vec<&ekos_talend::Component> = job.components.iter().collect();
    cs.sort_by_key(|c| {
        (
            depth.get(c.unique_name.as_str()).copied().unwrap_or(0),
            c.line,
        )
    });
    cs
}

/// A `tRunJob` that a loop (`tInfiniteLoop`, `tLoop`) iterates: the job it calls is one pass of a
/// daemon loop.
fn in_loop(job: &Job, component: &str) -> bool {
    job.links.iter().any(|l| {
        l.kind == ekos_talend::LinkKind::Iterate
            && l.to == component
            && job.components.iter().any(|c| {
                c.unique_name == l.from
                    && matches!(c.component_type.as_str(), "tInfiniteLoop" | "tLoop")
            })
    })
}

/// The jobs a plan runs, in order: each root job's called jobs depth first in the order its
/// triggers run them, its leaves kept (a job that calls none is a data job). A job a loop calls
/// is kept whole, not opened: one run of it is one pass of the loop, which loads its own state
/// and passes it to the jobs it calls (oVirt's `SampleTimeKeepingJob`).
pub fn proposed_jobs(project: &Project) -> (Vec<String>, Vec<String>) {
    let latest: Vec<&Job> = project.jobs.iter().filter(|j| j.latest).collect();
    let by_name: BTreeMap<&str, &Job> = latest.iter().map(|j| (j.name.as_str(), *j)).collect();
    // (child, whether a loop calls it), in the order the caller's triggers run them.
    let children = |j: &Job| -> Vec<(String, bool)> {
        let calls = project.calls(j);
        trigger_order(j)
            .into_iter()
            .filter(|c| c.component_type == "tRunJob")
            .filter_map(|c| calls.iter().find(|k| k.component == c.unique_name))
            .filter(|k| !k.dynamic)
            .map(|k| {
                (
                    k.resolved
                        .as_ref()
                        .map_or(k.child_name.clone(), |r| r.name.clone()),
                    in_loop(j, &k.component),
                )
            })
            .collect()
    };
    let called: BTreeSet<String> = latest
        .iter()
        .flat_map(|j| children(j).into_iter().map(|(n, _)| n))
        .collect();
    let roots: Vec<String> = latest
        .iter()
        .map(|j| j.name.clone())
        .filter(|n| !called.contains(n))
        .collect();
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    fn visit(
        name: &str,
        whole: bool,
        by_name: &BTreeMap<&str, &Job>,
        children: &dyn Fn(&Job) -> Vec<(String, bool)>,
        seen: &mut BTreeSet<String>,
        order: &mut Vec<String>,
    ) {
        if !seen.insert(name.to_string()) {
            return;
        }
        let Some(job) = by_name.get(name) else {
            return;
        };
        let kids = children(job);
        if kids.is_empty() || whole {
            order.push(name.to_string());
            return;
        }
        for (k, looped) in kids {
            visit(&k, looped, by_name, children, seen, order);
        }
    }
    for r in &roots {
        visit(r, false, &by_name, &children, &mut seen, &mut order);
    }
    (order, roots)
}

/// `lakehouse talend plan-verify`: a starting plan for `run.py`, to be edited by a person.
pub fn plan_verify(ctx: &CommandContext<'_>, name: &str, probes: &[String]) -> anyhow::Result<()> {
    let dir = find(ctx, name)?;
    let project = read_dir(&dir.path, &ctx.config.redaction_config());
    let mut plan = proposed_plan(&project);
    if !probes.is_empty() {
        plan["probes"] = probe_entries(&project, probes)?;
        plan["probes_why"] = "EKOS RFC 0286: after each probed job the runner loads the delimited file the probed component writes into the table `probes.<name>`".into();
    }
    println!("{}", serde_json::to_string_pretty(&plan)?);
    Ok(())
}

/// The plan's `probes` (EKOS RFC 0286) for `wanted` (`<job>:<component>`): a `tFileOutputDelimited`
/// (the job's own output: nothing is added to the job), with the file it writes, its separator,
/// whether it writes a header, and its columns with their types.
pub fn probe_entries(project: &Project, wanted: &[String]) -> anyhow::Result<serde_json::Value> {
    let mut out = Vec::new();
    for (i, w) in wanted.iter().enumerate() {
        let Some((job_name, component)) = w.split_once(':') else {
            anyhow::bail!("a probe is `<job>:<component>`, not `{w}`");
        };
        let Some(job) = project.jobs.iter().find(|j| j.latest && j.name == job_name) else {
            anyhow::bail!("no job `{job_name}`");
        };
        let Some(c) = job.component(component) else {
            anyhow::bail!("no component `{component}` in `{job_name}`");
        };
        if c.component_type != "tFileOutputDelimited" {
            anyhow::bail!(
                "`{w}` is a {}: a probe reads the file a tFileOutputDelimited writes",
                c.component_type
            );
        }
        let fold = |k: &str| -> anyhow::Result<String> {
            let raw = c.params.get(k).and_then(Param::text).unwrap_or_default();
            let f = job.fold(raw);
            if !f.complete() {
                anyhow::bail!("`{w}`: {k} is known only at run time");
            }
            Ok(f.text)
        };
        let flag = |k: &str| c.params.get(k).and_then(Param::text) == Some("true");
        if flag("CSV_OPTION") || flag("APPEND") {
            anyhow::bail!("`{w}` writes quoted CSV or appends: not read as a probe yet");
        }
        let schema = c
            .schemas
            .iter()
            .find(|s| s.connector == "FLOW")
            .or_else(|| c.schemas.first())
            .ok_or_else(|| anyhow::anyhow!("`{w}` has no schema"))?;
        let fields: Vec<serde_json::Value> = schema
            .columns
            .iter()
            .map(|col| {
                let ty = ekos_lakehouse_talend_rel::expr::talend_type(col.talend_type.as_deref());
                json!({"name": col.name, "type": format!("{ty:?}")})
            })
            .collect();
        let slug = ekos_lakehouse_etl_dbt::slug(&format!("{job_name}_{component}"));
        let name: String = format!("p{}_{slug}", i + 1).chars().take(48).collect();
        out.push(json!({
            "job": job_name,
            "component": component,
            "name": name,
            "file": fold("FILENAME")?,
            "separator": fold("FIELDSEPARATOR")?,
            "header": flag("INCLUDEHEADER"),
            "fields": fields,
        }));
    }
    Ok(serde_json::Value::Array(out))
}

/// The proposal [`plan_verify`] prints.
pub fn proposed_plan(project: &Project) -> serde_json::Value {
    let (jobs, roots) = proposed_jobs(project);
    let latest: Vec<&Job> = project.jobs.iter().filter(|j| j.latest).collect();
    let text = |c: &ekos_talend::Component, k: &str| {
        c.params
            .get(k)
            .and_then(Param::text)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    // (engine, parameter, value) → the components naming it.
    let mut databases: BTreeMap<(String, String, String), Vec<String>> = BTreeMap::new();
    let mut inputs = BTreeSet::new();
    let mut context: BTreeMap<String, Option<String>> = BTreeMap::new();
    for j in latest.iter().filter(|j| jobs.contains(&j.name)) {
        for c in &j.components {
            if c.component_type.ends_with("Connection") || c.engine.is_some() {
                for k in ["DBNAME", "URL"] {
                    if let Some(v) = text(c, k) {
                        databases
                            .entry((c.engine.clone().unwrap_or_default(), k.to_lowercase(), v))
                            .or_default()
                            .push(format!("{}:{}", j.name, c.unique_name));
                    }
                }
            }
            if c.component_type.starts_with("tFileInput") || c.component_type == "tFileList" {
                for k in ["FILENAME", "DIRECTORY"] {
                    if let Some(v) = text(c, k) {
                        inputs.insert(
                            json!({"job": j.name, "component": c.unique_name, "path": v})
                                .to_string(),
                        );
                    }
                }
            }
        }
        if let Some(g) = j
            .context_groups
            .iter()
            .find(|g| g.name == j.default_context)
        {
            for v in &g.variables {
                let value = if v.secret { None } else { v.value.clone() };
                context.entry(v.name.clone()).or_insert(value);
            }
        }
    }
    let parse = |s: &String| serde_json::from_str::<serde_json::Value>(s).unwrap_or_default();
    // The jobs each entry runs in its own JVM (tRunJob), transitively: `run.py` records them.
    let by_name: BTreeMap<&str, &Job> = latest.iter().map(|j| (j.name.as_str(), *j)).collect();
    let mut calls = serde_json::Map::new();
    for entry in &jobs {
        let mut seen: Vec<String> = Vec::new();
        let mut stack = vec![entry.clone()];
        while let Some(name) = stack.pop() {
            let Some(job) = by_name.get(name.as_str()) else {
                continue;
            };
            for k in project.calls(job).into_iter().filter(|k| !k.dynamic) {
                let child = k.resolved.map_or(k.child_name, |r| r.name);
                if !seen.contains(&child) && &child != entry {
                    seen.push(child.clone());
                    stack.push(child);
                }
            }
        }
        if !seen.is_empty() {
            calls.insert(entry.clone(), json!(seen));
        }
    }
    json!({
        "about": "EKOS RFC 0284: a starting plan proposed by `lakehouse talend plan-verify`; edit it (database, sql, schemas, inputs' `to`) before a run",
        "project": project.label,
        "package": project.technical_label.to_lowercase(),
        "jobs": jobs,
        "order_from": format!("the tRunJob calls of {}, depth first in trigger order; a job nothing calls is a root", roots.join(", ")),
        "calls": calls,
        "databases_named": databases
            .iter()
            .map(|((engine, key, value), from)| json!({"engine": engine, key.as_str(): value, "components": from.len(), "first": from[0]}))
            .collect::<Vec<_>>(),
        "inputs_named": inputs.iter().map(parse).collect::<Vec<_>>(),
        "context_defaults": context,
        "data": null,
        "data_about": "`generated` to run on rows generated from the jobs' IR (EKOS RFC 0281/0290): `migrate run --sandbox` then sets up the databases, generates the inputs and tables, and runs",
        "create_in": null,
        "create_in_about": "with generated data: the database a relation the jobs read and no setup script defines is created in",
        "database": null,
        "sql": [],
        "schemas": [],
        "inputs": [],
        "runs": [{"name": "r1"}],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_directory_names_its_job_without_the_version() {
        assert_eq!(job_of_dir("jodscategorie_0.1"), Some("jodscategorie"));
        assert_eq!(job_of_dir("historyetl_4_5"), Some("historyetl"));
        assert_eq!(
            job_of_dir("jgeneratecalendar_0.2"),
            Some("jgeneratecalendar")
        );
        assert_eq!(job_of_dir("routines"), None);
        assert_eq!(job_of_dir("target"), None);
    }
}
