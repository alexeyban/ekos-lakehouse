//! `dbt build`: models, snapshots and tests in the order of what they read. A failure stops what depends
//! on it and nothing else.

use crate::jinja::{self, Scope};
use crate::materialize::{self, Built};
use crate::project::{Project, Severity, Test, TestKind};
use crate::tests_sql::statements;
use anyhow::{Context, Result, bail, ensure};
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::text;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Clone)]
pub struct Options {
    /// `name`, `+name` (and all it reads), `name+` (and all that reads it). All when empty.
    pub select: Vec<String>,
    pub full_refresh: bool,
    pub threads: usize,
    pub tests: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            select: vec![],
            full_refresh: false,
            threads: 4,
            tests: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Success,
    Error,
    Skipped,
    Pass,
    Fail,
    Warn,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Success => "success",
            Status::Error => "error",
            Status::Skipped => "skipped",
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Warn => "warn",
        }
    }
    fn stops(self) -> bool {
        matches!(self, Status::Error | Status::Skipped | Status::Fail)
    }
}

/// One node or test, as `run_results.json` has it.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub id: String,
    pub status: Status,
    pub seconds: f64,
    pub message: String,
    pub failures: Option<u64>,
    pub built: Option<Built>,
}

#[derive(Debug)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
    pub seconds: f64,
}

impl Report {
    pub fn failed(&self) -> bool {
        self.outcomes.iter().any(|o| o.status.stops())
    }
    pub fn count(&self, s: Status) -> usize {
        self.outcomes.iter().filter(|o| o.status == s).count()
    }
}

/// One thing to run: a node, or the tests that read the same nodes.
#[derive(Debug, Clone)]
enum Job {
    Node(String),
    Tests(Vec<usize>),
}

struct Plan {
    jobs: Vec<Job>,
    /// Each job's jobs that come before it.
    after: Vec<BTreeSet<usize>>,
}

fn chosen(p: &Project, select: &[String]) -> Result<BTreeSet<String>> {
    if select.is_empty() {
        return Ok(p.nodes.keys().cloned().collect());
    }
    let mut out = BTreeSet::new();
    for s in select {
        let (up, name) = s
            .strip_prefix('+')
            .map_or((false, s.as_str()), |n| (true, n));
        let (down, name) = name.strip_suffix('+').map_or((false, name), |n| (true, n));
        let node = p.nodes.values().find(|n| n.name == name);
        let node = node.with_context(|| format!("there is no model `{name}`"))?;
        let mut walk = |next: &dyn Fn(&str) -> Vec<String>| {
            let mut todo = vec![node.id.clone()];
            while let Some(id) = todo.pop() {
                if p.nodes.contains_key(&id) && (id == node.id || !out.contains(&id)) {
                    todo.extend(next(&id).into_iter().filter(|n| *n != node.id));
                    out.insert(id);
                }
            }
        };
        walk(&|_| vec![]);
        if up {
            walk(&|id| p.nodes[id].depends_on.clone());
        }
        if down {
            walk(&|id| {
                let reads = p
                    .nodes
                    .values()
                    .filter(|n| n.depends_on.iter().any(|d| d == id));
                reads.map(|n| n.id.clone()).collect()
            });
        }
    }
    Ok(out)
}

fn plan(p: &Project, o: &Options) -> Result<Plan> {
    let nodes = chosen(p, &o.select)?;
    let mut jobs: Vec<Job> = nodes.iter().cloned().map(Job::Node).collect();
    let at: BTreeMap<String, usize> = nodes.iter().cloned().zip(0..).collect();
    let mut after: Vec<BTreeSet<usize>> = nodes
        .iter()
        .map(|n| {
            p.nodes[n]
                .depends_on
                .iter()
                .filter_map(|d| at.get(d).copied())
                .collect()
        })
        .collect();
    if !o.tests {
        return Ok(Plan { jobs, after });
    }
    // Tests that read the same nodes, the table they are about first, run together.
    let mut groups: BTreeMap<(Option<&str>, BTreeSet<&str>), Vec<usize>> = BTreeMap::new();
    for (i, t) in p.tests.iter().enumerate() {
        let of: BTreeSet<&str> = t.depends_on.iter().map(String::as_str).collect();
        // As dbt: a test runs when one of its nodes was chosen. One of sources alone runs with all.
        let mine = of.iter().any(|d| nodes.contains(*d));
        let sources = of.iter().all(|d| !p.nodes.contains_key(*d));
        if mine || (sources && o.select.is_empty()) {
            groups.entry((t.on.as_deref(), of)).or_default().push(i);
        }
    }
    // All that a node is built from, however far.
    let mut above: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut left: Vec<&str> = p.nodes.keys().map(String::as_str).collect();
    while !left.is_empty() {
        left.retain(|n| {
            let d = &p.nodes[*n].depends_on;
            if d.iter()
                .any(|d| p.nodes.contains_key(d) && !above.contains_key(d.as_str()))
            {
                return true;
            }
            let mut all: BTreeSet<&str> = BTreeSet::new();
            for d in d {
                all.insert(d);
                all.extend(above.get(d.as_str()).into_iter().flatten());
            }
            above.insert(n, all);
            false
        });
    }
    for ((_, of), tests) in groups {
        let j = jobs.len();
        jobs.push(Job::Tests(tests));
        after.push(of.iter().filter_map(|d| at.get(*d).copied()).collect());
        // dbt's rule: a model waits for the tests of what it reads, when it reads all that they do.
        for (n, i) in &at {
            if of.iter().all(|d| above[n.as_str()].contains(d)) {
                after[*i].insert(j);
            }
        }
    }
    Ok(Plan { jobs, after })
}

/// A commit that met another writer: the step runs again from its read (RFC 0308 §4.2).
const TRIES: u32 = 3;

async fn node(engine: &Engine, p: &Project, id: &str, full_refresh: bool) -> Result<Built> {
    let n = &p.nodes[id];
    let mut tries = 1;
    loop {
        let adding = materialize::adds(engine, n, full_refresh).await?;
        let scope = Scope {
            vars: p.vars.clone(),
            refs: Some(p.relations()),
            sources: Some(p.source_relations()),
            this: n.relation(),
            incremental: adding,
            placeholder_env: false,
        };
        let (sql, _) = jinja::render(&n.raw, scope)?;
        match materialize::build(engine, n, &sql, adding).await {
            Err(e) if tries < TRIES && format!("{e:#}").contains("run the step again") => {
                tracing::warn!("{}: {e:#}", n.name);
                tries += 1;
            }
            r => return r,
        }
    }
}

/// How many rows each test of a job found.
async fn check(
    engine: &Engine,
    p: &Project,
    tests: &[(usize, &Test)],
) -> Result<BTreeMap<usize, u64>> {
    let mut out = BTreeMap::new();
    for sql in statements(p, tests)? {
        let df = engine.query(&sql).await?;
        let names: Vec<String> = df
            .schema()
            .fields()
            .iter()
            .map(|f| f.name().clone())
            .collect();
        for r in text::rows(&df.collect().await?)? {
            let r: Vec<u64> = r
                .iter()
                .map(|v| v.as_deref().unwrap_or("0").parse::<u64>())
                .collect::<Result<_, _>>()?;
            if names == ["t", "n"] {
                out.insert(r[0] as usize, r[1]);
            } else {
                for (n, v) in names.iter().zip(r) {
                    out.insert(n.trim_start_matches('t').parse()?, v);
                }
            }
        }
    }
    for (i, t) in tests {
        if let TestKind::Query { raw } = &t.kind {
            let scope = Scope {
                vars: p.vars.clone(),
                refs: Some(p.relations()),
                sources: Some(p.source_relations()),
                ..Default::default()
            };
            let (sql, _) = jinja::render(raw, scope)?;
            let sql = sql.trim().trim_end_matches(';');
            let df = engine
                .query(&format!("SELECT count(*) AS n FROM ({sql}\n) AS q"))
                .await?;
            let n = text::rows(&df.collect().await?)?;
            let n = n.first().and_then(|r| r[0].as_deref()).unwrap_or("0");
            out.insert(*i, n.parse()?);
        }
    }
    Ok(out)
}

async fn run(engine: Arc<Engine>, p: Arc<Project>, job: Job, full_refresh: bool) -> Vec<Outcome> {
    let began = Instant::now();
    match job {
        Job::Node(id) => {
            let r = node(&engine, &p, &id, full_refresh).await;
            let seconds = began.elapsed().as_secs_f64();
            vec![match r {
                Ok(b) => Outcome {
                    id,
                    status: Status::Success,
                    seconds,
                    message: format!("{} {} rows", b.how, b.rows),
                    failures: None,
                    built: Some(b),
                },
                Err(e) => Outcome {
                    id,
                    status: Status::Error,
                    seconds,
                    message: format!("{e:#}"),
                    failures: None,
                    built: None,
                },
            }]
        }
        Job::Tests(of) => {
            let tests: Vec<(usize, &Test)> = of.iter().map(|i| (*i, &p.tests[*i])).collect();
            let mut found: BTreeMap<usize, Result<u64, String>> = BTreeMap::new();
            match check(&engine, &p, &tests).await {
                Ok(all) => found.extend(all.into_iter().map(|(i, n)| (i, Ok(n)))),
                // One of them cannot run: each by itself, so the others still answer.
                Err(_) => {
                    for t in &tests {
                        let r = check(&engine, &p, std::slice::from_ref(t)).await;
                        let r = r.map(|m| m.get(&t.0).copied().unwrap_or(0));
                        found.insert(t.0, r.map_err(|e| format!("{e:#}")));
                    }
                }
            }
            let seconds = began.elapsed().as_secs_f64() / tests.len().max(1) as f64;
            let one = |(i, t): &(usize, &Test)| {
                let r = found
                    .remove(i)
                    .unwrap_or_else(|| Err("it gave no answer".into()));
                let (status, message, failures) = match r {
                    Ok(0) => (Status::Pass, String::new(), Some(0)),
                    Ok(n) => {
                        let (s, w) = match t.severity {
                            Severity::Warn => (Status::Warn, "warn"),
                            Severity::Error => (Status::Fail, "fail"),
                        };
                        let m = format!(
                            "Got {n} result{}, configured to {w} if != 0",
                            if n == 1 { "" } else { "s" }
                        );
                        (s, m, Some(n))
                    }
                    Err(e) => (Status::Error, e, None),
                };
                Outcome {
                    id: t.id.clone(),
                    status,
                    seconds,
                    message,
                    failures,
                    built: None,
                }
            };
            tests.iter().map(one).collect()
        }
    }
}

/// Builds what `o` asks for. `said` hears of each outcome as it comes.
pub async fn build(
    engine: Arc<Engine>,
    p: Arc<Project>,
    o: &Options,
    mut said: impl FnMut(&Outcome),
) -> Result<Report> {
    ensure!(o.threads > 0, "no threads");
    ensure!(
        !p.structure_only,
        "the project was read for its structure only (any profile, no environment): read it with `Project::read` to build"
    );
    let began = Instant::now();
    let Plan { jobs, after } = plan(&p, o)?;
    let turns = Arc::new(Semaphore::new(o.threads));
    let mut waits: Vec<BTreeSet<usize>> = after.clone();
    let mut before: Vec<Vec<usize>> = vec![vec![]; jobs.len()];
    for (j, a) in after.iter().enumerate() {
        for d in a {
            before[*d].push(j);
        }
    }
    let mut out: Vec<Outcome> = vec![];
    let mut stopped = vec![false; jobs.len()];
    let mut running = JoinSet::new();
    let mut ready: Vec<usize> = (0..jobs.len()).filter(|j| waits[*j].is_empty()).collect();
    let mut done = 0;
    loop {
        // What has nothing to wait for starts, or is skipped with what it waited for.
        while let Some(j) = ready.pop() {
            let skip = after[j].iter().any(|d| stopped[*d]);
            let (engine, p, job) = (engine.clone(), p.clone(), jobs[j].clone());
            let (turns, full) = (turns.clone(), o.full_refresh);
            running.spawn(async move {
                if skip {
                    let ids = match &job {
                        Job::Node(id) => vec![id.clone()],
                        Job::Tests(t) => t.iter().map(|i| p.tests[*i].id.clone()).collect(),
                    };
                    let skipped = |id| Outcome {
                        id,
                        status: Status::Skipped,
                        seconds: 0.0,
                        message: "something it reads failed".into(),
                        failures: None,
                        built: None,
                    };
                    return (j, ids.into_iter().map(skipped).collect());
                }
                let _turn = turns.acquire_owned().await;
                (j, run(engine, p, job, full).await)
            });
        }
        let Some(r) = running.join_next().await else {
            break;
        };
        let (j, outcomes) = r?;
        done += 1;
        stopped[j] = outcomes.iter().any(|o| o.status.stops());
        for o in outcomes {
            said(&o);
            out.push(o);
        }
        for d in std::mem::take(&mut before[j]) {
            waits[d].remove(&j);
            if waits[d].is_empty() {
                ready.push(d);
            }
        }
    }
    if done != jobs.len() {
        bail!(
            "{} step(s) never started: they wait for each other",
            jobs.len() - done
        );
    }
    Ok(Report {
        outcomes: out,
        seconds: began.elapsed().as_secs_f64(),
    })
}
