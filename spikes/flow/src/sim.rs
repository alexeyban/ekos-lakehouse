//! A simulated world for property tests: random graphs, an executor whose attempts finish, fail or are lost,
//! schedulers that crash, pause between deciding and performing, and take each other's lease over.
//! Every scenario is a seed; a failing seed replays exactly.

use crate::model::{Event, Key, Kind, Outcome, StepDef, StepState, fold};
use crate::scheduler::{Executor, Plan, Poll, Scheduler, Tick};
use crate::store::{Fenced, MemStore, Store};
use std::collections::{BTreeMap, BTreeSet};

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// A random graph: steps in topological order, each needing up to three earlier ones.
pub fn graph(rng: &mut Rng, n: usize) -> (Vec<StepDef>, BTreeSet<String>) {
    let mut steps = Vec::new();
    let mut failing = BTreeSet::new();
    for i in 0..n {
        let mut needs = BTreeSet::new();
        if i > 0 {
            for _ in 0..rng.below(4) {
                needs.insert(format!("s{:03}", rng.below(i as u64)));
            }
        }
        let id = format!("s{i:03}");
        if rng.chance(8) {
            failing.insert(id.clone());
        }
        let kind = if rng.chance(25) { Kind::NotIdempotent } else { Kind::Idempotent };
        steps.push(StepDef { id, kind, needs: needs.into_iter().collect(), paused: rng.chance(4) });
    }
    (steps, failing)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Task {
    Running,
    Done(Outcome),
    Lost,
}

/// The executor and the outside world it changes.
#[derive(Default)]
pub struct World {
    pub needs: BTreeMap<String, Vec<String>>,
    pub failing: BTreeSet<String>,
    tasks: BTreeMap<Key, (Kind, Task)>,
    max_epoch: u64,
    /// Effects: for an idempotent step, the run that last wrote it; for the others, how often they were applied.
    pub written: BTreeMap<String, String>,
    pub appended: BTreeMap<String, u32>,
    /// Steps whose effect completed successfully, in order.
    pub completed: BTreeSet<String>,
    pub violations: Vec<String>,
}

impl World {
    fn effect(&mut self, key: &Key, kind: Kind) {
        match kind {
            Kind::Idempotent => {
                self.written.insert(key.step.clone(), key.run.clone());
            }
            Kind::NotIdempotent => *self.appended.entry(key.step.clone()).or_default() += 1,
        }
    }

    /// One running attempt finishes: its effect, then its outcome (a planted failure has no effect).
    pub fn progress(&mut self, rng: &mut Rng) {
        let running: Vec<Key> = self.tasks.iter().filter(|(_, (_, t))| *t == Task::Running).map(|(k, _)| k.clone()).collect();
        if running.is_empty() {
            return;
        }
        let key = running[rng.below(running.len() as u64) as usize].clone();
        let kind = self.tasks[&key].0;
        let outcome = if self.failing.contains(&key.step) {
            Outcome::Failed("planted".into())
        } else {
            self.effect(&key, kind);
            self.completed.insert(key.step.clone());
            Outcome::Succeeded
        };
        self.tasks.insert(key, (kind, Task::Done(outcome)));
    }

    /// The executor's processes die. Some had already applied their effect and not yet reported it.
    pub fn die(&mut self, rng: &mut Rng) {
        let running: Vec<Key> = self.tasks.iter().filter(|(_, (_, t))| *t == Task::Running).map(|(k, _)| k.clone()).collect();
        for key in running {
            let kind = self.tasks[&key].0;
            if !self.failing.contains(&key.step) && rng.chance(40) {
                self.effect(&key, kind);
            }
            self.tasks.insert(key, (kind, Task::Lost));
        }
    }
}

impl Executor for World {
    fn start(&mut self, key: &Key, kind: Kind, epoch: u64) -> Result<(), Fenced> {
        if epoch < self.max_epoch {
            return Err(Fenced);
        }
        self.max_epoch = epoch;
        if self.tasks.contains_key(key) {
            return Ok(());
        }
        for up in &self.needs[&key.step] {
            if !self.completed.contains(up) {
                self.violations.push(format!("{} started before {up} completed", key.text()));
            }
        }
        if kind == Kind::NotIdempotent && self.tasks.keys().any(|k| k.run == key.run && k.step == key.step) {
            self.violations.push(format!("{}: a second attempt of a step that is not idempotent", key.text()));
        }
        self.tasks.insert(key.clone(), (kind, Task::Running));
        Ok(())
    }
    fn poll(&mut self, key: &Key) -> Poll {
        match self.tasks.get(key) {
            None => Poll::Unknown,
            Some((_, Task::Running)) => Poll::Running,
            Some((_, Task::Done(o))) => Poll::Done(o.clone()),
            Some((_, Task::Lost)) => Poll::Lost,
        }
    }
}

#[derive(Debug, Default)]
pub struct Stats {
    pub ticks: u64,
    pub crashes: u64,
    pub fenced: u64,
    pub deaths: u64,
    pub takeovers: u64,
    pub interrupted: u64,
    pub retried: u64,
}

/// One scenario. Returns the violated invariants, if any.
pub fn scenario(seed: u64, n: usize) -> Result<Stats, String> {
    let mut rng = Rng::new(seed);
    let (steps, failing) = graph(&mut rng, n);
    let mut store = MemStore::default();
    let mut world = World { failing: failing.clone(), ..World::default() };
    world.needs = steps.iter().map(|d| (d.id.clone(), d.needs.clone())).collect();
    let max_attempts = 3;
    // Sometimes two scheduler processes are started under one name (a restarted service, a copied config).
    let names = if rng.chance(30) { ["a", "a"] } else { ["a", "b"] };
    let schedulers = names.map(|h| Scheduler { holder: h.into(), ttl: 5, pool: 1 + rng.below(6) as usize });
    let mut stats = Stats::default();
    let mut now = 0u64;
    let mut paused: Option<(usize, Plan)> = None; // a scheduler stopped between deciding and performing
    let mut alive = [true, true];
    let mut last_epoch = 0;

    // The run is queued by whoever holds the lease first.
    let run = format!("r{seed}");
    loop {
        let e = store.lease("a", now, 5).unwrap();
        if store.append(e, 0, &[Event::RunCreated { run: run.clone(), steps: steps.clone(), max_attempts }]).is_ok() {
            break;
        }
    }

    let limit = 20_000;
    while stats.ticks < limit {
        stats.ticks += 1;
        now += rng.below(2);
        let s = fold(&store.read());
        if s.runs[&run].finished.is_some() {
            break;
        }
        match rng.below(100) {
            0..=1 => {
                // A scheduler crashes; it comes back later with nothing in memory.
                let i = rng.below(2) as usize;
                alive[i] = false;
                if matches!(paused, Some((p, _)) if p == i) {
                    paused = None;
                }
                stats.crashes += 1;
            }
            2..=5 => {
                let i = rng.below(2) as usize;
                alive[i] = true;
            }
            6 => {
                world.die(&mut rng);
                stats.deaths += 1;
            }
            7..=9 => now += 6, // a long pause: leases run out
            10..=34 => world.progress(&mut rng),
            35..=39 => {
                // A paused scheduler wakes up and performs what it decided, perhaps long ago.
                if let Some((i, plan)) = paused.take() {
                    if schedulers[i].perform(&plan, &mut store, &mut world) == Tick::Fenced {
                        stats.fenced += 1;
                    }
                }
            }
            _ => {
                let i = rng.below(2) as usize;
                if !alive[i] || matches!(paused, Some((p, _)) if p == i) {
                    continue;
                }
                match schedulers[i].decide(&mut store, &mut world, now) {
                    Ok(plan) => {
                        if plan.epoch != last_epoch {
                            stats.takeovers += 1;
                            last_epoch = plan.epoch;
                        }
                        if paused.is_none() && rng.chance(10) {
                            paused = Some((i, plan));
                        } else if schedulers[i].perform(&plan, &mut store, &mut world) == Tick::Fenced {
                            stats.fenced += 1;
                        }
                    }
                    Err(_) => {}
                }
            }
        }
    }

    let events = store.read();
    let s = fold(&events); // replays every transition; an impossible one panics
    let r = &s.runs[&run];
    let mut errors = world.violations.clone();
    if r.finished.is_none() {
        errors.push(format!("run not finished after {} ticks", stats.ticks));
    }
    for d in &steps {
        let st = &r.state[&d.id];
        if !st.terminal() {
            errors.push(format!("{} left {st:?}", d.id));
        }
        let upstream_blocked = d.needs.iter().any(|u| r.state[u].blocks());
        match st {
            StepState::Succeeded(_) => {
                match d.kind {
                    Kind::Idempotent if world.written.get(&d.id) != Some(&run) => errors.push(format!("{} succeeded without its effect", d.id)),
                    Kind::NotIdempotent if world.appended.get(&d.id) != Some(&1) => {
                        errors.push(format!("{} succeeded with {:?} effects", d.id, world.appended.get(&d.id)))
                    }
                    _ => {}
                }
                if failing.contains(&d.id) {
                    errors.push(format!("{} planted to fail, succeeded", d.id));
                }
            }
            StepState::Failed(..) if !failing.contains(&d.id) => errors.push(format!("{} failed, not planted", d.id)),
            StepState::Skipped(_) if !upstream_blocked => errors.push(format!("{} skipped with no blocked upstream", d.id)),
            StepState::Paused(_) if !d.paused => errors.push(format!("{} paused, not planted", d.id)),
            StepState::Interrupted(a) => {
                stats.interrupted += 1;
                if d.kind == Kind::Idempotent && *a < max_attempts {
                    errors.push(format!("{} interrupted with attempts left", d.id));
                }
            }
            _ => {}
        }
        if d.paused && !matches!(st, StepState::Paused(_)) && !upstream_blocked {
            errors.push(format!("{} planted paused, ended {st:?}", d.id));
        }
        if !matches!(st, StepState::Skipped(_) | StepState::Paused(_)) && upstream_blocked {
            errors.push(format!("{} ran with a blocked upstream: {st:?}", d.id));
        }
        if d.kind == Kind::NotIdempotent && world.appended.get(&d.id).copied().unwrap_or(0) > 1 {
            errors.push(format!("{} applied {} times", d.id, world.appended[&d.id]));
        }
    }
    // A loss is recorded only when the executor really lost the attempt: never for one it never had.
    for e in &events {
        if let Event::Lost { key } = e {
            if world.poll(key) != Poll::Lost {
                errors.push(format!("{} recorded lost, the executor says {:?}", key.text(), world.poll(key)));
            }
        }
    }
    stats.retried = events.iter().filter(|e| matches!(e, Event::Intent { key } if key.attempt > 1)).count() as u64;
    if errors.is_empty() { Ok(stats) } else { Err(format!("seed {seed}: {}", errors.join("; "))) }
}
