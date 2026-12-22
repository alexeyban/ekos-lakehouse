//! A simulated world for property tests (RFC 0312 §4.1): random graphs, an executor whose attempts finish, fail or
//! are lost, two scheduler processes that crash, pause between deciding and performing, take each other's lease over,
//! and are sometimes started under one name. Every scenario is a seed; a failing seed replays exactly.

use crate::journal::{Journal, JournalError};
use crate::model::{Event, Key, Kind, Outcome, StepDef, StepState, fold};
use crate::scheduler::{ExecError, Executor, Plan, Poll, Scheduler, Tick};
use crate::store::{AppendError, MemStore, RunRequest, Store, StoreError};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

/// A random graph: steps in dependency order, each needing up to three earlier ones; 8 % planted to fail, 25 % not
/// idempotent, 4 % paused.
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
        let kind = if rng.chance(25) {
            Kind::NotIdempotent
        } else {
            Kind::Idempotent
        };
        let paused = rng.chance(4).then(|| "schema change pending".to_string());
        steps.push(StepDef {
            id,
            kind,
            needs: needs.into_iter().collect(),
            paused,
            command: vec![],
        });
    }
    (steps, failing)
}

/// One store seen by several simulated processes.
#[derive(Clone, Default)]
pub struct Shared(pub Rc<RefCell<MemStore>>);

impl Store for Shared {
    fn lease(&mut self, holder: &str, now: u64, ttl: u64) -> Result<Option<u64>, StoreError> {
        self.0.borrow_mut().lease(holder, now, ttl)
    }
    fn release(&mut self, holder: &str, epoch: u64) -> Result<(), StoreError> {
        self.0.borrow_mut().release(holder, epoch)
    }
    fn read_after(&mut self, after: u64) -> Result<Vec<Event>, StoreError> {
        self.0.borrow_mut().read_after(after)
    }
    fn append(&mut self, epoch: u64, after: u64, events: &[Event]) -> Result<(), AppendError> {
        self.0.borrow_mut().append(epoch, after, events)
    }
    fn submit(&mut self, request: &RunRequest) -> Result<(), StoreError> {
        self.0.borrow_mut().submit(request)
    }
    fn requests_after(&mut self, after: u64) -> Result<Vec<(u64, RunRequest)>, StoreError> {
        self.0.borrow_mut().requests_after(after)
    }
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
    /// Effects: for an idempotent step, the run that last wrote it; for the others, how often they were applied.
    pub written: BTreeMap<String, String>,
    pub appended: BTreeMap<String, u32>,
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

    fn running(&self) -> Vec<Key> {
        self.tasks
            .iter()
            .filter(|(_, (_, t))| *t == Task::Running)
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// One running attempt finishes: its effect, then its outcome (a planted failure has no effect).
    pub fn progress(&mut self, rng: &mut Rng) {
        let running = self.running();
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
        for key in self.running() {
            let kind = self.tasks[&key].0;
            if !self.failing.contains(&key.step) && rng.chance(40) {
                self.effect(&key, kind);
            }
            self.tasks.insert(key, (kind, Task::Lost));
        }
    }
}

impl Executor for World {
    fn start(&mut self, key: &Key, step: &StepDef) -> Result<(), ExecError> {
        if self.tasks.contains_key(key) {
            return Ok(());
        }
        for up in &self.needs[&key.step] {
            if !self.completed.contains(up) {
                self.violations
                    .push(format!("{} started before {up} completed", key.text()));
            }
        }
        if step.kind == Kind::NotIdempotent
            && self
                .tasks
                .keys()
                .any(|k| k.run == key.run && k.step == key.step)
        {
            self.violations.push(format!(
                "{}: a second attempt of a step that is not idempotent",
                key.text()
            ));
        }
        self.tasks.insert(key.clone(), (step.kind, Task::Running));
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
    pub outages: u64,
    /// Processes that crashed after writing a plan and before starting all of its attempts.
    pub torn: u64,
    pub interrupted: u64,
    pub retried: u64,
}

impl Stats {
    pub fn add(&mut self, o: &Stats) {
        self.ticks += o.ticks;
        self.crashes += o.crashes;
        self.fenced += o.fenced;
        self.deaths += o.deaths;
        self.takeovers += o.takeovers;
        self.outages += o.outages;
        self.torn += o.torn;
        self.interrupted += o.interrupted;
        self.retried += o.retried;
    }
}

/// One scenario. Returns the violated invariants, if any.
pub fn scenario(seed: u64, n: usize) -> Result<Stats, String> {
    let mut rng = Rng::new(seed);
    let (steps, failing) = graph(&mut rng, n);
    let store = Shared::default();
    let mut world = World {
        failing: failing.clone(),
        ..World::default()
    };
    world.needs = steps
        .iter()
        .map(|d| (d.id.clone(), d.needs.clone()))
        .collect();
    let max_attempts = 3;
    // Sometimes the two processes end up with one holder string (two containers, each pid 1, started in the same
    // millisecond, with one configured name): the worst case, which only the compare-and-append fence separates.
    let names = if rng.chance(30) {
        ["a", "a"]
    } else {
        ["a", "b"]
    };
    let mut incarnation = [0u64; 2];
    let holder = |i: usize, inc: u64| {
        if names[0] == names[1] {
            names[i].to_string()
        } else {
            format!("{}-{inc}", names[i])
        }
    };
    let pools = [1 + rng.below(6) as usize, 1 + rng.below(6) as usize];
    let sched = |i: usize, inc: u64| Scheduler {
        holder: holder(i, inc),
        ttl: 5,
        pool: pools[i],
    };
    let mut journals = [Journal::new(store.clone()), Journal::new(store.clone())];
    let mut stats = Stats::default();
    let mut now = 0u64;
    let mut paused: Option<(usize, Plan)> = None; // a process stopped between deciding and performing
    let mut alive = [true, true];
    let mut last_epoch = 0;

    let run = format!("r{seed}");
    store
        .clone()
        .submit(&RunRequest {
            run: run.clone(),
            steps: steps.clone(),
            max_attempts,
        })
        .map_err(|e| e.to_string())?;

    let limit = 20_000;
    let finished = |store: &Shared| {
        fold(&store.0.borrow().events)
            .ok()
            .and_then(|s| s.runs.get(&run).map(|r| r.finished.is_some()))
            .unwrap_or(false)
    };
    while stats.ticks < limit && !finished(&store) {
        stats.ticks += 1;
        now += rng.below(2);
        store.0.borrow_mut().down = false;
        match rng.below(100) {
            0..=1 => {
                // A process crashes; it comes back later with nothing in memory.
                let i = rng.below(2) as usize;
                alive[i] = false;
                journals[i] = Journal::new(store.clone());
                incarnation[i] += 1;
                if matches!(paused, Some((p, _)) if p == i) {
                    paused = None;
                }
                stats.crashes += 1;
            }
            2..=5 => alive[rng.below(2) as usize] = true,
            6 => {
                world.die(&mut rng);
                stats.deaths += 1;
            }
            7..=9 => now += 6, // a long pause: leases run out
            10 => {
                store.0.borrow_mut().down = true; // the store is away for this tick
                stats.outages += 1;
                let i = rng.below(2) as usize;
                let _ = sched(i, incarnation[i]).tick(&mut journals[i], &mut world, now);
            }
            11..=34 => world.progress(&mut rng),
            35..=39 => {
                // A paused process wakes up and performs what it decided, perhaps long ago.
                if let Some((i, plan)) = paused.take() {
                    match sched(i, incarnation[i]).perform(&plan, &mut journals[i], &mut world) {
                        Ok(Tick::Fenced) => stats.fenced += 1,
                        Ok(_) => {}
                        Err(JournalError::Store(_)) => {}
                        Err(e) => return Err(format!("seed {seed}: {e}")),
                    }
                }
            }
            _ => {
                let i = rng.below(2) as usize;
                if !alive[i] || matches!(paused, Some((p, _)) if p == i) {
                    continue;
                }
                let s = sched(i, incarnation[i]);
                match s.decide(&mut journals[i], &mut world, now) {
                    Ok(Ok(plan)) => {
                        if plan.epoch != last_epoch {
                            stats.takeovers += 1;
                            last_epoch = plan.epoch;
                        }
                        if paused.is_none() && rng.chance(10) {
                            paused = Some((i, plan));
                        } else if !plan.starts.is_empty() && rng.chance(8) {
                            // Writes the plan, starts some of its attempts, and crashes.
                            if journals[i]
                                .append_at(plan.epoch, plan.after, &plan.events)
                                .is_ok()
                            {
                                let n = rng.below(plan.starts.len() as u64) as usize;
                                for (key, step) in &plan.starts[..n] {
                                    let _ = world.start(key, step);
                                }
                            }
                            alive[i] = false;
                            journals[i] = Journal::new(store.clone());
                            incarnation[i] += 1;
                            stats.torn += 1;
                        } else {
                            match s.perform(&plan, &mut journals[i], &mut world) {
                                Ok(Tick::Fenced) => stats.fenced += 1,
                                Ok(_) => {}
                                Err(e) => return Err(format!("seed {seed}: {e}")),
                            }
                        }
                    }
                    Ok(Err(_)) => {}
                    Err(e) => return Err(format!("seed {seed}: {e}")),
                }
            }
        }
    }

    let events = store.0.borrow().events.clone();
    let s = fold(&events).map_err(|e| format!("seed {seed}: the log does not fold: {e}"))?;
    let r = s
        .runs
        .get(&run)
        .ok_or_else(|| format!("seed {seed}: the run was never created"))?;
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
                    Kind::Idempotent if world.written.get(&d.id) != Some(&run) => {
                        errors.push(format!("{} succeeded without its effect", d.id))
                    }
                    Kind::NotIdempotent if world.appended.get(&d.id) != Some(&1) => {
                        errors.push(format!(
                            "{} succeeded with {:?} effects",
                            d.id,
                            world.appended.get(&d.id)
                        ))
                    }
                    _ => {}
                }
                if failing.contains(&d.id) {
                    errors.push(format!("{} planted to fail, succeeded", d.id));
                }
            }
            StepState::Failed(..) if !failing.contains(&d.id) => {
                errors.push(format!("{} failed, not planted", d.id))
            }
            StepState::Skipped(_) if !upstream_blocked => {
                errors.push(format!("{} skipped with no blocked upstream", d.id))
            }
            StepState::Paused(_) if d.paused.is_none() => {
                errors.push(format!("{} paused, not planted", d.id))
            }
            StepState::Interrupted(a) => {
                stats.interrupted += 1;
                if d.kind == Kind::Idempotent && *a < max_attempts {
                    errors.push(format!("{} interrupted with attempts left", d.id));
                }
            }
            _ => {}
        }
        if d.paused.is_some() && !matches!(st, StepState::Paused(_)) && !upstream_blocked {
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
        if let Event::Lost { key } = e
            && world.poll(key) != Poll::Lost
        {
            errors.push(format!(
                "{} recorded lost, the executor says {:?}",
                key.text(),
                world.poll(key)
            ));
        }
    }
    stats.retried = events
        .iter()
        .filter(|e| matches!(e, Event::Intent { key } if key.attempt > 1))
        .count() as u64;
    if errors.is_empty() {
        Ok(stats)
    } else {
        Err(format!("seed {seed}: {}", errors.join("; ")))
    }
}
