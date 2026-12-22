//! ekos-flow's graph (EKOS RFC 0312 §3): a pure function of the pipeline repository's files at a commit. Nothing
//! here is written by a person or by an orchestrator: assets and edges are read from the files the generators
//! wrote, with the readers they and the native runner use, so the graph cannot disagree with the build.
//!
//! | Asset | Key | From |
//! | --- | --- | --- |
//! | sync | `lakehouse/sync` | always: the first step of a pipeline run |
//! | CDC service | `cdc/<source>` | the plan's `cdc` settings, when a table is in mode `cdc` |
//! | bronze table | `bronze/<schema>__<table>` | `lakehouse.lock.json` |
//! | silver / gold model | its Dagster key (`meta.dagster.asset_key`), else its name | `dbt/`, read by `lake-project` |
//! | DuckDB mart | `gold_duckdb/<model>` | `gold-duckdb/`, read by `lake-project`; one publish step for all |
//! | dashboard | `dashboard/<key>` | `dashboards/<key>.yaml`, read by `gold::dashboard` |
//! | maintenance | `maintain/<schema>__<table>` | every bronze table, on the maintenance schedule |
//! | health | `lakehouse/health` | always: after every asset of the pipeline schedule |
//! | external | `source/<source>.<table>` | a dbt source that is not a table of the plan; not run here |

use anyhow::{Context, Result, bail, ensure};
use ekos_lakehouse_bronze::plan::{Plan, TablePlan};
use ekos_lakehouse_bronze::{LoadMode, iceberg_name};
use flow_core::model::{Kind, StepDef};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};

pub mod diff;
pub mod lineage;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AssetKind {
    Sync,
    CdcService,
    Bronze,
    Silver,
    Gold,
    Mart,
    Dashboard,
    Maintenance,
    Health,
    /// Read by a model and made by nothing in this graph: a file landed by `pentaho land` (EKOS RFC 0279/0291),
    /// a table another project loads.
    External,
}

/// Which trigger runs an asset (RFC 0312 §5): the plan's `bronze-schedule`, its `maintenance-schedule`, or none
/// (a CDC service is supervised, not scheduled, §8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Schedule {
    Pipeline,
    Maintenance,
    Service,
    /// Not run by ekos-flow.
    External,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Asset {
    pub key: String,
    pub kind: AssetKind,
    pub needs: BTreeSet<String>,
    /// The step that materialises it: its own key, except the DuckDB marts, which one publish builds together.
    pub step: String,
    pub schedule: Schedule,
    /// Whether running its step twice is the same as once (RFC 0312 §4.2).
    pub idempotent: bool,
    /// The file it was read from, under the repository.
    pub from: String,
    /// What else the file says that matters to a run: the source table, the load mode, the relation.
    pub detail: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Graph {
    /// The commit it was read at, when read from git.
    pub commit: Option<String>,
    pub pipeline_cron: String,
    pub maintenance_cron: String,
    pub assets: BTreeMap<String, Asset>,
    /// Each dbt source as the projects declare it, `<project>:<source>.<table>`, and the asset it is: a bronze
    /// table for `dbt`, a silver model for `gold-duckdb`, an external input otherwise.
    pub sources: BTreeMap<String, String>,
    /// What was read and not used, with the reason.
    pub notes: Vec<String>,
}

pub const SYNC: &str = "lakehouse/sync";
pub const HEALTH: &str = "lakehouse/health";
pub const PUBLISH: &str = "gold_duckdb/publish";

fn asset(
    key: String,
    kind: AssetKind,
    needs: BTreeSet<String>,
    schedule: Schedule,
    from: &str,
) -> Asset {
    Asset {
        step: key.clone(),
        key,
        kind,
        needs,
        schedule,
        idempotent: true,
        from: from.into(),
        detail: BTreeMap::new(),
    }
}

/// The graph of the pipeline repository at `root` (the directory holding `lakehouse.lock.json`).
pub fn build(root: &Path) -> Result<Graph> {
    let lock = root.join("lakehouse.lock.json");
    let text = std::fs::read_to_string(&lock)
        .with_context(|| format!("{}: not a pipeline repository", root.display()))?;
    let plan: Plan = serde_json::from_str(&text).with_context(|| lock.display().to_string())?;
    let mut g = Graph {
        commit: None,
        pipeline_cron: plan.settings.bronze_schedule.clone(),
        maintenance_cron: plan.settings.maintenance_schedule.clone(),
        assets: BTreeMap::new(),
        sources: BTreeMap::new(),
        notes: Vec::new(),
    };
    let add = |g: &mut Graph, a: Asset| -> Result<()> {
        ensure!(
            !g.assets.contains_key(&a.key),
            "{}: asset {} twice",
            a.from,
            a.key
        );
        g.assets.insert(a.key.clone(), a);
        Ok(())
    };

    add(
        &mut g,
        asset(
            SYNC.into(),
            AssetKind::Sync,
            BTreeSet::new(),
            Schedule::Pipeline,
            "lakehouse.lock.json",
        ),
    )?;
    let cdc_source = plan.settings.cdc.as_ref().map(|c| c.source.clone());
    if plan.tables.iter().any(|t| t.decision.mode == LoadMode::Cdc) {
        let source = cdc_source
            .clone()
            .context("lakehouse.lock.json: tables in mode cdc, and no cdc settings")?;
        let mut a = asset(
            format!("cdc/{source}"),
            AssetKind::CdcService,
            BTreeSet::new(),
            Schedule::Service,
            "lakehouse.lock.json",
        );
        let props = format!("cdc/{source}.properties");
        if root.join(&props).is_file() {
            a.from = props;
        } else {
            g.notes.push(format!(
                "cdc/{source}: no {props}; `lakehouse generate` writes it"
            ));
        }
        let fed = plan
            .tables
            .iter()
            .filter(|t| t.decision.mode == LoadMode::Cdc)
            .count();
        a.detail.insert("tables".into(), fed.to_string());
        add(&mut g, a)?;
    }
    let native = !plan.settings.silver_engine.is_trino();
    for t in &plan.tables {
        let key = bronze_key(t);
        let mut a = asset(
            key.clone(),
            AssetKind::Bronze,
            [SYNC.to_string()].into(),
            Schedule::Pipeline,
            "lakehouse.lock.json",
        );
        a.detail
            .insert("table".into(), format!("{}.{}", t.schema, t.table));
        a.detail.insert("namespace".into(), t.namespace.clone());
        let mode = match &t.decision.mode {
            LoadMode::Full => "full",
            LoadMode::Incremental { .. } => {
                // RFC 0312 §4.2: an incremental load is repeatable only where the step checks its run id first
                // (the native engine); the Trino profile's INSERT has no such check.
                a.idempotent = native;
                "incremental"
            }
            LoadMode::Cdc => {
                a.detail.insert(
                    "fed_by".into(),
                    format!("cdc/{}", cdc_source.as_deref().unwrap_or_default()),
                );
                "cdc"
            }
        };
        a.detail.insert("mode".into(), mode.into());
        add(&mut g, a)?;
        let m = asset(
            maintain_key(t),
            AssetKind::Maintenance,
            [key].into(),
            Schedule::Maintenance,
            &format!("bronze/{}/{}/maintenance.sql", t.schema, t.table),
        );
        add(&mut g, m)?;
    }

    // Silver and gold on dbt: sources are bronze tables of the plan, models their own nodes.
    let mut relations: BTreeMap<String, String> = BTreeMap::new();
    let dbt = root.join("dbt");
    if dbt.join("dbt_project.yml").is_file() {
        let p = lake_project::Project::read_structure(&dbt, Default::default()).context("dbt/")?;
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        for (id, (src, table, relation, _)) in &p.sources {
            let declared = format!("dbt:{src}.{table}");
            match plan
                .tables
                .iter()
                .find(|t| &t.namespace == src && &iceberg_name(&t.table) == table)
            {
                Some(t) => {
                    keys.insert(id.clone(), bronze_key(t));
                    g.sources.insert(declared, bronze_key(t));
                }
                None => {
                    let key = format!("source/{src}.{table}");
                    let mut a = asset(
                        key.clone(),
                        AssetKind::External,
                        BTreeSet::new(),
                        Schedule::External,
                        "dbt/",
                    );
                    a.detail.insert("relation".into(), relation.clone());
                    g.notes.push(format!("{key}: a dbt source that is not a table of the plan; ekos-flow does not make it"));
                    add(&mut g, a)?;
                    g.sources.insert(declared, key.clone());
                    keys.insert(id.clone(), key);
                }
            }
        }
        for (id, n) in &p.nodes {
            keys.insert(id.clone(), dagster_key(n));
        }
        for (id, n) in &p.nodes {
            let gold = n.path.starts_with("models/gold/");
            let kind = if gold {
                AssetKind::Gold
            } else {
                AssetKind::Silver
            };
            let needs = n
                .depends_on
                .iter()
                .map(|d| {
                    keys.get(d)
                        .cloned()
                        .with_context(|| format!("dbt/{}: {d} is not in the project", n.path))
                })
                .collect::<Result<_>>()?;
            let mut a = asset(
                keys[id].clone(),
                kind,
                needs,
                Schedule::Pipeline,
                &format!("dbt/{}", n.path),
            );
            a.detail.insert("relation".into(), n.relation());
            a.detail.insert("node".into(), id.clone());
            a.detail.insert("project".into(), "dbt".into());
            a.detail.insert("model".into(), n.name.clone());
            relations.insert(n.relation().to_lowercase(), a.key.clone());
            add(&mut g, a)?;
        }
    }

    // DuckDB marts: they read silver relations; one publish builds, reconciles and replaces the marts file.
    let duck = root.join("gold-duckdb");
    if duck.join("dbt_project.yml").is_file() {
        let p = lake_project::Project::read_structure(&duck, Default::default())
            .context("gold-duckdb/")?;
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        for (id, (src, table, relation, _)) in &p.sources {
            let key = relations.get(&relation.to_lowercase()).with_context(|| {
                format!("gold-duckdb/: source {src}.{table} ({relation}) is not a model of dbt/")
            })?;
            keys.insert(id.clone(), key.clone());
            g.sources
                .insert(format!("gold-duckdb:{src}.{table}"), key.clone());
        }
        for (id, n) in &p.nodes {
            keys.insert(id.clone(), format!("gold_duckdb/{}", n.name));
        }
        for (id, n) in &p.nodes {
            let needs = n
                .depends_on
                .iter()
                .map(|d| {
                    keys.get(d).cloned().with_context(|| {
                        format!("gold-duckdb/{}: {d} is not in the project", n.path)
                    })
                })
                .collect::<Result<_>>()?;
            let mut a = asset(
                keys[id].clone(),
                AssetKind::Mart,
                needs,
                Schedule::Pipeline,
                &format!("gold-duckdb/{}", n.path),
            );
            a.step = PUBLISH.into();
            a.detail.insert("node".into(), id.clone());
            a.detail.insert("project".into(), "gold-duckdb".into());
            a.detail.insert("model".into(), n.name.clone());
            add(&mut g, a)?;
        }
    }

    // Dashboards: each chart names the mart it reads.
    let dash = root.join(ekos_lakehouse_gold::dashboard::BUNDLE_DIR);
    if dash.is_dir() {
        let mut files: Vec<_> = std::fs::read_dir(&dash)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "yaml"))
            .collect();
        files.sort();
        for f in files {
            let rel = format!(
                "dashboards/{}",
                f.file_name().unwrap_or_default().to_string_lossy()
            );
            let b =
                ekos_lakehouse_gold::dashboard::Bundle::from_yaml(&std::fs::read_to_string(&f)?)
                    .map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
            let mut needs = BTreeSet::new();
            for c in &b.charts {
                match mart_key(&g, &c.mart) {
                    Some(k) => {
                        needs.insert(k);
                    }
                    None => g.notes.push(format!(
                        "{rel}: chart {} reads mart {}, which no model builds",
                        c.key, c.mart
                    )),
                }
            }
            add(
                &mut g,
                asset(
                    format!("dashboard/{}", b.dashboard),
                    AssetKind::Dashboard,
                    needs,
                    Schedule::Pipeline,
                    &rel,
                ),
            )?;
        }
    }

    if root.join("orchestration").is_dir() {
        g.notes.push(
            "orchestration/: partitioned ETL packages (EKOS RFC 0285) are not in this graph".into(),
        );
    }
    let all: BTreeSet<String> = g
        .assets
        .values()
        .filter(|a| a.schedule == Schedule::Pipeline && a.kind != AssetKind::Sync)
        .map(|a| a.key.clone())
        .collect();
    add(
        &mut g,
        asset(
            HEALTH.into(),
            AssetKind::Health,
            all,
            Schedule::Pipeline,
            "lakehouse.lock.json",
        ),
    )?;
    Ok(g)
}

/// The graph of the repository at `root` as it is at `rev`, read from git without touching the working tree.
pub fn at_commit(root: &Path, rev: &str) -> Result<Graph> {
    let git = |args: &[&str]| -> Result<String> {
        let out = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .stderr(Stdio::piped())
            .output()
            .context("git")?;
        ensure!(
            out.status.success(),
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let sha = git(&["rev-parse", "--verify", &format!("{rev}^{{commit}}")])?;
    let prefix = git(&["rev-parse", "--show-prefix"])?;
    // From the top: inside a subdirectory, `git archive` keeps only paths under it, and `<sha>:<prefix>` is empty.
    let top = git(&["rev-parse", "--show-toplevel"])?;
    let tree = if prefix.is_empty() {
        sha.clone()
    } else {
        format!("{sha}:{}", prefix.trim_end_matches('/'))
    };
    let tmp = tempfile::tempdir()?;
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(&top)
        .args(["archive", "--format=tar", &tree])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("git archive")?;
    let tar = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(tmp.path())
        .stdin(archive.stdout.take().context("git archive output")?)
        .status()
        .context("tar")?;
    let a = archive.wait_with_output()?;
    ensure!(
        a.status.success(),
        "git archive {tree}: {}",
        String::from_utf8_lossy(&a.stderr).trim()
    );
    ensure!(tar.success(), "tar could not unpack {tree}");
    let mut g = build(tmp.path()).with_context(|| format!("at {sha}"))?;
    g.commit = Some(sha);
    Ok(g)
}

pub fn bronze_key(t: &TablePlan) -> String {
    format!("bronze/{}", ekos_lakehouse_silver::model_name(t))
}

fn maintain_key(t: &TablePlan) -> String {
    format!("maintain/{}", ekos_lakehouse_silver::model_name(t))
}

/// The key Dagster gives a dbt node: `meta.dagster.asset_key` joined by `/`, else the node's name.
fn dagster_key(n: &lake_project::Node) -> String {
    n.config
        .get("meta")
        .and_then(|m| m.get("dagster"))
        .and_then(|d| d.get("asset_key"))
        .and_then(|k| k.as_array())
        .map(|parts| {
            parts
                .iter()
                .filter_map(|p| p.as_str())
                .collect::<Vec<_>>()
                .join("/")
        })
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| n.name.clone())
}

/// A mart named in a dashboard: the gold model or DuckDB mart called `gold__<mart>` (or the mart's own name).
fn mart_key(g: &Graph, mart: &str) -> Option<String> {
    let names = [format!("gold__{mart}"), mart.to_string()];
    g.assets
        .values()
        .filter(|a| matches!(a.kind, AssetKind::Gold | AssetKind::Mart))
        .find(|a| {
            names
                .iter()
                .any(|n| a.key.rsplit('/').next() == Some(n.as_str()))
        })
        .map(|a| a.key.clone())
}

impl Graph {
    /// The steps of one schedule, in dependency order, as a run is created with them (flow-core). A step that
    /// builds several assets (the DuckDB publish) needs what any of them needs. Commands are the executor's
    /// concern (P5.10) and left empty here.
    pub fn steps(&self, schedule: Schedule) -> Result<Vec<StepDef>> {
        let mut needs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let mut idempotent: BTreeMap<&str, bool> = BTreeMap::new();
        let step_of: BTreeMap<&str, &str> = self
            .assets
            .values()
            .map(|a| (a.key.as_str(), a.step.as_str()))
            .collect();
        for a in self.assets.values().filter(|a| a.schedule == schedule) {
            let n = needs.entry(a.step.as_str()).or_default();
            for u in &a.needs {
                let s = step_of
                    .get(u.as_str())
                    .copied()
                    .with_context(|| format!("{} needs {u}, which is not an asset", a.key))?;
                if s != a.step && self.assets[u].schedule == schedule {
                    n.insert(s);
                }
            }
            let i = idempotent.entry(a.step.as_str()).or_insert(true);
            *i &= a.idempotent;
        }
        // Kahn's algorithm, smallest key first, so the order is the same on every read.
        let mut indeg: BTreeMap<&str, usize> = needs.keys().map(|k| (*k, 0)).collect();
        let mut down: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (k, n) in &needs {
            *indeg.get_mut(k).unwrap() = n.len();
            for u in n {
                down.entry(*u).or_default().push(*k);
            }
        }
        let mut ready: BTreeSet<&str> = indeg
            .iter()
            .filter(|(_, d)| **d == 0)
            .map(|(k, _)| *k)
            .collect();
        let mut out = Vec::with_capacity(needs.len());
        while let Some(k) = ready.pop_first() {
            out.push(StepDef {
                id: k.to_string(),
                kind: if idempotent[k] {
                    Kind::Idempotent
                } else {
                    Kind::NotIdempotent
                },
                needs: needs[k].iter().map(|s| s.to_string()).collect(),
                paused: None,
                command: vec![],
            });
            for d in down.get(k).into_iter().flatten() {
                let e = indeg.get_mut(d).unwrap();
                *e -= 1;
                if *e == 0 {
                    ready.insert(d);
                }
            }
        }
        if out.len() != needs.len() {
            bail!(
                "the graph has a cycle among {} steps",
                needs.len() - out.len()
            );
        }
        Ok(out)
    }
}
