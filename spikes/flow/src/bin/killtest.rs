//! `killtest <workdir> <first-seed> <count> <steps>`: for each seed, a random graph run by `flowsched` processes that are
//! killed with SIGKILL at random moments, sometimes two at once, while step processes are killed too. Afterwards
//! every invariant of the simulation is checked against the SQLite log and the files the steps wrote.

use flow_spike::model::{Event, Kind, StepState, fold};
use flow_spike::sim::{Rng, graph};
use flow_spike::store::{SqliteStore, Store};
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn kill(pid: u32) {
    let _ = Command::new("kill").arg("-9").arg(pid.to_string()).status();
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (work, first, count, n): (String, u64, u64, usize) = (a[1].clone(), a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let me = std::env::current_exe().unwrap();
    let sched = me.parent().unwrap().join("flowsched");
    let mut failed = 0;
    for seed in first..first + count {
        let dir = Path::new(&work).join(format!("seed-{seed}"));
        std::fs::create_dir_all(dir.join("exec")).unwrap();
        std::fs::create_dir_all(dir.join("world")).unwrap();
        let mut rng = Rng::new(seed);
        let (steps, failing) = graph(&mut rng, n);
        let run = format!("r{seed}");
        std::fs::write(dir.join("graph.json"), serde_json::json!({ "run": run, "steps": steps, "failing": failing }).to_string()).unwrap();

        let started = Instant::now();
        let (mut kills, mut step_kills, mut launches) = (0, 0, 0);
        let mut procs: Vec<Child> = Vec::new();
        let finished = loop {
            if started.elapsed() > Duration::from_secs(600) {
                break false;
            }
            // Reap finished schedulers; one that exited 0 saw the run finished.
            let mut done = false;
            procs.retain_mut(|c| match c.try_wait() {
                Ok(Some(s)) => {
                    done |= s.success();
                    false
                }
                _ => true,
            });
            if done {
                break true;
            }
            if procs.is_empty() || (procs.len() == 1 && rng.chance(20)) {
                let holder = format!("h{}", rng.below(3));
                procs.push(Command::new(&sched).arg(&dir).arg(&holder).stdout(std::process::Stdio::null()).spawn().unwrap());
                launches += 1;
            }
            std::thread::sleep(Duration::from_millis(50 + rng.below(700)));
            if !procs.is_empty() && rng.chance(45) {
                let i = rng.below(procs.len() as u64) as usize;
                kill(procs[i].id());
                let _ = procs[i].wait();
                procs.remove(i);
                kills += 1;
            }
            if rng.chance(35) {
                // An executor death: one running step process is killed.
                let pids: Vec<String> = std::fs::read_dir(dir.join("exec"))
                    .unwrap()
                    .filter_map(|e| std::fs::read_to_string(e.ok()?.path().join("pid")).ok())
                    .filter(|p| Path::new(&format!("/proc/{}", p.trim())).exists())
                    .collect();
                if !pids.is_empty() {
                    kill(pids[rng.below(pids.len() as u64) as usize].trim().parse().unwrap());
                    step_kills += 1;
                }
            }
        };
        for mut c in procs {
            kill(c.id());
            let _ = c.wait();
        }
        // Let any step still running finish, so its effect is counted.
        std::thread::sleep(Duration::from_millis(1500));

        let store = SqliteStore::open(dir.join("state.sqlite").to_str().unwrap()).unwrap();
        let events = store.read();
        let Ok(s) = std::panic::catch_unwind(|| fold(&events)) else {
            println!("seed {seed}: the log does not fold (an impossible transition was written)");
            failed += 1;
            continue;
        };
        let mut errors = Vec::new();
        if !finished {
            errors.push("run not finished in 600 s".to_string());
        }
        let r = &s.runs[&run];
        for d in &steps {
            let st = &r.state[&d.id];
            let blocked = d.needs.iter().any(|u| r.state[u].blocks());
            let lines = std::fs::read_to_string(dir.join("world").join(format!("{}.log", d.id))).map(|t| t.lines().count()).unwrap_or(0);
            let written = std::fs::read_to_string(dir.join("world").join(&d.id)).map(|t| t.trim() == run).unwrap_or(false);
            if d.kind == Kind::NotIdempotent && lines > 1 {
                errors.push(format!("{} applied {lines} times", d.id));
            }
            match st {
                StepState::Succeeded(_) => {
                    if (d.kind == Kind::Idempotent && !written) || (d.kind == Kind::NotIdempotent && lines != 1) {
                        errors.push(format!("{} succeeded without its effect", d.id));
                    }
                    if failing.contains(&d.id) {
                        errors.push(format!("{} planted to fail, succeeded", d.id));
                    }
                }
                StepState::Failed(..) if !failing.contains(&d.id) => errors.push(format!("{} failed, not planted", d.id)),
                StepState::Skipped(_) if !blocked => errors.push(format!("{} skipped, no blocked upstream", d.id)),
                s if !s.terminal() => errors.push(format!("{} left {s:?}", d.id)),
                _ => {}
            }
            if blocked && !matches!(st, StepState::Skipped(_) | StepState::Paused(_)) {
                errors.push(format!("{} ran with a blocked upstream", d.id));
            }
        }
        // No attempt started before its upstream steps had succeeded in the log.
        let mut done = std::collections::BTreeSet::new();
        for e in &events {
            match e {
                Event::Finished { key, outcome: flow_spike::model::Outcome::Succeeded } => {
                    done.insert(key.step.clone());
                }
                Event::Intent { key } => {
                    let d = steps.iter().find(|d| d.id == key.step).unwrap();
                    if d.kind == Kind::NotIdempotent && key.attempt > 1 {
                        errors.push(format!("{}: a second attempt of a step that is not idempotent", key.text()));
                    }
                    if let Some(u) = d.needs.iter().find(|u| !done.contains(*u)) {
                        errors.push(format!("{} announced before {u} succeeded", key.text()));
                    }
                }
                _ => {}
            }
        }
        let lost = events.iter().filter(|e| matches!(e, Event::Lost { .. })).count();
        let retried = events.iter().filter(|e| matches!(e, Event::Intent { key } if key.attempt > 1)).count();
        println!(
            "seed {seed}: {} in {:.0} s; {launches} schedulers started, {kills} killed, {step_kills} steps killed, {lost} attempts lost, {retried} retried, {} events — {}",
            if finished { format!("{:?}", r.finished.unwrap()) } else { "unfinished".into() },
            started.elapsed().as_secs_f64(),
            events.len(),
            if errors.is_empty() { "ok".to_string() } else { errors.join("; ") }
        );
        if !errors.is_empty() {
            failed += 1;
        }
    }
    println!("{failed} of {count} seeds failed");
    std::process::exit(if failed == 0 { 0 } else { 1 });
}
