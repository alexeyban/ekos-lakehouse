# Devlog 78 — rivers run on the iDempiere graph; RFC 0312–0314 accepted (EKOS Phase 5, P5.1 follow-up)

**Date:** 2026-12-22
**Branch:** main

## Summary

The owner accepted EKOS RFC 0312–0314 (ekos-flow) and allowed running rivers, the most complete of the four
candidate orchestrators that P5.1 could only read. rivers 0.7.2 ran the real iDempiere pipeline graph (1,702 assets,
861 edges) in order, in about 20 s with 8 workers. Killed with SIGKILL and resumed with the same run id, it ran again
up to 45 % of the steps that had already finished, because it records a completion through an in-memory queue. Its
embedded store admits one process. Decision F1 (our own core) stands; swale was not run.

---

## rivers on the iDempiere graph

### Problem / motivation

The Phase 5 plan asks P5.1 to run the iDempiere graph on the candidates, not only to read them. Building a
downloaded crate runs third-party build scripts, so the first pass judged the candidates from their source. With the
owner's consent rivers was installed from its published wheel (`pip install --only-binary=:all:`: no build script
runs) in a fresh virtual environment.

### What was built (`spikes/flow/rivers`)

| File | Does |
| --- | --- |
| `graph.py` | the graph from the pipeline repository as written: one bronze asset per dbt source, silver and gold models with `ref()` / `source()` edges → `idempiere-graph.json` |
| `idem_repo.py` | the graph as a rivers `CodeRepository`; each asset writes `start` / `done` with its pid to an effect log and sleeps `FLOW_STEP_MS` |
| `run.py` | `time` (one run on the embedded store) and `crash` (SIGKILL the run's process group after N s, resume the same run id, K times) |
| `analyse.py` | splits the effect log by attempt: what resume knew, which finished steps ran again |

### Results

- One run: 1,702 of 1,702 in dependency order; 0.93 s to load and resolve; 19.9 s with 8 workers, 20.3 s in one
  process; 235 MB peak; a 33 MB store. With 50 ms of work per step the run still takes 20.3 s: about 12 ms of rivers'
  own time per step is the bound.
- Kill and resume, 8 workers: resume knew 602 of 993 finished steps, then 1,216 of 1,673 (391 and 457 run again);
  other trials 252 / 249 / 314 and 735. In one process: 2–3. Every asset finished, and no step started before its
  upstream finished.
- Two processes on one embedded store: the second retried for 21 s until the first released the lock.

### Decisions

- **F1 stands.** rivers' resume contradicts RFC 0312 §4.1 rule 2 (no scheduler memory is load-bearing) and rule 4 (a
  step that is not idempotent is never re-run automatically); it has no intent record and no notion of idempotency.
  A standby scheduler needs the SurrealDB server (Business Source Licence).
- **swale not run.** The consent named rivers.

---

## Knowledge Captured

- rivers' parallel executor refuses the default in-memory output handler even for assets that return nothing; give
  each asset `io_handler=PickleIOHandler(store=LocalStore(dir))`.
- `RunResult` has `materialized_assets` and `failed_assets`, not `materialized` / `failed` (the repr shows counts).
- The embedded store syncs every write (`sync="every"` in its log), so the lost completions were never written,
  not lost by the disk: the `event writer queue depth high` warning (up to 876) is the queue a kill drops.
- rivers' log lines carry ANSI colour codes even when redirected; strip them before matching (`completed\x1b[0m…=602`
  matched `0` on the first try).
- `materialize(run_id_override=…, resume=True)` is how a crashed run is resumed from the library; it logs
  `Built resume state — skipping completed steps completed=N`.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `spikes/flow/rivers/*` | graph extraction, rivers repository, timing and kill harness, analysis |
| `spikes/flow/README.md` | P5.1 follow-up section with the measurements |
| `devlogs/devlog_78.md` | this file |
