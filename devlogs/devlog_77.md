# Devlog 77 — ekos-flow spikes: build or adopt, and a state model that survives SIGKILL (EKOS RFC 0312, P5.1–P5.3)

**Date:** 2026-12-22
**Branch:** main

## Summary

Phase 5 of the Data Platform program replaces the generated Dagster project with ekos-flow, an orchestrator whose
graph is derived from the pipeline repository. Its first two subtasks are spikes, done here in `spikes/flow`, and
they feed EKOS RFC 0312–0314 (proposed, waiting for the owner). P5.1 read the four candidate orchestrators and
proposes building our own core. P5.2 built the state model and broke it on purpose: 3,000 simulated scenarios and
40 runs of real processes killed with SIGKILL hold every invariant, and each check fails when its rule is removed.
The real processes found a bug the simulation had not: two schedulers under one name both wrote.

## P5.1 — build or adopt

| Candidate | Verdict |
| --- | --- |
| rivers 0.7.2 | the most complete; graph in Python modules (the model we leave), state in SurrealDB (Business Source Licence) |
| swale 0.3.0 | close to our design, single author; UTC-only cron, replays every missed firing, partitions required, one writer |
| ironflow 0.3.0 | inactive since May |
| servo → arco | incubating; its own catalog, Delta first |

None was run: building a downloaded crate runs its build scripts, and that was refused. The verdicts come from their
source, documentation and repositories, and say so.

## P5.2 — the state model

### What was built

| Part | What |
| --- | --- |
| `model.rs` | events, the fold, step states; an impossible transition panics |
| `store.rs` | the lease and the log, in memory and on SQLite; appends fenced by epoch and by log length |
| `scheduler.rs` | decide one action from the folded log, perform it; no state between ticks |
| `sim.rs`, `tests/property.rs` | a simulated world with crashes, pauses, lease takeovers, executor deaths; 3,000 seeds |
| `local.rs`, `bin/flowsched.rs`, `bin/killtest.rs` | the same on real processes: steps outlive the scheduler; a harness kills schedulers and steps |
| `bin/plantime.rs` | the cost of re-reading the log each tick |

### Implementation details worth remembering

- An attempt is announced (`Intent`) before the executor is asked for it, and the executor de-duplicates on the key.
  That makes executor fencing unnecessary: an attempt leaves "announced" only after the executor has answered for its
  key, so a deposed scheduler's late start does nothing. The planted fault "no fencing in the executor" passes, and
  that is the reason.
- The local executor starts steps with `setsid -f`, so they belong to init and survive the scheduler, and a finished
  step is reaped (a zombie would look alive in `/proc`).

### Decisions

- Own core (F1, proposed). Compare-and-append in the store, not only epoch fencing. One holder per process.

## Knowledge Captured

- **Epoch fencing does not tell two processes with one holder name apart.** The first real run stopped at its first
  seed: both processes held the lease, both appended `Finished` for one attempt, and from then on every scheduler
  panicked on the log. A duplicate event is not a glitch, it makes the run unrecoverable. Compare-and-append (an
  append names the log length its decision was made from) fixes it for any number of writers.
- **A kill test must give the kill something to hit.** With a step's effect as its last act, kills landed before the
  effect and a planted "retry what is not idempotent" passed. With half the work after the effect it fails 8 of 15
  seeds, two with the effect applied twice. Check the rule as well as its consequence.
- **A property test that only checks safety lets liveness bugs through.** "Treat an attempt the executor never
  received as lost" passed until "a loss is recorded only when the executor really lost it" was added (then 598 of
  600 failed).
- Re-reading the whole log every tick is quadratic: 9.8 s of scheduling for 1,802 assets, 65 s for 5,000. The product
  folds incrementally and decides a batch per tick.
- A planted fault that makes runs never finish makes the simulation spin to its tick limit while re-folding: give it
  a low limit (20,000 ticks; scenarios average about 300).

## Files Changed

| File | Change |
| --- | --- |
| `spikes/flow/` | the spike: model, store, scheduler, simulation, property test, local executor, kill test, timing, README |
