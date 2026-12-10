//! `lakehouse migrate run | status` (EKOS RFC 0288): one workflow over the migration commands of a
//! Talend project or Pentaho package. Every step's state is derived from what exists — the ledger's
//! facts and the files the steps write — so the workflow keeps no state of its own; `run` resumes
//! at the first step that is not done and stops where a person has to act.

use crate::evidence;
use ekos::extension::CommandContext;
use ekos_kir::KirObject;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Talend question kinds whose answer changes what a model computes (RFC 0288 §2).
pub const BLOCKING_KINDS: [&str; 4] = ["append", "update", "delete", "two-writers"];

pub fn is_blocking(engine: &str, kind: &str) -> bool {
    engine == "talend" && BLOCKING_KINDS.contains(&kind)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Done,
    /// Done enough to go on, with something a person should look at.
    Attention,
    /// Cannot go on until a person acts.
    Waiting,
    Pending,
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub n: u8,
    pub step: &'static str,
    pub state: State,
    pub detail: String,
    /// What a person runs next, when the step waits for one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<String>,
}

fn step(
    n: u8,
    name: &'static str,
    state: State,
    detail: impl Into<String>,
    next: Vec<String>,
) -> Step {
    Step {
        n,
        step: name,
        state,
        detail: detail.into(),
        next,
    }
}

/// What the status needs besides the ledger.
pub struct Situation<'a> {
    pub engine: &'a str,
    pub project: &'a str,
    /// The ledger is compiled (`committed-manifest.json`, written by a successful `ekos commit`).
    pub compiled: bool,
    /// The project or package is under the workspace's sources.
    pub found: bool,
    /// A deployed lakehouse plan (`lakehouse.lock.json`): `translate` can run on its own.
    pub lock: bool,
    /// `<state>/migrate/<package>`.
    pub dir: &'a Path,
}

/// The steps, derived. Pure over the objects and the situation, apart from reading the plan and
/// the pack's manifest in `dir`.
pub fn status(objects: &[KirObject], s: &Situation<'_>) -> Vec<Step> {
    let (e, p) = (s.engine, s.project);
    let mut out = Vec::new();
    if !s.found {
        out.push(step(
            1,
            "scan",
            State::Waiting,
            format!("no {e} project `{p}` under the workspace's sources"),
            vec![format!("ekos-lakehouse lakehouse {e} scan")],
        ));
        return out;
    }
    if !s.compiled {
        out.push(step(
            1,
            "scan",
            State::Pending,
            "the ledger is not compiled yet",
            vec![],
        ));
        return out;
    }
    let pack = evidence::build(
        objects,
        &evidence::Input {
            engine: e,
            project: p,
            brand: "EKOS",
            with_source_text: false,
            dbt_results: None,
        },
    )
    .ok();
    let inv = pack
        .as_ref()
        .map(|d| d["inventory"]["ledger"].clone())
        .unwrap_or(Value::Null);
    out.push(step(
        1,
        "scan",
        State::Done,
        match inv.as_object().filter(|m| !m.is_empty()) {
            Some(m) => m
                .iter()
                .map(|(k, v)| format!("{v} {k}"))
                .collect::<Vec<_>>()
                .join(", "),
            None => "compiled".into(),
        },
        vec![],
    ));
    // 2. Assess.
    let findings = pack
        .as_ref()
        .map_or(0, |d| d["findings"].as_array().map_or(0, Vec::len));
    out.push(step(
        2,
        "assess",
        State::Done,
        if e == "talend" {
            format!(
                "{findings} findings in the legacy jobs (RFC 0265); `ekos talend assess` shows them"
            )
        } else {
            "the translation report is the assessment (RFC 0204)".to_string()
        },
        vec![],
    ));
    let Some(d) = pack else {
        out.push(step(
            3,
            "plan-sources",
            State::Pending,
            "after the translation",
            vec![],
        ));
        out.push(step(
            4,
            "translate",
            if s.lock { State::Pending } else { State::Waiting },
            if s.lock {
                "not translated yet".to_string()
            } else {
                "no deployed lakehouse plan: run `lakehouse generate`, or give `--run` to translate against the sandbox's plan at verify".to_string()
            },
            vec![],
        ));
        out.push(verify_without_run(e, p, s.dir));
        return out;
    };
    let qs: Vec<&Value> = d["questions"].as_array().into_iter().flatten().collect();
    let open = |q: &&Value| q["answer"].is_null();
    // 3. Plan sources.
    let sources: Vec<&&Value> = qs
        .iter()
        .filter(|q| q["kind"] == "source" && open(q))
        .collect();
    out.push(step(
        3,
        "plan-sources",
        if sources.is_empty() { State::Done } else { State::Attention },
        if sources.is_empty() {
            "every connection the models read is bound to a lakehouse source".to_string()
        } else {
            format!("{} connections are not bound to a lakehouse source: add `[[extensions.lakehouse.etl-sources]]` (RFC 0280) or answer", sources.len())
        },
        vec![],
    ));
    // 4. Translate.
    let models: usize = d["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v["models"].as_u64().unwrap_or(0) as usize)
        .sum();
    let enabled: usize = d["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v["enabled"].as_u64().unwrap_or(0) as usize)
        .sum();
    out.push(step(
        4,
        "translate",
        State::Done,
        format!(
            "translation {}: {enabled} of {models} models enabled",
            d["translation"].as_str().unwrap_or_default()
        ),
        vec![],
    ));
    // 5. Draft gaps.
    let gaps = d["mapping"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !c["gap"].is_null())
        .count();
    out.push(step(
        5,
        "draft-gaps",
        State::Skipped,
        format!("{gaps} components are gaps; a model drafts replacements only when asked (`lakehouse {e} translate --allow-metered`, or an Ollama route), and every draft waits for review"),
        vec![],
    ));
    // 6. Review.
    let blocking: Vec<&&Value> = qs
        .iter()
        .filter(|q| open(q) && is_blocking(e, q["kind"].as_str().unwrap_or_default()))
        .collect();
    let open_all = qs.iter().filter(|q| open(q)).count();
    out.push(step(
        6,
        "review",
        if blocking.is_empty() { State::Done } else { State::Attention },
        format!("{open_all} of {} questions open, {} of them blocking (a blocking question stops its job's sign-off)", qs.len(), blocking.len()),
        blocking
            .iter()
            .take(20)
            .map(|q| {
                format!(
                    "ekos-lakehouse lakehouse migration answer {e} {p} '{}:{}' --kind {} --text '…'   # {}",
                    q["job"].as_str().unwrap_or_default(),
                    q["item"].as_str().unwrap_or_default(),
                    q["kind"].as_str().unwrap_or_default(),
                    q["question"].as_str().unwrap_or_default()
                )
            })
            .collect(),
    ));
    // 7. Verify.
    let current: Vec<&Value> = d["proof"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["current"] == true)
        .collect();
    if let Some(r) = current.last() {
        out.push(step(
            7,
            "verify",
            State::Done,
            format!(
                "run {}: {}",
                r["run"].as_str().unwrap_or_default(),
                r["summary"].as_str().unwrap_or_default()
            ),
            vec![],
        ));
    } else {
        out.push(verify_without_run(e, p, s.dir));
    }
    // 8. Evidence.
    let manifest: Option<Value> =
        std::fs::read_to_string(s.dir.join("evidence").join("manifest.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
    let fresh = manifest
        .as_ref()
        .is_some_and(|m| m["facts_sha256"] == d["facts_sha256"]);
    let unsigned: Vec<String> = d["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| {
            v["status"] == "proven"
                && !v["sign_offs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|x| x["valid"] == true)
        })
        .filter_map(|v| v["job"].as_str().map(str::to_string))
        .collect();
    let sm = &d["summary"];
    out.push(step(
        8,
        "evidence",
        if !fresh {
            State::Pending
        } else if unsigned.is_empty() {
            State::Done
        } else {
            State::Attention
        },
        format!(
            "{} of {} jobs proven by execution{}{}",
            sm["proven"],
            sm["jobs"],
            if fresh {
                format!("; pack in {}", s.dir.join("evidence").display())
            } else {
                "; the pack is not written for the current facts".into()
            },
            if unsigned.is_empty() {
                String::new()
            } else {
                format!("; {} proven jobs await a person's sign-off", unsigned.len())
            }
        ),
        unsigned
            .iter()
            .take(20)
            .map(|j| {
                format!("ekos-lakehouse lakehouse migration sign-off {e} {p} '{j}' --role '<role>'")
            })
            .collect(),
    ));
    out
}

/// Step 7 when no run of the current translation exists: the sandbox plan's state.
fn verify_without_run(e: &str, p: &str, dir: &Path) -> Step {
    let plan = dir.join("plan.json");
    let todos = std::fs::read_to_string(&plan).map(|t| todo_paths(&t)).ok();
    let (state, detail, next) = match todos {
        None => (
            State::Pending,
            "no sandbox plan yet: `migrate run` writes one".to_string(),
            vec![],
        ),
        Some(t) if !t.is_empty() => (
            State::Waiting,
            format!(
                "the sandbox plan {} has {} values to fill in: {}",
                plan.display(),
                t.len(),
                t.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
            ),
            vec![format!("edit {}", plan.display())],
        ),
        Some(_) => (
            State::Waiting,
            "no value of the sandbox plan is marked TODO; review it (its `about` says what a person sets), run the sandbox, then `migrate run --run <dir>`".to_string(),
            runner_commands(e, p, &plan),
        ),
    };
    step(7, "verify", state, detail, next)
}

/// The JSON paths of a plan whose value still says `TODO`.
pub fn todo_paths(text: &str) -> Vec<String> {
    fn walk(v: &Value, at: &str, out: &mut Vec<String>) {
        match v {
            Value::String(s) if s.contains("TODO") => out.push(if at.is_empty() {
                "/".into()
            } else {
                at.to_string()
            }),
            // `about` explains the plan; its words are not a value to fill in.
            Value::Object(m) => m
                .iter()
                .filter(|(k, _)| !(at.is_empty() && k.as_str() == "about"))
                .for_each(|(k, v)| walk(v, &format!("{at}/{k}"), out)),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .for_each(|(i, v)| walk(v, &format!("{at}/{i}"), out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    match serde_json::from_str::<Value>(text) {
        Ok(v) => walk(&v, "", &mut out),
        Err(_) => out.push("(the plan is not valid JSON)".into()),
    }
    out
}

fn runner_commands(engine: &str, project: &str, plan: &Path) -> Vec<String> {
    let plan = plan.display();
    if engine == "talend" {
        vec![
            format!("python3 -I scripts/talend-sandbox/run.py <project root> {plan} runs/r-1"),
            format!(
                "ekos-lakehouse lakehouse migrate run talend {project} --run runs/r-1 --trino-url http://127.0.0.1:58110"
            ),
            format!(
                "or, with `\"data\": \"generated\"` in the plan: ekos-lakehouse lakehouse migrate run talend {project} --sandbox <ekos-lakehouse>/scripts --trino-url http://127.0.0.1:58110"
            ),
        ]
    } else {
        vec![
            format!(
                "python3 -I scripts/pentaho-sandbox/run.py <package dir> {plan} <data dir> runs/r-1"
            ),
            format!(
                "ekos-lakehouse lakehouse migrate run pentaho {project} --run runs/r-1 --trino-url http://127.0.0.1:58110"
            ),
        ]
    }
}

// ---------------------------------------------------------------------------------------------
// The command.

pub fn command() -> clap::Command {
    let engine = || {
        clap::Arg::new("engine")
            .value_parser(["talend", "pentaho"])
            .help("talend or pentaho")
    };
    let project = || {
        clap::Arg::new("migrate-project")
            .value_name("PROJECT")
            .help("The Talend project or Pentaho package (see `talend scan` / `pentaho scan`)")
    };
    clap::Command::new("migrate")
        .about("One workflow for a Talend project or Pentaho package: scan, assess, translate, review, verify, evidence (EKOS RFC 0288)")
        .subcommand_required(true)
        .subcommand(
            clap::Command::new("status")
                .about("Where each project stands, step by step, and what a person has to do next; read-only")
                .arg(engine())
                .arg(project())
                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
        )
        .subcommand(
            clap::Command::new("run")
                .about("Run every step that can run, resuming at the first one not done; stops where a person has to act")
                .arg(engine().required(true))
                .arg(project().required(true))
                .arg(clap::Arg::new("run").long("run").value_name("DIR").value_parser(clap::value_parser!(PathBuf)).help("A sandbox run to verify (the runner's output directory)"))
                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").help("A throwaway Trino for verify (with --run)"))
                .arg(clap::Arg::new("locale").long("locale").value_name("TAG").help("Talend: the JVM locale the jobs ran under, passed to verify"))
                .arg(clap::Arg::new("sandbox").long("sandbox").value_name("DIR").value_parser(clap::value_parser!(PathBuf)).conflicts_with("run").help("The ekos-lakehouse scripts directory: start the sandbox runner when the plan has nothing left to fill in (needs Docker and --trino-url)"))
                .arg(clap::Arg::new("data").long("data").value_name("DIR").value_parser(clap::value_parser!(PathBuf)).help("Pentaho: the run's data directory, for a plan whose data is the project's own"))
                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
        )
}

/// The `ekos-lakehouse` arguments that select this project: the same home project or config.
fn selector(ctx: &CommandContext<'_>) -> Vec<String> {
    match &ctx.config.location {
        Some(l) => vec![
            "--home".into(),
            l.home.display().to_string(),
            "--tenant".into(),
            l.tenant.clone(),
            "--project".into(),
            l.project.clone(),
        ],
        None => vec![
            "--config".into(),
            ctx.invoked_from.join(ctx.config_path).display().to_string(),
        ],
    }
}

/// Runs this binary with `args` for the same project; returns (success, stdout, the last stderr lines).
fn child(ctx: &CommandContext<'_>, args: &[String]) -> anyhow::Result<(bool, String, String)> {
    let exe = std::env::current_exe()?;
    let mut all = selector(ctx);
    all.extend(args.iter().cloned());
    eprintln!(
        "migrate: {} {}",
        exe.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        args.join(" ")
    );
    let out = std::process::Command::new(exe)
        .args(&all)
        .current_dir(ctx.cwd)
        .output()?;
    let err = String::from_utf8_lossy(&out.stderr);
    let tail: Vec<&str> = err
        .lines()
        .rev()
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        tail.join("\n"),
    ))
}

fn situation_parts(
    ctx: &CommandContext<'_>,
    settings: &crate::settings::Settings,
    engine: &str,
    project: &str,
) -> (bool, bool, bool, PathBuf) {
    let compiled = ctx
        .config
        .ekos_dir(ctx.cwd)
        .join("committed-manifest.json")
        .exists();
    let found = if engine == "talend" {
        crate::talend_cmd::projects(ctx)
            .iter()
            .any(|x| x.name == project)
    } else {
        crate::pentaho_cmd::packages(settings, ctx)
            .iter()
            .any(|x| x.name == project)
    };
    let lock = crate::pipeline_dir(settings, ctx)
        .join("lakehouse.lock.json")
        .exists();
    let dir = ctx
        .config
        .ekos_dir(ctx.cwd)
        .join("lakehouse")
        .join("migrate")
        .join(ekos_lakehouse_etl_dbt::slug(project));
    (compiled, found, lock, dir)
}

fn current_status(
    ctx: &CommandContext<'_>,
    settings: &crate::settings::Settings,
    engine: &str,
    project: &str,
) -> anyhow::Result<Vec<Step>> {
    let (compiled, found, lock, dir) = situation_parts(ctx, settings, engine, project);
    let objects = if compiled {
        crate::migration_cmd::current_objects(ctx)?
    } else {
        Vec::new()
    };
    Ok(status(
        &objects,
        &Situation {
            engine,
            project,
            compiled,
            found,
            lock,
            dir: &dir,
        },
    ))
}

fn print_steps(engine: &str, project: &str, steps: &[Step]) {
    println!("{engine} {project}");
    for s in steps {
        let mark = match s.state {
            State::Done => "done     ",
            State::Attention => "attention",
            State::Waiting => "WAITING  ",
            State::Pending => "pending  ",
            State::Skipped => "skipped  ",
        };
        println!("  {} {mark} {:<13} {}", s.n, s.step, s.detail);
        for n in &s.next {
            println!("                          → {n}");
        }
    }
}

/// Every project under the sources, with its steps.
fn all_projects(
    ctx: &CommandContext<'_>,
    settings: &crate::settings::Settings,
) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = crate::talend_cmd::projects(ctx)
        .into_iter()
        .map(|p| ("talend".to_string(), p.name))
        .collect();
    v.extend(
        crate::pentaho_cmd::packages(settings, ctx)
            .into_iter()
            .map(|p| ("pentaho".to_string(), p.name)),
    );
    v.sort();
    v
}

/// One line per project for the console: the first step not done, and the share proven.
pub fn summary_row(engine: &str, project: &str, steps: &[Step]) -> Value {
    let next = steps
        .iter()
        .find(|s| s.state != State::Done && s.state != State::Skipped);
    let evidence = steps.iter().find(|s| s.step == "evidence");
    json!({
        "engine": engine, "project": project,
        "state": next.map_or("done", |s| match s.state { State::Waiting => "waiting", State::Attention => "attention", _ => "pending" }),
        "step": next.map_or("evidence", |s| s.step),
        "detail": next.map_or_else(|| evidence.map(|e| e.detail.clone()).unwrap_or_default(), |s| s.detail.clone()),
        "steps": steps,
    })
}

fn record(ctx: &CommandContext<'_>, project: &str, step: &str, ok: bool, message: &str) {
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let r = crate::facts::RunReport {
        table: project.to_string(),
        layer: "migrate".into(),
        run_id: format!("{step}@{at}"),
        status: if ok {
            "succeeded".into()
        } else {
            "failed".into()
        },
        rows: None,
        duration_ms: None,
        snapshot_id: None,
        message: Some(message.chars().take(500).collect()),
    };
    if let Err(e) = crate::facts::open_store_waiting(ctx.config, ctx.cwd)
        .and_then(|s| crate::facts::record_run(s.as_ref(), &r))
    {
        eprintln!("warning: the step is not recorded in the ledger: {e:#}");
    }
}

pub fn run(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    settings: &crate::settings::Settings,
) -> anyhow::Result<()> {
    let (sub, a) = m.subcommand().expect("subcommand_required");
    let engine = a.get_one::<String>("engine").map(String::as_str);
    let project = a.get_one::<String>("migrate-project").map(String::as_str);
    let as_json = a.get_flag("json");
    match sub {
        "status" => {
            let list: Vec<(String, String)> = match (engine, project) {
                (Some(e), Some(p)) => vec![(e.to_string(), p.to_string())],
                (Some(e), None) => all_projects(ctx, settings)
                    .into_iter()
                    .filter(|(x, _)| x == e)
                    .collect(),
                _ => all_projects(ctx, settings),
            };
            let mut rows = Vec::new();
            for (e, p) in &list {
                let steps = current_status(ctx, settings, e, p)?;
                if !as_json {
                    print_steps(e, p, &steps);
                }
                rows.push(summary_row(e, p, &steps));
            }
            if as_json {
                println!("{}", json!({"projects": rows}));
            } else if list.is_empty() {
                println!("no Talend project or Pentaho package under the workspace's sources");
            }
            Ok(())
        }
        "run" => {
            let (e, p) = (engine.expect("required"), project.expect("required"));
            let (compiled, found, _, dir) = situation_parts(ctx, settings, e, p);
            if !found {
                anyhow::bail!(
                    "no {e} project `{p}` under the workspace's sources (see `lakehouse {e} scan`)"
                );
            }
            std::fs::create_dir_all(&dir)?;
            // 1. Scan: compile the ledger once.
            if !compiled {
                for stage in ["build", "recover", "resolve", "compile", "commit"] {
                    let (ok, _, err) = child(ctx, &[stage.to_string()])?;
                    if !ok {
                        record(ctx, p, "scan", false, &err);
                        anyhow::bail!("`{stage}` failed; a person has to look:\n{err}");
                    }
                }
                record(ctx, p, "scan", true, "ledger compiled");
            }
            // 4. Translate on its own only against a deployed plan; otherwise verify translates.
            let objects = crate::migration_cmd::current_objects(ctx)?;
            let translated = evidence::build(
                &objects,
                &evidence::Input {
                    engine: e,
                    project: p,
                    brand: "EKOS",
                    with_source_text: false,
                    dbt_results: None,
                },
            )
            .is_ok();
            let lock = crate::pipeline_dir(settings, ctx)
                .join("lakehouse.lock.json")
                .exists();
            if !translated && lock {
                let out = dir.join("dbt").display().to_string();
                let (ok, _, err) = child(
                    ctx,
                    &[
                        "lakehouse".into(),
                        e.into(),
                        "translate".into(),
                        p.into(),
                        "--out".into(),
                        out,
                    ],
                )?;
                record(ctx, p, "translate", ok, &err);
                if !ok {
                    anyhow::bail!("translate failed:\n{err}");
                }
            }
            // 7. Verify: a given sandbox run; else, with --sandbox and a plan with nothing left to
            // fill in, a run the workflow starts; else the plan for one.
            let started = match a.get_one::<PathBuf>("sandbox") {
                Some(scripts) if a.get_one::<PathBuf>("run").is_none() => start_sandbox(
                    ctx,
                    settings,
                    e,
                    p,
                    &dir,
                    &ctx.invoked_from.join(scripts),
                    a.get_one::<PathBuf>("data")
                        .map(|d| ctx.invoked_from.join(d)),
                )?,
                _ => None,
            };
            if let Some(run) = a
                .get_one::<PathBuf>("run")
                .map(|r| ctx.invoked_from.join(r))
                .or(started)
            {
                let url = a.get_one::<String>("trino-url").ok_or_else(|| {
                    anyhow::anyhow!("--run needs --trino-url (a throwaway Trino)")
                })?;
                let mut args: Vec<String> = vec![
                    "lakehouse".into(),
                    e.into(),
                    "verify".into(),
                    p.into(),
                    "--run".into(),
                    run.display().to_string(),
                    "--trino-url".into(),
                    url.clone(),
                ];
                if let Some(l) = a.get_one::<String>("locale") {
                    args.extend(["--locale".into(), l.clone()]);
                }
                let (ok, _, err) = child(ctx, &args)?;
                record(ctx, p, "verify", ok, &err);
                if !ok {
                    anyhow::bail!("verify failed:\n{err}");
                }
            } else {
                let plan = dir.join("plan.json");
                let has_run = current_status(ctx, settings, e, p)?
                    .iter()
                    .any(|s| s.step == "verify" && s.state == State::Done);
                if !has_run && !plan.exists() {
                    let (ok, out, err) = child(
                        ctx,
                        &["lakehouse".into(), e.into(), "plan-verify".into(), p.into()],
                    )?;
                    record(ctx, p, "plan-verify", ok, &err);
                    if !ok {
                        anyhow::bail!("plan-verify failed:\n{err}");
                    }
                    std::fs::write(&plan, out)?;
                }
            }
            // 8. Evidence, when there is a translation to write it from.
            let steps = current_status(ctx, settings, e, p)?;
            if steps
                .iter()
                .any(|s| s.step == "evidence" && s.state == State::Pending)
            {
                let out = dir.join("evidence").display().to_string();
                let (ok, _, err) = child(
                    ctx,
                    &[
                        "lakehouse".into(),
                        "migration".into(),
                        "evidence".into(),
                        e.into(),
                        p.into(),
                        "--out".into(),
                        out,
                    ],
                )?;
                record(ctx, p, "evidence", ok, &err);
                if !ok {
                    anyhow::bail!("evidence failed:\n{err}");
                }
            }
            let steps = current_status(ctx, settings, e, p)?;
            if as_json {
                println!("{}", summary_row(e, p, &steps));
            } else {
                print_steps(e, p, &steps);
            }
            Ok(())
        }
        other => anyhow::bail!("unknown migrate command {other}"),
    }
}

/// A Talend project root with generated inputs for run `n` (EKOS RFC 0290): the sandbox databases'
/// catalog (`run.py --catalog`), then `talend gen-inputs --plan --root` into `root-<n>`. Returns
/// that root and its plan.
fn generated_talend_root(
    ctx: &CommandContext<'_>,
    p: &str,
    dir: &Path,
    n: usize,
    runner: &Path,
    root: &Path,
    plan_path: &Path,
) -> anyhow::Result<(PathBuf, PathBuf)> {
    let catalog = dir.join(format!("catalog-{n}.json"));
    let args = [
        "-I".to_string(),
        runner.display().to_string(),
        "--catalog".into(),
        root.display().to_string(),
        plan_path.display().to_string(),
        catalog.display().to_string(),
    ];
    eprintln!("migrate: python3 {}", args.join(" "));
    let out = std::process::Command::new("python3")
        .args(&args)
        .current_dir(dir)
        .output()?;
    let err = last_lines(&out.stderr);
    record(ctx, p, "sandbox-catalog", out.status.success(), &err);
    if !out.status.success() {
        anyhow::bail!("the sandbox catalog failed:\n{err}");
    }
    let generated = dir.join(format!("root-{n}"));
    let (ok, _, err) = child(
        ctx,
        &[
            "lakehouse".into(),
            "talend".into(),
            "gen-inputs".into(),
            p.into(),
            "--plan".into(),
            plan_path.display().to_string(),
            "--root".into(),
            root.display().to_string(),
            "--out".into(),
            generated.display().to_string(),
            "--catalog".into(),
            catalog.display().to_string(),
            "--json".into(),
        ],
    )?;
    record(ctx, p, "gen-inputs", ok, &err);
    if !ok {
        anyhow::bail!("gen-inputs failed:\n{err}");
    }
    let plan = generated.join("plan.json");
    Ok((generated, plan))
}

/// The last six lines of a child's stderr.
fn last_lines(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(6)..].join("\n")
}

/// Starts the sandbox runner for a plan with nothing left to fill in (EKOS RFC 0288 Part B):
/// - Pentaho with generated data and no setup SQL: `gen-inputs --create` first, its `sql` and
///   `load` written into the plan (recorded there with why);
/// - Talend with generated data: the databases' catalog, then `gen-inputs --plan --root` into a
///   new project root that the runner runs (EKOS RFC 0290);
/// - otherwise the plan's own data (`--data` for Pentaho, the plan's inputs for Talend).
///
/// Returns the run directory, or None when the plan still needs a person.
fn start_sandbox(
    ctx: &CommandContext<'_>,
    settings: &crate::settings::Settings,
    e: &str,
    p: &str,
    dir: &Path,
    scripts: &Path,
    data: Option<PathBuf>,
) -> anyhow::Result<Option<PathBuf>> {
    let plan_path = dir.join("plan.json");
    let Ok(text) = std::fs::read_to_string(&plan_path) else {
        return Ok(None);
    };
    if !todo_paths(&text).is_empty() {
        return Ok(None);
    }
    let mut plan: Value = serde_json::from_str(&text)?;
    let root = if e == "talend" {
        // The plan's paths (setup scripts, the generated Java) are relative to the observed
        // directory that holds the project, as for `plan-verify` (oVirt: the repository).
        crate::talend_cmd::projects(ctx)
            .into_iter()
            .find(|x| x.name == p)
            .map(|x| crate::talend_plan::base_of(ctx, &x.path))
    } else {
        crate::pentaho_cmd::packages(settings, ctx)
            .into_iter()
            .find(|x| x.name == p)
            .map(|x| x.path)
    }
    .ok_or_else(|| anyhow::anyhow!("no {e} project `{p}`"))?;
    let runs = dir.join("runs");
    std::fs::create_dir_all(&runs)?;
    let n = std::fs::read_dir(&runs)?.count() + 1;
    let run = runs.join(format!("r-{n}"));
    let mut args: Vec<String> = vec!["-I".into()];
    if e == "pentaho" {
        let data = match data {
            Some(d) => d,
            None if plan["data"] == "generated" => {
                let out = dir.join(format!("data-{n}"));
                let mut g = vec![
                    "lakehouse".to_string(),
                    "pentaho".into(),
                    "gen-inputs".into(),
                    p.into(),
                    "--plan".into(),
                    plan_path.display().to_string(),
                    "--out".into(),
                    out.display().to_string(),
                    "--json".into(),
                ];
                let creating = plan["sql"].as_array().is_none_or(Vec::is_empty);
                if creating {
                    g.push("--create".into());
                }
                let (ok, stdout, err) = child(ctx, &g)?;
                record(ctx, p, "gen-inputs", ok, &err);
                if !ok {
                    anyhow::bail!("gen-inputs failed:\n{err}");
                }
                if creating {
                    let report: Value =
                        serde_json::from_str(stdout.lines().last().unwrap_or("{}"))?;
                    plan["sql"] = report["plan"]["sql"].clone();
                    plan["load"] = report["plan"]["load"].clone();
                    plan["about"] = json!(format!(
                        "{} The sql and load entries were written by `migrate run` from `gen-inputs --create` (EKOS RFC 0288): the tables the queries read and the package writes, created in each connection's database.",
                        plan["about"].as_str().unwrap_or_default()
                    ));
                    std::fs::write(&plan_path, serde_json::to_string_pretty(&plan)? + "\n")?;
                }
                out
            }
            None => anyhow::bail!("the plan's data is the project's own: give --data <dir>"),
        };
        args.extend([
            scripts
                .join("pentaho-sandbox")
                .join("run.py")
                .display()
                .to_string(),
            root.display().to_string(),
            plan_path.display().to_string(),
            data.display().to_string(),
            run.display().to_string(),
        ]);
    } else {
        let runner = scripts.join("talend-sandbox").join("run.py");
        let (root, plan_path) = if plan["data"] == "generated" {
            generated_talend_root(ctx, p, dir, n, &runner, &root, &plan_path)?
        } else {
            (root, plan_path)
        };
        args.extend([
            runner.display().to_string(),
            root.display().to_string(),
            plan_path.display().to_string(),
            run.display().to_string(),
        ]);
    }
    eprintln!("migrate: python3 {}", args.join(" "));
    let out = std::process::Command::new("python3")
        .args(&args)
        .current_dir(dir)
        .output()?;
    let err = last_lines(&out.stderr);
    let said = String::from_utf8_lossy(&out.stdout)
        .lines()
        .last()
        .unwrap_or_default()
        .to_string();
    record(
        ctx,
        p,
        "sandbox",
        out.status.success(),
        if said.is_empty() { &err } else { &said },
    );
    if !out.status.success() {
        anyhow::bail!("the sandbox runner failed:\n{err}");
    }
    Ok(Some(run))
}

/// The MCP tools' answers (read-only, from the ledger handed to them).
pub fn mcp_status(
    objects: &[KirObject],
    engine: &str,
    project: &str,
    state_dir: Option<&Path>,
) -> Value {
    let dir = state_dir
        .map(|d| {
            d.join("lakehouse")
                .join("migrate")
                .join(ekos_lakehouse_etl_dbt::slug(project))
        })
        .unwrap_or_default();
    let steps = status(
        objects,
        &Situation {
            engine,
            project,
            compiled: true,
            found: true,
            lock: false,
            dir: &dir,
        },
    );
    summary_row(engine, project, &steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_paths_names_every_unfilled_value() {
        let t = r#"{"about": "fill in every TODO", "entry": ["a"], "connections": {"src": {"database": "TODO: the source"}}, "inputs": [{"path": "TODO"}]}"#;
        assert_eq!(
            todo_paths(t),
            ["/connections/src/database", "/inputs/0/path"]
        );
        assert!(todo_paths(r#"{"entry": ["a"]}"#).is_empty());
    }

    #[test]
    fn an_uncompiled_or_missing_project_stops_at_scan() {
        let d = std::path::PathBuf::from("/nonexistent");
        let s = status(
            &[],
            &Situation {
                engine: "talend",
                project: "P",
                compiled: false,
                found: true,
                lock: false,
                dir: &d,
            },
        );
        assert_eq!((s.len(), s[0].state), (1, State::Pending));
        let s = status(
            &[],
            &Situation {
                engine: "talend",
                project: "P",
                compiled: true,
                found: false,
                lock: false,
                dir: &d,
            },
        );
        assert_eq!(s[0].state, State::Waiting);
        // Compiled, nothing translated, no plan: translate waits for a person.
        let s = status(
            &[],
            &Situation {
                engine: "talend",
                project: "P",
                compiled: true,
                found: true,
                lock: false,
                dir: &d,
            },
        );
        assert_eq!(
            s.iter().find(|x| x.step == "translate").map(|x| x.state),
            Some(State::Waiting)
        );
        assert_eq!(
            s.last().map(|x| (x.step, x.state)),
            Some(("verify", State::Pending))
        );
    }

    #[test]
    fn blocking_kinds_are_talend_only() {
        assert!(is_blocking("talend", "append"));
        assert!(!is_blocking("talend", "file"));
        assert!(!is_blocking("pentaho", "append"));
    }
}
