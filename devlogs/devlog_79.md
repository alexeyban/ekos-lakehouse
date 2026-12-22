# Devlog 79 — ekos-flow core: state store, lease, event log, batch scheduler (EKOS RFC 0312, P5.4)

**Date:** 2026-12-22
**Branch:** main

## Summary

The first product code of Phase 5. Three crates turn the P5.2 spike into ekos-flow's core:
- `flow-core`: events, fold, the state store on SQLite and PostgreSQL, the lease, an incremental journal and a scheduler that decides in batches;
- `flow-exec`: the local-process executor;
- `ekos-flow`: the binary, with `serve`, `run` and `status`.

The property test, now with a crash between writing a plan and starting its attempts, holds on 3,000 seeds. Each of four rules makes it fail when removed. The real-process kill test runs against the binary. Batch decisions bring iDempiere's 1,702 steps from 9.8 s of scheduling (spike) to 0.07 s.

---

## P5.4 — crates, binary, state store, event log, lease

### What was built

| Part | Does |
| --- | --- |
| `flow-core::model` | events, step states, `fold` / `apply` / `check`: a transition that does not fit is a `FoldError`, never a panic, and leaves the state unchanged; a run must list its steps in dependency order with unique ids |
| `flow-core::store` | `Store { lease, release, read_after, append(epoch, after, events), submit, requests_after }`; `MemStore` (with `down` for outages); `open(location)` |
| `flow-core::sqlite`, `::postgres` | the same contract: WAL + `synchronous = FULL`; PostgreSQL with the lease row `FOR UPDATE` in every lease change and append; explicit positions, never a sequence |
| `flow-core::journal` | the folded log kept between ticks: reads only what is new, refolds on taking the lease, appends only at the folded length after `check` (rule 6) |
| `flow-core::scheduler` | `decide` (one batch: polls in flight, then intents, skips, pauses and run ends in dependency order, each applied to a scratch copy so later decisions see earlier ones) and `perform` (one fenced append, then starts) |
| `flow-core::sim` | the spike's simulation on the product types: two processes, crashes, pauses between decide and perform, takeovers, identical holder strings, store outages, executor deaths, and a crash after writing a plan with some of its attempts started |
| `flow-exec` | `LocalExecutor`: an attempt is a directory (mkdir is the de-duplication), the step runs in its own process group under an `sh` wrapper that writes pid first and exit code last; lost only when nothing of it is alive |
| `ekos-flow` | `serve`, `run <graph.json>` (submit, then schedule or watch until finished), `status [run] [--json]`; `--state sqlite:… | postgres://…` |

### Implementation details worth remembering

- **Run requests need no lease.** `ekos-flow run` writes a request; whichever process holds the lease turns it into `RunCreated` in its next batch, deduplicated by run id. A client can therefore submit while `serve` runs elsewhere. The inbox is input, not state: the journal's cursor into it only saves work.
- **A batch starts its attempts after the append**, in the same tick. An intent whose start was lost (a crash between the two) is `Starting` with the executor answering `Unknown`, and the next tick starts it.
- **Liveness in the executor** reads `/proc`. The pid file names the wrapper, which leads its process group. An attempt runs while any live process is in that group. Before the pid is written, it runs while any live process names its directory, or while the directory is younger than the grace period (10 s). Killing the wrapper alone used to free a retry while the orphaned command still ran. The executor test now holds this.
- **`process_group(0)` instead of `setsid -f`**: std's safe API. There is no dependency on the `setsid` binary, and the scheduler gets the child handle and reaps it, so no zombies accumulate.

### Results

| Check | Result |
| --- | --- |
| Property test, 3,000 seeds | 317,681 ticks; 6,383 crashes, 15,799 takeovers, 1,238 fenced appends, 3,171 executor deaths, 3,193 store outages, 2,164 torn plans, 3,340 retries, 1,026 interrupted; all invariants hold |
| Store contract | the in-memory store, SQLite and PostgreSQL 16: lease, both fences, release, `read_after`, requests; 4 connections racing to append at one length: exactly one wins in each of 50 (SQLite) and 30 (PostgreSQL) rounds |
| Real-process kill test, 40 seeds × 40 steps | 437 `ekos-flow run` processes started, 394 killed with SIGKILL, 140 step kills (wrapper alone or whole group), 75 attempts lost, 58 retried; every run finished, every invariant held (366 s). Default in `cargo test`: 4 seeds × 20 steps, about 20 s |
| Scheduling cost (executor finishes at once, SQLite) | iDempiere 1,702 steps: 28 ticks, **0.07 s**, slowest tick 5.5 ms, 7 MB (spike 9.8 s; rivers ~20 s); pool 8: 0.47 s. 5,000 steps 0.47 s; 20,002 steps 6.9 s, slowest tick 83 ms, 31 MB |
| Smoke, PostgreSQL | `serve` holding the lease, `run` submitting and watching: a failure skips its downstream with the reason, the paused step names its proposal, the step that is not idempotent ran once |

**Mutations** (600 seeds each):

| Rule removed | Result |
| --- | --- |
| Length fence (epoch only) | 56 failed |
| Retry steps that are not idempotent | 145 failed |
| Downstream of a failure not skipped | 434 failed |
| An intent the executor never received counted lost | 288 failed, once the simulation crashes between writing a plan and starting it; 0 before (the gap is described below) |
| Epoch fence (length only) | passes |
| Start before the intent is written | passes |
| No refold on taking the lease | passes |
| A running attempt the executor forgot is not lost | passes (the simulated executor never forgets) |

### Decisions

- **The epoch fence and intent-before-start stay, though the simulation shows neither is load-bearing for the log's consistency.** The attempt key is deterministic and the executor deduplicates on it, and every decision is made from a prefix of the log. Under those two conditions the length fence alone keeps the log consistent. The epoch fence keeps a deposed scheduler from doing work. Writing the intent first keeps an attempt the log never records from running, which matters once runs can be cancelled.
- **Batching moved the crash point.** The spike's "start" was its own tick, so a crash between intent and start happened naturally. In the product both are in one `perform`, and the first simulation never crashed between them. That left the "a loss is real" rule untested until the torn-plan fault was added.
- **Not in P5.4:** back-off between retries (P5.9), pools beyond one global count and priorities (P5.6), cancel and logs in the trait (P5.10, P5.18), retention of finished runs (P5.6/P5.18).

---

## Knowledge Captured

- A sequence-backed position (`BIGSERIAL`) leaves a gap on a rolled-back insert. A compare-and-append log needs explicit positions, written as `after + i`.
- In PostgreSQL's READ COMMITTED, the `SELECT max(pos)` after `SELECT … FOR UPDATE` on the lease row sees rows committed by whoever held the lock before. Each statement takes its own snapshot, so the row lock plus the length check is enough.
- A test that reuses a store after a lease test must ask for the lease after the last expiry. The race test first asked at time 0, inside a lease the contract left running until 1,261 ms.
- clippy's `zombie_processes` lint fires on `procs.remove(i)` even after `procs[i].wait()`: take the child out first, then kill and wait.

---

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/flow-core/*` | model, stores, journal, scheduler, simulation; tests `property.rs`, `stores.rs`; example `plantime.rs` |
| `crates/flow-exec/*` | local-process executor with its tests |
| `crates/ekos-flow/*` | the binary; `tests/kill.rs` |
| `Cargo.toml` | three workspace members and dependencies |
| `README.md` | Phase 5 row in the roadmap |
| `devlogs/devlog_79.md` | this file |
