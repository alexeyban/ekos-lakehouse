# Devlog 64 — The native engine, first part: `ekos-lake query` (EKOS RFC 0308 P4.5)

**Date:** 2026-12-19
**Branch:** main

## Summary

RFC 0308–0311 were accepted and the engine has its skeleton: three crates, a catalog trait with two
implementations, the commit rules, append and replace, a read path that takes only queries, and a reader the
control plane can use for reconciliation. No command of `ekos-lakehouse` uses it yet.

| Crate | What |
|---|---|
| `lakehouse-engine` | everything that names an iceberg-rust or DataFusion type: `catalog` (REST, embedded SQLite), `commit`, `write`, `session`, `functions`, `text`, `config` |
| `ekos-lake` | the binary: `query` and `session` (JSON lines), configured by `lake.toml` |
| `lake-client` | `NativeReader` (an `EngineReader`) and DataFusion's canonical form; links neither library |

## Tests

- Offline: 18, on a temporary directory and the embedded catalog. The conformance kit runs through the binary.
- Three defects were planted (the query guard off, every change staged again after a conflict, a lost answer taken
  for a failure) and each was caught by its own test.
- Live (`EKOS_LAKE_LIVE=1`, stack up): written through Polaris, read by Trino, 64 row checksums equal, plain and
  partitioned.

## Knowledge Captured

- **After a conflict only an append may simply retry.** A merge or a replace was computed without the rows another
  writer appended; retrying it can duplicate keys or drop rows. RFC 0308 §4.2 was corrected.
- **A lost answer is not a failure.** The table's snapshots say whether the commit happened.
- **Trino's protocol cuts a timestamp to milliseconds for our client** unless the SQL casts it to text. Generated
  statements cast; a new one that reads a timestamp must too.
- An async closure that borrows its arguments is not provably `Send` inside `async_trait`: the sign-in-again
  wrapper is a macro.
- ekos-cdc's PostgreSQL and SQL Server snapshots hold a whole table's rows in memory before sending any
  (`simple_query`, `into_first_result`). The shared `TableReader` must stream.
