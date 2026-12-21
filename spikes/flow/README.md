# Spikes P5.1–P5.2: ekos-flow, build or adopt, and the state model

Evidence for EKOS RFC 0312–0314 (Phase 5 of the Data Platform program, RFC 0299). Not part of the product and not in
the workspace.

## P5.1 Build or adopt (decision F1)

The four candidates of the Phase 5 plan, read on 21 Dec 2026. **None was run:** building a downloaded crate runs its
build scripts, which is third-party code, so each was judged from its source, documentation and repository. Running
the iDempiere graph on one of them, as the plan asks, needs the owner's consent to that.

| Candidate | Licence | Maturity | What it does | What it lacks against the parity list |
| --- | --- | --- | --- | --- |
| rivers 0.7.2 (PyPI; Rust core in a 117 MB extension module) | Apache-2.0 | 120 stars, 7 contributors, ~530 commits, pushed daily | Assets defined in Python, a Rust planner and scheduler, partitions, schedules, sensors, automation conditions, pools, backfills, a Kubernetes operator, a web UI | **The graph is Python modules loaded as a code location**, the Dagster model this phase leaves: ours is derived from the repository at a commit. **State in SurrealDB** (embedded SurrealKV or a server), which is under the Business Source Licence, not an open-source one. No long-running services (ekos-cdc) as assets. No ledger facts, no pause tied to change proposals |
| swale 0.3.0 (crates.io) | MIT OR Apache-2.0 | one author, 0 stars, 40 downloads; on `taquba` 0.17 (20 stars) | One TOML file per graph, durable task records committed with the scheduler's events, resume without repeating a completed node, pools, retries, a store on a directory or object storage | Cron in **UTC only**; after downtime it **replays every missed firing**; a schedule **requires partitions**; the store has **one writer** (a second refuses the first's writes); no services, no facts, no pause |
| ironflow-orchestrator 0.3.0 | Apache-2.0 | no commit since May 2026, 46 downloads | Single binary, DAG files, SQLite | Inactive; not considered further |
| servo → arco (daxis-io) | Apache-2.0 | "incubating, not production ready"; 11 stars, 67 open issues | Catalog and orchestration on object storage, Delta first; external workers execute tasks | Brings **its own catalog**: overlaps Lakekeeper rather than sitting under it |

**Finding.** As the plan expected, the parts that matter here would be built on top of any of them: the graph derived
from the plan, pause and resume with change proposals, ledger facts, CDC services. The one with the most of the rest
(rivers) brings the two things this phase exists to remove (a Python-defined graph, a non-open-source store). swale's
state model is close to the one below and worth reading, not depending on. **Proposed F1: our own core.**

## P5.2 The state model

`src/model.rs`, `src/store.rs`, `src/scheduler.rs`:

- **The log is the state.** Events are appended; a run's state is a fold over them and is never stored. `fold`
  rejects an impossible transition (a second `Finished`, a start of a step not queued) by panicking, so a test sees it.
- **No state in the scheduler.** Each tick takes the lease, folds the log, decides **one** action and performs it.
  A crash between two ticks, or between deciding and performing, loses nothing written; the rest is decided again.
- **Intent before start.** An attempt is written as `Intent { run, step, attempt }` before the executor is asked to
  start it; the executor de-duplicates on that key. A crash between the two is recovered by asking the executor.
- **Recovery is the normal path.** For an attempt in flight the executor answers unknown (start it), running, done
  (record the outcome) or lost (record the loss). A lost attempt of an idempotent step is retried with the next
  attempt number, up to three; a step that is not idempotent is `Interrupted` and never retried.
- **Downstream** of a failed, interrupted, skipped or paused step is `Skipped` with the reason; a planted pause
  (RFC 0260) is `Paused`.
- **Writes are fenced twice** (found by P5.2, below): by the lease's epoch, and by the log's length when the decision
  was made (compare-and-append).

`src/sim.rs` is a simulated world for property tests: a random graph (3–42 steps; 25 % not idempotent, 8 % planted
to fail, 4 % paused), an executor whose attempts finish, fail, or are lost when it "dies", 40 % of them after their
effect was applied; two schedulers that crash, come back with nothing in memory, let their lease run out, take each
other's over, sometimes share one holder name, and stop between deciding and performing (a long pause) to perform
afterwards. `tests/property.rs` runs 3,000 seeds and checks, for every one:

1. the run finished and every step is terminal; the log folds without an impossible transition;
2. a succeeded step's effect is there; a step that is not idempotent was applied at most once and never had a second
   attempt; nothing started before its upstream steps had completed;
3. a planted failure failed, nothing else did; skips only below a blocked step; planted pauses paused;
4. an idempotent step is interrupted only out of attempts; a loss is recorded only when the executor really lost
   the attempt.

`src/local.rs`, `src/bin/flowsched.rs`, `src/bin/killtest.rs`: the same on real processes. `flowsched` runs on a
SQLite store; steps are `sh` processes started with `setsid -f`, so they outlive the scheduler; an attempt is a
directory named by its key (creating it is the de-duplication), the step writes its own pid, applies its effect
half-way (an idempotent one replaces a file, the others append a line), then its exit code. `killtest` starts
schedulers under three names, SIGKILLs them at random, sometimes runs two at once, kills step processes, and checks the
same invariants against the SQLite log and the files.

`src/bin/plantime.rs` measures the cost of re-reading the log on every tick, on a graph shaped like a generated
lakehouse (sync → bronze → silver → health) through SQLite.

### Results

**Simulation, 3,000 seeds** (14 s): 869,530 ticks, 17,308 scheduler crashes, 39,667 lease takeovers, 5,020 writes
fenced, 8,564 executor deaths, 1,508 retried attempts, 475 interrupted steps; every invariant held.

**Real processes, 40 seeds of 40 steps** (384 s): 411 schedulers started, 360 killed with SIGKILL, 152 step processes
killed, 151 attempts lost, 121 retried; every invariant held.

**Each check can fail.** Faults planted in the source, one at a time:

| Planted fault | Simulation | Real processes |
| --- | --- | --- |
| Retry a step that is not idempotent after a loss | fails | 8 of 15 seeds fail, two with the effect applied twice |
| No epoch fencing of appends | fails (an impossible transition) | — |
| Start a step when its upstream is only in flight | fails | — |
| Count a lost attempt as succeeded | fails | — |
| Treat an attempt the executor never received as lost | fails (598 of 600) once the invariant "a loss is real" was added; the first version of the test passed it | — |
| Skip only below failures, not below interrupted or paused | fails (382 of 600: runs never finish) | — |
| No fencing in the executor | **passes, rightly**: an attempt leaves "announced" only once the executor has answered for its key, so a late start from a deposed scheduler names a key the executor already holds and does nothing. De-duplication by key is enough; an executor needs no fencing token | — |

**What the real processes found that the simulation had not.** The first real run stopped at its first seed: two
`flowsched` processes started under the same holder name both held the lease (same name, same epoch) and both wrote
`Finished` for one attempt. The log then no longer folded, and every scheduler started afterwards panicked on it: one
duplicate made the run unrecoverable. The epoch fences a *different* holder, not a second process with the same
name. Two fixes, both kept: the holder is the process (name, pid, start time), and **every append states the log
length its decision was made from** (compare-and-append), so any two writers are safe whatever they believe about the
lease. The simulation was then given one holder name for both schedulers in 30 % of seeds: 112 of 600 failed before
the fix, none after.

Also from the real processes: a kill nearly always landed before a step's effect while the effect was the step's last
act, so the planted retry fault passed; with half the step's work after its effect, as a load that writes and then
records what it wrote, it fails as above. The harness also checks the rule itself (no second attempt of a step that
is not idempotent), not only its consequences.

**Cost of re-reading the log on every tick** (`plantime`, SQLite, steps finishing at once):

| Graph | Ticks | Scheduling time for the run | Per tick at the start / end |
| --- | --- | --- | --- |
| 202 assets | 405 | 0.4 s | under 0.01 ms |
| 1,802 assets (iDempiere's shape) | 3,605 | 9.8 s | 1.98 / 3.40 ms |
| 5,000 assets | 10,001 | 65.3 s | 4.22 / 9.16 ms |

Quadratic, as expected. The product keeps the folded state in memory and reads only the events after the last one it
folded (refolding from scratch on taking the lease), and decides a batch per tick (every ready intent at once): one
append per ready set instead of per step.

### Running it

```bash
cargo test --release -- --nocapture                         # 3,000 seeds; FLOW_SEEDS=n for more, FLOW_SEED=s to replay one
cargo build --release
./target/release/killtest /tmp/kt 100 40 40                 # 40 seeds of 40 steps, real processes
./target/release/plantime /tmp/plan 900                     # iDempiere's shape: 1,802 assets
```

Mutation check: each of the planted faults in the table above was applied to the source, run, and reverted.
