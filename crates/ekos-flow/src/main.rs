//! `ekos-flow`: the scheduler process and its client commands (EKOS RFC 0312 §9). This is the P5.4 core: runs of
//! given steps on a state store, scheduled under a lease, executed as local processes. The graph from the pipeline
//! repository (P5.5), the planner's pools and pauses (P5.6), triggers (P5.7) and the HTTP API (P5.18) build on it.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use flow_core::journal::Journal;
use flow_core::model::{RunState, StepDef, StepState};
use flow_core::scheduler::{Scheduler, Tick, holder_for};
use flow_core::store::{RunRequest, Store, open};
use flow_exec::LocalExecutor;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(
    name = "ekos-flow",
    version,
    about = "Runs lakehouse pipelines as a graph of steps (EKOS RFC 0312)"
)]
struct Cli {
    /// The state store: `sqlite:<path>`, a `.sqlite` / `.db` path, or a `postgres://` URL.
    #[arg(
        long,
        global = true,
        env = "EKOS_FLOW_STATE",
        default_value = "sqlite:.ekos-flow/state.sqlite"
    )]
    state: String,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(clap::Args, Clone)]
struct SchedArgs {
    /// A name for this scheduler; the holder of the lease is this name with the process id and start time.
    #[arg(long, default_value = "ekos-flow")]
    name: String,
    /// Attempts in flight at once.
    #[arg(long, default_value_t = 4)]
    pool: usize,
    /// Lease length in milliseconds: a standby takes over this long after the holder stops renewing.
    #[arg(long, default_value_t = 15_000)]
    ttl_ms: u64,
    /// Pause between ticks with nothing to do, in milliseconds.
    #[arg(long, default_value_t = 200)]
    tick_ms: u64,
    /// Where attempt directories go. Default: beside a SQLite store, else `.ekos-flow/attempts`.
    #[arg(long)]
    attempts: Option<PathBuf>,
    /// The working directory of every step.
    #[arg(long)]
    workdir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Schedule every run in the store, for ever (a standby waits for the lease).
    Serve {
        #[command(flatten)]
        sched: SchedArgs,
    },
    /// Ask for a run of the steps in a JSON file, then schedule until it is finished (or, with another scheduler
    /// serving, watch it finish).
    Run {
        /// `{"steps": [{"id", "kind", "needs", "command", "paused"}...], "max_attempts": 3}`.
        graph: PathBuf,
        /// The run's id; a second request with the same id is ignored.
        #[arg(long)]
        run_id: Option<String>,
        /// Return after submitting.
        #[arg(long)]
        no_wait: bool,
        #[command(flatten)]
        sched: SchedArgs,
    },
    /// The graph the pipeline repository defines, read from its files (at a commit with `--at`).
    Graph {
        #[command(subcommand)]
        diff: Option<GraphCmd>,
        /// The pipeline repository: the directory holding `lakehouse.lock.json`.
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        /// A git revision to read instead of the working tree.
        #[arg(long)]
        at: Option<String>,
        /// Print the steps of a schedule in run order (`pipeline` or `maintenance`) instead of the assets.
        #[arg(long)]
        steps: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Runs and their steps.
    Status {
        run: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum GraphCmd {
    /// What changes in the graph from one revision to another (the second defaults to the working tree).
    Diff {
        from: String,
        to: Option<String>,
        #[arg(long, default_value = ".")]
        repo: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(serde::Deserialize)]
struct GraphFile {
    steps: Vec<StepDef>,
    #[serde(default = "three")]
    max_attempts: u32,
}

fn three() -> u32 {
    3
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Serve { sched } => schedule(&cli.state, &sched, None),
        Cmd::Run {
            graph,
            run_id,
            no_wait,
            sched,
        } => {
            let g: GraphFile = serde_json::from_str(
                &std::fs::read_to_string(&graph).with_context(|| graph.display().to_string())?,
            )
            .with_context(|| format!("{}: not a graph file", graph.display()))?;
            let run = run_id.unwrap_or_else(|| format!("run-{}", now()));
            flow_core::model::validate(&run, &g.steps, g.max_attempts)?;
            let mut store = open_store(&cli.state)?;
            store.submit(&RunRequest {
                run: run.clone(),
                steps: g.steps,
                max_attempts: g.max_attempts,
            })?;
            println!("run {run} requested");
            if no_wait {
                Ok(())
            } else {
                schedule(&cli.state, &sched, Some(&run))
            }
        }
        Cmd::Status { run, json } => status(&cli.state, run.as_deref(), json),
        Cmd::Graph {
            diff:
                Some(GraphCmd::Diff {
                    from,
                    to,
                    repo,
                    json,
                }),
            ..
        } => graph_diff(&repo, &from, to.as_deref(), json),
        Cmd::Graph {
            diff: None,
            repo,
            at,
            steps,
            json,
        } => graph(&repo, at.as_deref(), steps.as_deref(), json),
    }
}

fn open_store(state: &str) -> Result<Box<dyn Store + Send>> {
    if let Some(path) = state
        .strip_prefix("sqlite:")
        .or((!state.contains("://")).then_some(state))
        && let Some(dir) = std::path::Path::new(path).parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    Ok(open(state)?)
}

fn attempts_dir(state: &str, sched: &SchedArgs) -> PathBuf {
    if let Some(a) = &sched.attempts {
        return a.clone();
    }
    match state
        .strip_prefix("sqlite:")
        .or((!state.contains("://")).then_some(state))
    {
        Some(path) => PathBuf::from(format!("{path}.attempts")),
        None => PathBuf::from(".ekos-flow/attempts"),
    }
}

/// The scheduler loop. With `until`, returns when that run is finished, whoever scheduled it.
fn schedule(state: &str, args: &SchedArgs, until: Option<&str>) -> Result<()> {
    let mut journal = Journal::new(open_store(state)?);
    let mut exec = LocalExecutor::new(attempts_dir(state, args))?;
    exec.workdir = args.workdir.clone();
    let sched = Scheduler {
        holder: holder_for(&args.name, now()),
        ttl: args.ttl_ms,
        pool: args.pool,
    };
    let mut leading = false;
    let mut last_report = Instant::now();
    loop {
        let tick = match sched.tick(&mut journal, &mut exec, now()) {
            Ok(t) => t,
            Err(flow_core::journal::JournalError::Store(e)) => {
                eprintln!("{e}; trying again");
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            Err(e) => bail!(e),
        };
        match (&tick, leading) {
            (Tick::NotLeader, true) => {
                eprintln!("{}: lease lost", sched.holder);
                leading = false;
            }
            (Tick::Did { .. } | Tick::Idle, false) => {
                eprintln!("{}: holding the lease", sched.holder);
                leading = true;
            }
            _ => {}
        }
        if let Some(run) = until {
            if !leading {
                journal.catch_up()?;
            }
            if let Some(r) = journal.state().runs.get(run) {
                if let Some(st) = r.finished {
                    println!("run {run}: {}", summary(r));
                    sched.release(&mut journal)?;
                    if st == flow_core::model::RunStatus::Succeeded {
                        return Ok(());
                    } else {
                        std::process::exit(1)
                    }
                }
                if last_report.elapsed() > Duration::from_secs(5) {
                    eprintln!("run {run}: {}", summary(r));
                    last_report = Instant::now();
                }
            }
        }
        if !matches!(tick, Tick::Did { .. }) {
            std::thread::sleep(Duration::from_millis(args.tick_ms));
        }
    }
}

fn summary(r: &RunState) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for s in r.state.values() {
        *counts.entry(s.word()).or_insert(0) += 1;
    }
    let parts: Vec<String> = counts.iter().map(|(w, n)| format!("{n} {w}")).collect();
    match r.finished {
        Some(st) => format!("{st:?} ({})", parts.join(", ")).to_lowercase(),
        None => parts.join(", "),
    }
}

fn status(state: &str, run: Option<&str>, json: bool) -> Result<()> {
    let mut journal = Journal::new(open_store(state)?);
    journal.catch_up()?;
    let runs = &journal.state().runs;
    if let Some(id) = run {
        let r = runs.get(id).with_context(|| format!("no run {id}"))?;
        if json {
            let steps: Vec<_> = r
                .steps
                .iter()
                .map(|d| serde_json::json!({ "step": d.id, "state": r.state[&d.id] }))
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({ "run": id, "finished": r.finished, "steps": steps })
                )?
            );
        } else {
            println!("run {id}: {}", summary(r));
            for d in &r.steps {
                let st = &r.state[&d.id];
                let detail = match st {
                    StepState::Failed(_, m) | StepState::Skipped(m) | StepState::Paused(m) => {
                        format!(" ({m})")
                    }
                    _ => String::new(),
                };
                println!("  {:<12} {}{detail}", st.word(), d.id);
            }
        }
    } else if json {
        let all: Vec<_> = runs.iter().map(|(id, r)| serde_json::json!({ "run": id, "finished": r.finished, "summary": summary(r) })).collect();
        println!("{}", serde_json::to_string_pretty(&all)?);
    } else {
        for (id, r) in runs {
            println!("{id}: {}", summary(r));
        }
    }
    Ok(())
}

fn read_graph(repo: &std::path::Path, at: Option<&str>) -> Result<flow_graph::Graph> {
    match at {
        Some(rev) => flow_graph::at_commit(repo, rev),
        None => flow_graph::build(repo),
    }
}

fn graph(repo: &std::path::Path, at: Option<&str>, steps: Option<&str>, json: bool) -> Result<()> {
    let g = read_graph(repo, at)?;
    if let Some(which) = steps {
        let schedule = match which {
            "pipeline" => flow_graph::Schedule::Pipeline,
            "maintenance" => flow_graph::Schedule::Maintenance,
            other => bail!("--steps {other}: `pipeline` or `maintenance`"),
        };
        let steps = g.steps(schedule)?;
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({ "steps": steps, "max_attempts": 3 })
                )?
            );
        } else {
            for s in &steps {
                println!("{} <- {}", s.id, s.needs.join(", "));
            }
        }
        return Ok(());
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&g)?);
        return Ok(());
    }
    let mut kinds = std::collections::BTreeMap::new();
    for a in g.assets.values() {
        *kinds.entry(format!("{:?}", a.kind)).or_insert(0) += 1;
    }
    let edges: usize = g.assets.values().map(|a| a.needs.len()).sum();
    if let Some(c) = &g.commit {
        println!("at {c}");
    }
    println!(
        "{} assets, {edges} edges; pipeline {}, maintenance {}",
        g.assets.len(),
        g.pipeline_cron,
        g.maintenance_cron
    );
    for (k, n) in kinds {
        println!("  {n:>6} {k}");
    }
    for n in &g.notes {
        println!("note: {n}");
    }
    Ok(())
}

fn graph_diff(repo: &std::path::Path, from: &str, to: Option<&str>, json: bool) -> Result<()> {
    let a = flow_graph::at_commit(repo, from)?;
    let b = read_graph(repo, to)?;
    let d = flow_graph::diff::diff(&a, &b);
    if json {
        println!("{}", serde_json::to_string_pretty(&d)?);
        return Ok(());
    }
    println!(
        "{from} → {}: {} added, {} removed, {} changed",
        to.unwrap_or("working tree"),
        d.added.len(),
        d.removed.len(),
        d.changed.len()
    );
    for k in &d.added {
        println!("  + {k}");
    }
    for k in &d.removed {
        println!("  - {k}");
    }
    for c in &d.changed {
        println!("  ~ {}: {}", c.key, c.what.join("; "));
    }
    Ok(())
}
