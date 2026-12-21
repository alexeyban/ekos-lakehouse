//! `plantime <dir> <bronze tables>`: the cost of re-reading the log on every tick. A graph shaped like a generated
//! lakehouse (sync → bronze → silver → health) runs to the end through SQLite with an executor whose steps finish
//! at once; prints the time per tick at the start and at the end of the run.

use flow_spike::model::{Event, Key, Kind, Outcome, StepDef};
use flow_spike::scheduler::{Executor, Poll, Scheduler, Tick};
use flow_spike::store::{Fenced, SqliteStore, Store};
use std::time::Instant;

struct Immediate;
impl Executor for Immediate {
    fn start(&mut self, _: &Key, _: Kind, _: u64) -> Result<(), Fenced> { Ok(()) }
    fn poll(&mut self, _: &Key) -> Poll { Poll::Done(Outcome::Succeeded) }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[2].parse().unwrap();
    let path = format!("{}/plan-{n}.sqlite", a[1]);
    let _ = std::fs::remove_file(&path);
    let mut steps = vec![StepDef { id: "sync".into(), kind: Kind::Idempotent, needs: vec![], paused: false }];
    for i in 0..n {
        steps.push(StepDef { id: format!("bronze_{i}"), kind: Kind::Idempotent, needs: vec!["sync".into()], paused: false });
        steps.push(StepDef { id: format!("silver_{i}"), kind: Kind::Idempotent, needs: vec![format!("bronze_{i}")], paused: false });
    }
    steps.push(StepDef { id: "health".into(), kind: Kind::Idempotent, needs: (0..n).map(|i| format!("silver_{i}")).collect(), paused: false });
    let mut store = SqliteStore::open(&path).unwrap();
    let e = store.lease("p", 0, u64::MAX / 4).unwrap();
    store.append(e, 0, &[Event::RunCreated { run: "r".into(), steps, max_attempts: 3 }]).unwrap();
    let s = Scheduler { holder: "p".into(), ttl: u64::MAX / 4, pool: 64 };
    let mut ex = Immediate;
    let start = Instant::now();
    let (mut ticks, mut window) = (0u64, Instant::now());
    let mut samples = Vec::new();
    loop {
        match s.tick(&mut store, &mut ex, 1) {
            Tick::Did => {}
            Tick::Idle => break,
            t => panic!("{t:?}"),
        }
        ticks += 1;
        if ticks % 500 == 0 {
            samples.push((ticks, window.elapsed().as_secs_f64() * 1000.0 / 500.0));
            window = Instant::now();
        }
    }
    println!(
        "{} assets: {ticks} ticks in {:.1} s; ms per tick: first {:.2}, last {:.2}",
        2 * n + 2,
        start.elapsed().as_secs_f64(),
        samples.first().map(|s| s.1).unwrap_or(0.0),
        samples.last().map(|s| s.1).unwrap_or(0.0)
    );
}
