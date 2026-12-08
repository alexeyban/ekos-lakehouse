# Devlog 38 — Talend coverage: generic JDBC, custom routines, multi-statement SQL (EKOS RFC 0283, S7)

**Date:** 2026-12-08
**PRs:** none (direct to `main`); EKOS devlog_381 (RFC 0283), EKOS `bcbe5166` (catalogue)
**Branch:** `main`

---

## Summary

The three Talend causes the completion plan named (C3–C5) are translated. oVirt's data warehouse, whose 240
generic JDBC components were all gaps, goes from **81 to 339 of 390 components (21 % → 87 %, bar 70 %)**. No
multi-statement component is left a gap (55 before), and no custom routine call says "not in the catalogue" (109
before): each routine either inlines or names why it cannot. The Talend corpus total goes from 2 048 to
**2 368 of 3 521**. `compare` finds no project worse, and `dbt parse` is still 99/99 Talend and 13/13 for both
Pentaho modes. The fixture round-trip pins are unchanged.

Every lowered routine and system function is checked by execution: the corpus's own routine source runs in a
JDK 17 container with no network, the SQL runs in Trino, and all 58 values over 10 calls are equal.

---

## What was built

| Piece | Where |
|---|---|
| `tJDBC*` classified as database components; `jdbc_engine(url, driver)` from the URL's sub-protocol or the driver class | EKOS `crates/talend/src/catalogue.rs`, `job.rs` (pin moved to `bcbe5166`) |
| The engine of a JDBC component whose URL is a context variable: folded over the default context, model at most `rewritten` with the note; no engine → a gap naming the URL | `talend-rel/src/lower.rs` (`engine`, `jdbc_without_engine`) |
| A query with no table name carries its connection: the tables it names (CTEs left out) | `lower.rs` (`query_tables`) |
| Several statements in one `tDBRow`: one `Op::Statement` each, in order, "statement i of n"; `ANALYZE`/`VACUUM` dropped before parsing at tokenizer `;`; an unread `SELECT` dropped; the first failing statement named | `lower.rs` (`statement`, `statement_op`, `without_maintenance`) |
| Routine inliner: method reader (comments and literals aware), overloads by argument kind, symbolic execution of guards / locals / reassignment / literal-flag branches, rethrowing `try`, same-class calls, `Calendar` → `date_trunc`, `FastDateParser` + UTC → `TalendDate.parseDate`, `new Date(d.getTime() + Math.round(x))` → millisecond `date_add` with `floor(x + 0.5)`, round to the second; a non-scalar return type named | `talend-rel/src/routine.rs`, `expr.rs` (`inline_op`) |
| `StringHandling.CHANGE` / `EREPLACE` only with literals free of regex characters; `Integer.toString`, `Mathematical.INT`; named gaps for `Float.parseFloat`, `StringHandling.COUNT`, `TalendDate.getDate` | `expr.rs` |
| `Func::IsNan` (`is_nan`) | `etl-expr/src/expr.rs` |
| Tests: JDBC, statements | `talend-rel/tests/coverage.rs` |
| Java vs Trino differential suite (`EKOS_RFC0283_JAVA=1`, `EKOS_TRINO_URL`, `EKOS_CORPUS_DIR`) | `talend-rel/tests/routines_live.rs` |

---

## Implementation details worth remembering

- **Inline at the Java level, lower once.** The inliner substitutes the caller's argument expressions for
  parameters and returns one `JExpr`, guards as ternaries. The existing expression lowering then handles it in
  the caller's scope, so a routine uses exactly the catalogue every other expression uses. Its own operations are
  calls on the class `routines.#ekos`: `#` cannot appear in a Java identifier, so no project class can collide.
- **Overloads need argument kinds.** `NetCDFUtils.addDays` has two 3-argument forms, `(Date, Double, boolean)` and
  `(String, String, Double)`. A literal's kind decides: a string first argument, a boolean third. Ambiguity is a
  gap that says so, never a guess.
- **Symbolic execution handles reassignment.** `resultMillis = Math.round(resultMillis/1000.0)*1000` under
  `if (nearestSecond)` is followed when the flag is a literal at the call; when it is a column, the gap says the
  branch is known only at run time.
- **Two copies of one routine can differ.** AODN ships `ArgoUtils.parseArgoDate` in 59 projects; the two in `ARGO`
  wrap it in a `try` that prints and returns null. That is not the same function, so the inliner refuses it there
  and inlines it elsewhere.
- **The differential suite needs no Talend jar.** The routines compile alone. The one stand-in is
  `routines.system.FastDateParser`, a cache of `SimpleDateFormat` for these patterns. The JVM runs in UTC, as the
  plan runs jobs; Trino's session is UTC.
- **Maintenance statements must go before parsing.** sqlparser reads `ANALYZE` only in Hive's `ANALYZE TABLE t`
  form, so PostgreSQL's `ANALYZE t` failed the whole component. They are removed at top-level `;` found by the
  tokenizer, which keeps a `;` inside a literal.

---

## Decisions

- **The plan's C4 bar was replaced (owner, 2026-12-08).** "A body that is one return expression" covers 3 of the
  corpus's 53 custom methods. The guarded reader plus recognisers covers the bodies behind the gaps.
- **The engine of a context URL comes from its default (owner).** The note travels with the model; the
  alternative, requiring configuration, would have left oVirt untranslated.
- **No `real` type was invented for `Float.parseFloat`.** A double rounds differently from Java's float, so the 8
  uses stay a named gap until `etl-expr` has the type.

---

## Knowledge Captured

- **A database input with a query and no table name read through no connection.** Its source SQL fell back to
  PostgreSQL rules and the project's own lakehouse source. Three MySQL queries in Getting Started were rewritten
  as PostgreSQL; they now carry MySQL's collation note. AODN's generic `tDBInput` views were refused as "read
  through no connection"; one project's 12 gold models are enabled now.
- **`StringHandling.CHANGE` is `String.replaceAll`**, a regular expression, not a plain replace. Read Talend's
  system routine sources in the corpus (`code/routines/system/`) before mapping one.
- **Trino casts text to integer and real through surrounding whitespace**, as Java's `parseFloat` does (and as
  `Integer.valueOf` does not).
- **oVirt's JDBC URLs are context defaults** (`jdbc:postgresql://localhost:5432/engine`). Without the fold, 240
  components were "unknown". The remaining oVirt gaps are `tContextLoad` (33, S9), the logging catchers (9),
  `TalendDate.getDate` (2) and one each of `StringHandling.COUNT`, a `SimpleDateFormat` run-time value,
  `tContextDump`, `tJDBCSP`, `tJavaRow`, a `tMap` join key and `tRunJob`.

---

## Files Changed

| File | Change summary |
|---|---|
| `crates/talend-rel/src/lower.rs` | JDBC engine and note, query tables with connection, multi-statement split, maintenance removal |
| `crates/talend-rel/src/routine.rs` | method reader, inliner, recognisers, tests |
| `crates/talend-rel/src/expr.rs` | inline dispatch and operations, `CHANGE`/`EREPLACE`, `INT`, `toString`, named gaps |
| `crates/talend-rel/tests/coverage.rs`, `routines_live.rs` | new |
| `crates/etl-expr/src/expr.rs` | `Func::IsNan` |
| `Cargo.toml`, `Cargo.lock`, `crates/talend-rel/Cargo.toml` | `ekos-talend` pin `bcbe5166`; trino dev-dependency |
| `tools/corpus-eval/scoreboard.json` | rerun |
| `README.md` | Talend coverage paragraph |
