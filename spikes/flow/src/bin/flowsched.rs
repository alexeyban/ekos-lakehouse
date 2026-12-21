//! One scheduler process on a SQLite store: `flowsched <dir> <holder>`. Runs until the run in `<dir>/graph.json`
//! is finished. Kill it at any moment; start it again, or another one.

use flow_spike::local::LocalExecutor;
use flow_spike::model::{Event, StepDef, fold};
use flow_spike::scheduler::{Scheduler, Tick};
use flow_spike::store::{SqliteStore, Store};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(&args[1]);
    // The holder is this process, not the name it was given: two processes started with one name are two holders.
    let holder = format!("{}-{}-{}", args[2], std::process::id(), now());
    let graph: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("graph.json")).unwrap()).unwrap();
    let steps: Vec<StepDef> = serde_json::from_value(graph["steps"].clone()).unwrap();
    let failing: Vec<String> = serde_json::from_value(graph["failing"].clone()).unwrap();
    let run = graph["run"].as_str().unwrap().to_string();
    let mut store = SqliteStore::open(dir.join("state.sqlite").to_str().unwrap()).unwrap();
    let mut exec = LocalExecutor { dir: dir.join("exec"), world: dir.join("world"), failing };
    let sched = Scheduler { holder: holder.clone(), ttl: 1500, pool: 4 };
    loop {
        let state = fold(&store.read());
        match state.runs.get(&run) {
            Some(r) if r.finished.is_some() => {
                println!("{holder}: run {run} {:?}", r.finished.unwrap());
                return;
            }
            None => {
                if let Some(e) = store.lease(&holder, now(), 1500) {
                    let _ = store.append(e, 0, &[Event::RunCreated { run: run.clone(), steps: steps.clone(), max_attempts: 3 }]);
                }
                continue;
            }
            _ => {}
        }
        match sched.tick(&mut store, &mut exec, now()) {
            Tick::Did => {}
            Tick::Idle | Tick::NotLeader | Tick::Fenced => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}
