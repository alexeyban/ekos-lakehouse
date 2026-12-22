//! `plantime <graph.json | N> <state.sqlite> [pool]`: the scheduler's own cost on a run whose steps finish the moment
//! they start. `graph.json` is `{"<asset>": {"needs": [...]}}` (the iDempiere graph in `spikes/flow/rivers`); a number
//! makes a lakehouse-shaped graph of that many bronze tables (sync → bronze → silver → health). Prints ticks, time,
//! the slowest tick and peak memory.

use flow_core::journal::Journal;
use flow_core::model::{Key, Kind, Outcome, StepDef};
use flow_core::scheduler::{ExecError, Executor, Poll, Scheduler, Tick};
use flow_core::sqlite::SqliteStore;
use flow_core::store::{RunRequest, Store};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

struct Immediate(BTreeSet<Key>);
impl Executor for Immediate {
    fn start(&mut self, k: &Key, _: &StepDef) -> Result<(), ExecError> {
        self.0.insert(k.clone());
        Ok(())
    }
    fn poll(&mut self, k: &Key) -> Poll {
        if self.0.contains(k) {
            Poll::Done(Outcome::Succeeded)
        } else {
            Poll::Unknown
        }
    }
}

fn step(id: String, needs: Vec<String>) -> StepDef {
    StepDef {
        id,
        kind: Kind::Idempotent,
        needs,
        paused: None,
        command: vec![],
    }
}

fn steps(arg: &str) -> Vec<StepDef> {
    if let Ok(n) = arg.parse::<usize>() {
        let mut s = vec![step("sync".into(), vec![])];
        for i in 0..n {
            s.push(step(format!("bronze_{i}"), vec!["sync".into()]));
            s.push(step(format!("silver_{i}"), vec![format!("bronze_{i}")]));
        }
        s.push(step(
            "health".into(),
            (0..n).map(|i| format!("silver_{i}")).collect(),
        ));
        return s;
    }
    let g: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(arg).unwrap()).unwrap();
    let needs: BTreeMap<String, Vec<String>> = g
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                serde_json::from_value(v["needs"].clone()).unwrap(),
            )
        })
        .collect();
    // Dependency order.
    let (mut out, mut placed) = (Vec::new(), BTreeSet::new());
    while out.len() < needs.len() {
        for (k, n) in &needs {
            if !placed.contains(k) && n.iter().all(|u| placed.contains(u)) {
                placed.insert(k.clone());
                out.push(step(k.clone(), n.clone()));
            }
        }
    }
    out
}

fn peak_mb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with("VmHWM"))
        .and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())
        .unwrap_or(0)
        / 1024
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let pool: usize = a.get(3).and_then(|p| p.parse().ok()).unwrap_or(64);
    let steps = steps(&a[1]);
    let _ = std::fs::remove_file(&a[2]);
    let mut store = SqliteStore::open(&a[2]).unwrap();
    store
        .submit(&RunRequest {
            run: "r".into(),
            steps: steps.clone(),
            max_attempts: 3,
        })
        .unwrap();
    let mut j = Journal::new(store);
    let s = Scheduler {
        holder: "p".into(),
        ttl: u64::MAX / 4,
        pool,
    };
    let mut ex = Immediate(BTreeSet::new());
    let start = Instant::now();
    let (mut ticks, mut slowest) = (0u64, 0f64);
    loop {
        let t = Instant::now();
        match s.tick(&mut j, &mut ex, 1).unwrap() {
            Tick::Did { .. } => {}
            Tick::Idle => break,
            other => panic!("{other:?}"),
        }
        ticks += 1;
        slowest = slowest.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    let r = &j.state().runs["r"];
    println!(
        "{} steps, pool {pool}: {:?} in {ticks} ticks, {:.2} s, {} events; slowest tick {slowest:.1} ms; peak {} MB",
        steps.len(),
        r.finished,
        start.elapsed().as_secs_f64(),
        j.len(),
        peak_mb()
    );
}
