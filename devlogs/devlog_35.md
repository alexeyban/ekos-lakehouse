# Devlog 35 — Any database engine as a translator source (EKOS RFC 0280, S4)

**Date:** 2026-12-07
**PRs:** none (direct to `main`); EKOS devlog_378 (RFC 0280)
**Branch:** `main`

---

## Summary

Both translators read a table only when its connection was PostgreSQL (`catalog::is_postgres`). That refused MySQL,
SQL Server and Oracle reads, including Oracle, which the lakehouse itself lands. Now:

- a **source map** binds connections to lakehouse plans: the project's own plan for its own engine, and others
  through `[[extensions.lakehouse.etl-sources]]`;
- **one engine type** (`etl-rel::SqlEngine`) replaces the two per-tool dialect functions;
- the PostgreSQL rewriter became **`source_sql.rs`**, a whitelist per engine. Every allowed difference was run on
  the real engine against its Trino rewrite.

That execution test also found **two bugs in the PostgreSQL rules shipped in RFC 0204** (`concat`, `greatest` /
`least`) and a third that all engines share (`rtrim` and tabs).

| Number | S3 | S4 |
|---|---|---|
| Pentaho translated, native | 2 071 / 5 860 (35 %) | **3 562 / 6 802 (52 %)** |
| Pentaho translated, PostgreSQL mode | 3 452 / 6 724 | unchanged |
| MARLO-BI, native | 19 / 1 440 (1.3 %) | **808 / 1 440 (56 %)** |
| CGIAR · breadboard · rir-gov-bg, native | 145 · 83 · 25 | 271 · 575 · 89 |
| Pentaho enabled gold · silver models, native | 58 · 887 | **263 · 1 484** |
| Talend enabled gold · silver models | 46 · 360 | **48 · 383** |
| Talend translated components | 2 048 / 3 520 | unchanged (a source's fidelity was never decided by its engine) |
| `dbt parse` | 99/99 · 13/13 · 13/13 | unchanged |
| `compare` | — | no regression |

Step totals rise (5 860 → 6 802) because steps behind a refused read now reach their own first problem.

---

## What was built

| Piece | Where |
|---|---|
| `SqlEngine` (`named`, `parser`, `lakehouse`, `integer_division_truncates`, `folds_lower`, `compares_text_without_case`), `Connection::engine()` | `etl-rel/src/engine.rs`; `kettle-rel::source::dialect` and `talend-rel::sql::dialect` delegate to it |
| `SourceMap`, `Binding`, `ConnectionMatch`, `ExtraSource`, `collisions()`, `source_question`, `collation_question` | `etl-dbt/src/catalog.rs` |
| `to_trino(engine, sql, resolve)`: shared core plus per-engine function tables, renames, rewrites and refusals | `etl-dbt/src/source_sql.rs` (was `pgsql.rs`) |
| `Settings.sources` for both translators; questions for an unmapped connection and one collation question per source | `pentaho-dbt`, `talend-dbt` |
| Talend: a rewritten source node becomes `rewritten`, with the rewrite's notes | `talend-dbt::translate_job` |
| `[[extensions.lakehouse.etl-sources]]` (`connection` or `engine` + `database`, `lock`), refused on a mismatch or a silver-model collision | `lakehouse-ext/src/settings.rs` |
| One synthetic source per engine a package reads | `tools/corpus-eval/src/synth.rs` (`Sources`, `Synth`) |
| Live execution test | `etl-dbt/tests/source_sql_live.rs` |

### The live test

`EKOS_RFC0280_TRINO_URL` points at a Trino with `mysql`, `sqlserver`, `postgresql` and `memory` catalogs, on
throwaway MySQL 8.4, SQL Server 2022 and PostgreSQL 16 servers. The same rows go into each engine and into
`memory`. Trino's **`system.query` table function** hands the original text to the source engine unchanged, so
the source side runs with the engine's own semantics, and a single Trino client runs both sides. Each case is
`Same`, `Differs` (the evidence behind a note or a question) or `Refused` (a construct the test showed to
differ, now refused).

Result: 17 same, 3 differ (the collation cases), 7 refused. Oracle is reported «not run».

| Found by the test | Engines | Now |
|---|---|---|
| `concat` skips NULL arguments in PostgreSQL; Trino returns NULL | PostgreSQL (RFC 0204's list) | each argument wrapped in `coalesce(…, '')` |
| `greatest` / `least` skip NULL arguments in PostgreSQL | PostgreSQL (RFC 0204's list) | refused |
| One-argument `rtrim` / `ltrim` strip tabs in Trino, only spaces elsewhere | all, and the `LEN` rewrite | written `rtrim(x, ' ')` |
| `CONVERT(INT, 1.50)` = 1 in SQL Server, `CAST(… AS INTEGER)` = 2 in Trino | SQL Server | casts to an integer type refused |
| `7 / 3.0` = 2.3333 in MySQL, 2.333333 in Trino | MySQL, Oracle (by the same rule) | every `/` refused where the engine's division is not Trino's |
| `INSTR('ABC', 'b')` = 2 in MySQL (collation), `strpos` = 0 | MySQL | `instr` / `locate` refused |
| `s = 'abc'` also matches `'ABC'` | MySQL, SQL Server | the query is `rewritten` with a note; one question per source |

---

## Implementation details worth remembering

- **Functions the walker writes carry a marker** (`ekos_fn_`). The walk then accepts them on the way down (a
  renamed `coalesce`, the `length` / `rtrim` of a rewritten `LEN`), and the marker is removed from the printed
  SQL. Without it, the visitor walks into the replacement and refuses it as unlisted.
- **Backticks and brackets** are rewritten on the printed text, by re-tokenising it in the source dialect.
  sqlparser 0.53's `VisitorMut` does not visit identifiers.
- **`LIMIT … OFFSET`** is refused for every engine. Trino wants `OFFSET` before `LIMIT`, and the printer writes it
  after. The PostgreSQL walker let it through before.
- **`TOP n`** becomes `LIMIT n` only without `PERCENT`, `WITH TIES` or a `LIMIT` of its own.
- **A run-time value** folded from Talend Java (`'{{(String)globalMap.get("lastEtlTime")}}'`) is refused before
  parsing: Jinja reads it as an expression and the package stops passing `dbt parse`. Until now, MySQL kept such
  queries from being rewritten at all. The harness also skips tables whose *name* is such a value.
- **Snowflake and H2** get only the shared core (no function of their own, `/` refused); any other engine is
  refused by name. The first scoreboard refused Snowflake outright and lost fixture E's ELT models, which read
  tables the package itself writes through a Snowflake connection.
- **Unknown-connection messages changed** to «connection `X` (SQL Server db) is not mapped to a lakehouse source».
  Only the AdventureWorks golden manifest moved (SQL Server and MySQL); the samples and bench-gold are
  byte-identical.

## Decisions

- **Bindings match by name first.** A Kettle database name is often `${ORI_DBNAME}`, known only at run time; a
  connection name is always known.
- **Two sources that land one silver model name are refused, never renamed.** Silver model names are what the
  lakehouse deploys. The cost shows on breadboard: JD Edwards tables (`F0005`, …) are read through both Oracle
  and SQL Server connections. The harness keeps each table with the first engine, so the other engine's readers
  stay gaps (575 native against 664 in PostgreSQL mode). **Follow-up:** silver model names that include the
  source when two sources hold one table.
- **The EKOS dialect plugins are not used** (RFC 0280 §3). They do DDL preprocessing; the walker needs
  sqlparser's AST and the meaning of each function.

---

## Knowledge Captured

- **Trino's `system.query` table function** is the cheapest honest oracle for «does my rewrite mean what the
  source meant». The source engine runs its own text, and one client reads both results. MySQL needs table names
  qualified with the database (`rfc0280.t`), or it reports «No database selected». A catalog's
  `connection-url` must not name a MySQL database.
- **Created through Trino, a SQL Server database takes the server's default collation** (`SQL_Latin1_General_CP1_CI_AS`).
  A MySQL 8.4 table takes `utf8mb4_0900_ai_ci`. Both compare case-insensitively.
- **Trino's `rtrim(x)` strips all whitespace**, tabs and line breaks included. PostgreSQL, MySQL and SQL Server
  strip spaces only, and `rtrim(x, ' ')` is the faithful form.
- **The anti-invention gate disables a rewritten MySQL query** that names a column only in its `WHERE` clause, when
  the synthetic plan holds only the columns jobs output. That is 45 gate hits on REPORTING_ETL: a harness
  artefact, because a real plan comes from the catalog.
- **Gold models with no column of known type print `SELECT  FROM …`** and the Trino gate disables them: 31 on
  breadboard. PostgreSQL mode shows the same pattern (37). This is older than this change, and it now shows in
  native mode.

---

## Files Changed

| File | Change |
|---|---|
| `crates/etl-rel/src/engine.rs` (new), `lib.rs`, `Cargo.toml` | `SqlEngine`, `Connection::engine()` |
| `crates/kettle-rel/src/source.rs`, `crates/talend-rel/src/sql.rs` | dialect and engine rules from `SqlEngine` |
| `crates/etl-dbt/src/catalog.rs` | source map, bindings, collisions, questions; `is_postgres` removed |
| `crates/etl-dbt/src/source_sql.rs` (was `pgsql.rs`) | per-engine whitelist walker |
| `crates/etl-dbt/tests/source_sql_live.rs` (new), `Cargo.toml` | execution test (dev-dependency on `ekos-lakehouse-trino`) |
| `crates/pentaho-dbt/src/lib.rs`, `source_sql.rs` (was `pgsql.rs`), `tests/translate.rs`, `tests/golden/adventureworks.txt` | sources, questions, engine-aware rewrite; test for a bound SQL Server connection |
| `crates/talend-dbt/src/lib.rs`, `tests/translate.rs`, `tests/fixtures.rs` | same for Talend; test for a bound MySQL input |
| `crates/lakehouse-ext/src/settings.rs`, `pentaho_cmd.rs`, `talend_cmd.rs` | `etl-sources` |
| `tools/corpus-eval/src/{synth,pentaho,talend}.rs`, `README.md`, `scoreboard.json` | one synthetic source per engine; numbers |
