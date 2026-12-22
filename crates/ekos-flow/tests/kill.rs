//! The real-process kill test (RFC 0312 §4.1, §10): for each seed, a random graph run by `ekos-flow run` processes
//! that are killed with SIGKILL at random moments, sometimes two at once, while step processes are killed too
//! (the wrapper alone, or the whole process group). Afterwards every invariant of the simulation is checked against
//! the SQLite log and the files the steps wrote. `FLOW_KILL_SEEDS=n` (default 4) and `FLOW_KILL_STEPS=n` (default 20).

use flow_core::model::{Event, Kind, Outcome, StepState, fold};
use flow_core::sim::{Rng, graph};
use flow_core::store::Store;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn kill(target: &str) {
    let _ = Command::new("kill")
        .arg("-KILL")
        .arg(target)
        .stderr(Stdio::null())
        .status();
}

fn env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

#[test]
fn schedulers_and_steps_killed_at_random_keep_every_invariant() {
    let bin = env!("CARGO_BIN_EXE_ekos-flow");
    let (seeds, n) = (
        env("FLOW_KILL_SEEDS", 4),
        env("FLOW_KILL_STEPS", 20) as usize,
    );
    let work = tempfile::tempdir().unwrap();
    let mut report = Vec::new();
    let mut failed = Vec::new();
    for seed in 0..seeds {
        let dir = work.path().join(format!("seed-{seed}"));
        std::fs::create_dir_all(dir.join("world")).unwrap();
        let mut rng = Rng::new(seed + 1000);
        let (mut steps, failing) = graph(&mut rng, n);
        for d in &mut steps {
            let half = (50 + rng.below(300)) as f64 / 1000.0;
            // Half the work after the effect: a kill then leaves an effect with no outcome, as a load that wrote and
            // was killed while it recorded what it did.
            let effect = if failing.contains(&d.id) {
                "exit 1".to_string()
            } else if d.kind == Kind::Idempotent {
                format!("echo done > {0}.tmp.$$ && mv {0}.tmp.$$ {0}", d.id)
            } else {
                format!("echo x >> {}.log", d.id)
            };
            d.command = vec![
                "sh".into(),
                "-c".into(),
                format!("sleep {half}; {effect}; sleep {half}"),
            ];
        }
        std::fs::write(
            dir.join("graph.json"),
            serde_json::json!({ "steps": steps, "max_attempts": 3 }).to_string(),
        )
        .unwrap();
        let state = format!("sqlite:{}", dir.join("state.sqlite").display());
        let launch = |name: &str| -> Child {
            Command::new(bin)
                .args([
                    "--state",
                    &state,
                    "run",
                    dir.join("graph.json").to_str().unwrap(),
                    "--run-id",
                    "r",
                ])
                .args([
                    "--name",
                    name,
                    "--pool",
                    "4",
                    "--ttl-ms",
                    "1500",
                    "--tick-ms",
                    "50",
                ])
                .arg("--workdir")
                .arg(dir.join("world"))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };

        let started = Instant::now();
        let (mut kills, mut step_kills, mut launches) = (0, 0, 0);
        let mut procs: Vec<Child> = Vec::new();
        let finished = loop {
            if started.elapsed() > Duration::from_secs(300) {
                break false;
            }
            // A scheduler that exited by itself (not killed) saw the run finished.
            let mut done = false;
            procs.retain_mut(|c| match c.try_wait() {
                Ok(Some(s)) => {
                    done |= s.code().is_some();
                    false
                }
                _ => true,
            });
            if done {
                break true;
            }
            if procs.is_empty() || (procs.len() == 1 && rng.chance(20)) {
                // One configured name for all: the holder must still tell the processes apart.
                procs.push(launch("h"));
                launches += 1;
            }
            std::thread::sleep(Duration::from_millis(50 + rng.below(700)));
            if !procs.is_empty() && rng.chance(45) {
                let i = rng.below(procs.len() as u64) as usize;
                let mut c = procs.remove(i);
                kill(&c.id().to_string());
                let _ = c.wait();
                kills += 1;
            }
            if rng.chance(35) {
                let pids: Vec<String> = std::fs::read_dir(dir.join("state.sqlite.attempts"))
                    .into_iter()
                    .flatten()
                    .filter_map(|e| {
                        Some(
                            std::fs::read_to_string(e.ok()?.path().join("pid"))
                                .ok()?
                                .trim()
                                .to_string(),
                        )
                    })
                    .filter(|p| Path::new(&format!("/proc/{p}")).exists())
                    .collect();
                if !pids.is_empty() {
                    let p = &pids[rng.below(pids.len() as u64) as usize];
                    // The wrapper alone (its command goes on), or the whole group.
                    kill(&if rng.chance(50) {
                        p.clone()
                    } else {
                        format!("-{p}")
                    });
                    step_kills += 1;
                }
            }
        };
        for mut c in procs {
            kill(&c.id().to_string());
            let _ = c.wait();
        }
        // Let any step still running finish, so its effect is counted.
        std::thread::sleep(Duration::from_millis(1000));

        let mut store = flow_core::sqlite::SqliteStore::open(dir.join("state.sqlite")).unwrap();
        let events = store.read_after(0).unwrap();
        let s = match fold(&events) {
            Ok(s) => s,
            Err(e) => {
                failed.push(format!("seed {seed}: the log does not fold: {e}"));
                continue;
            }
        };
        let mut errors = Vec::new();
        if !finished {
            errors.push("run not finished in 300 s".to_string());
        }
        let Some(r) = s.runs.get("r") else {
            failed.push(format!("seed {seed}: the run was never created"));
            continue;
        };
        let world = dir.join("world");
        for d in &steps {
            let st = &r.state[&d.id];
            let blocked = d.needs.iter().any(|u| r.state[u].blocks());
            let lines = std::fs::read_to_string(world.join(format!("{}.log", d.id)))
                .map(|t| t.lines().count())
                .unwrap_or(0);
            let written = world.join(&d.id).exists();
            if d.kind == Kind::NotIdempotent && lines > 1 {
                errors.push(format!("{} applied {lines} times", d.id));
            }
            match st {
                StepState::Succeeded(_) => {
                    if (d.kind == Kind::Idempotent && !written)
                        || (d.kind == Kind::NotIdempotent && lines != 1)
                    {
                        errors.push(format!("{} succeeded without its effect", d.id));
                    }
                    if failing.contains(&d.id) {
                        errors.push(format!("{} planted to fail, succeeded", d.id));
                    }
                }
                StepState::Failed(..) if !failing.contains(&d.id) => {
                    errors.push(format!("{} failed, not planted", d.id))
                }
                StepState::Skipped(_) if !blocked => {
                    errors.push(format!("{} skipped, no blocked upstream", d.id))
                }
                s if !s.terminal() => errors.push(format!("{} left {s:?}", d.id)),
                _ => {}
            }
            if blocked && !matches!(st, StepState::Skipped(_) | StepState::Paused(_)) {
                errors.push(format!("{} ran with a blocked upstream", d.id));
            }
        }
        // No attempt announced before its upstream steps had succeeded in the log; no second attempt of a step that
        // is not idempotent.
        let mut done = std::collections::BTreeSet::new();
        for e in &events {
            match e {
                Event::Finished {
                    key,
                    outcome: Outcome::Succeeded,
                } => {
                    done.insert(key.step.clone());
                }
                Event::Intent { key } => {
                    let d = steps.iter().find(|d| d.id == key.step).unwrap();
                    if d.kind == Kind::NotIdempotent && key.attempt > 1 {
                        errors.push(format!(
                            "{}: a second attempt of a step that is not idempotent",
                            key.text()
                        ));
                    }
                    if let Some(u) = d.needs.iter().find(|u| !done.contains(*u)) {
                        errors.push(format!("{} announced before {u} succeeded", key.text()));
                    }
                }
                _ => {}
            }
        }
        let lost = events
            .iter()
            .filter(|e| matches!(e, Event::Lost { .. }))
            .count();
        let retried = events
            .iter()
            .filter(|e| matches!(e, Event::Intent { key } if key.attempt > 1))
            .count();
        report.push(format!(
            "seed {seed}: {} in {:.0} s; {launches} schedulers started, {kills} killed, {step_kills} step kills, {lost} lost, {retried} retried, {} events",
            r.finished.map(|f| format!("{f:?}")).unwrap_or("unfinished".into()),
            started.elapsed().as_secs_f64(),
            events.len()
        ));
        if !errors.is_empty() {
            failed.push(format!("seed {seed}: {}", errors.join("; ")));
        }
    }
    println!("{}", report.join("\n"));
    assert!(
        failed.is_empty(),
        "{} of {seeds} seeds failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
