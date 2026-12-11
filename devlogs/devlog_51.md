# Devlog 51 — Governance, data quality and decision records (EKOS RFC 0296)

**Date:** 2026-12-11
**PRs:** none (pushed to main after local gates)
**Branch:** main → main

---

## Summary

lakehouse-docs now writes the data product's part of EKOS RFC 0296. The EKOS side is in EKOS devlog_394: the
source's half of the registers and the review sign-offs as ADRs.

New pages:
- **Data-quality rules:** each rule numbered `DQ-nnn`.
- **Decision records:** one ADR file per decision. The old decisions page now points to the index.
- **Risk and technical-debt registers:** the data product's half.
- **Data classification:** four levels.
- **Data ownership:** a RACI.
- **Metadata management.**

On the Pagila fixture:
- 74 rules: every dbt test exactly once, plus 8 reconciliations and 5 check metrics.
- 9 ADRs.
- 563 links, 0 broken; a second run writes nothing.

---

## EKOS RFC 0296 — governance, quality and decisions

### Problem / motivation

- Classification was binary: PII or not.
- Owners were per project.
- Tests had no dimension, threshold or severity.
- Decisions were one page.
- There was no risk register and no technical-debt register.

### What was built

| Component | Change |
|---|---|
| `lakehouse_docs/governance.py` (new) | `Quality` (DQ rules), `Classification`, the RACI, metadata, ADRs (`collect_adrs`, `adr_pages`), risks and debt pages |
| `lakehouse_docs/pages.py` | `decisions()` removed (now ADR files); `governance.build` after the PII page; a Class column in the data dictionary; links to the new pages |
| `lakehouse_docs/specs.py` | `build` returns the `Processing`, so DQ rules can link to `BR` ids |
| `lakehouse_docs/ids.py` | id kinds `DQ` and `ADR` |
| `lakehouse_docs/project.py` | `Test.warn_if` / `error_if` |
| `lakehouse_docs/config.py` | `Person.scope` / `raci`; `[governance]` (`default-class`, `classification`, `severity`) |
| `crates/lakehouse-ext/src/docs.rs` | `governance.py` embedded |
| `tests/test_governance.py` (new) | 10 tests |
| `README.md`, `lakehouse-docs.toml.example` | the new pages and settings |

### Implementation details worth remembering

- **One rule per test.**
  - A rule's subject is `test:<model>:<column>:<describe()>`.
  - A second identical test gets `#2`, so each test still appears once.
  - Singular tests are found under `dbt/tests/`, outside `generic/`.
- **Business or technical.**
  - A test is *business* when a BR's `checked` list holds it, when it comes from application code, or when it has
    a description and no `ekos_rule`.
  - Every singular test is business too.
- **Platform ADRs keep their old numbers.** ADR-001 to ADR-006 are claimed in their old order on the first run.
  Everything else is reserved in sorted order after them.
- **Classification of silver and gold columns.** A column takes the highest class of its lineage roots. So a
  hashed email in silver is Restricted, like its source.

### Decisions

- **Classification overrides are written in `lakehouse-docs.toml`, with a reason.**
  - The RFC wanted them as ledger review decisions.
  - lakehouse-docs does not read the ledger. Ledger overrides are a TODO follow-up.
- **Default RACI letters for two role names.** A *Data owner* is Accountable and a *Technical owner* Responsible.
  These are the roles the example configuration already used, so existing configurations get a filled RACI.
- **`architecture/decisions.md` is kept as a pointer page,** because Markdown has no redirect. Its title differs
  from the new index's, so the wiki publishers do not see a duplicate.

---

## Knowledge Captured

- **Tests need Python 3.12.** The system `pytest` here is Python 3.10, which has no `tomllib`. Run:
  `uv run --no-project --python 3.12 --with-requirements requirements.txt --with pytest --with responses python -m pytest`.
- **ADR file names include the title,** cut at 64 characters. A shorter cut made two load-pattern names end in a
  half word.

---

## Files Changed

| File | Change summary |
|---|---|
| `tools/lakehouse-docs/lakehouse_docs/governance.py` | new |
| `tools/lakehouse-docs/lakehouse_docs/{pages,specs,ids,project,config}.py` | see above |
| `tools/lakehouse-docs/tests/test_governance.py` | new |
| `tools/lakehouse-docs/README.md`, `lakehouse-docs.toml.example` | documented |
| `crates/lakehouse-ext/src/docs.rs` | embeds `governance.py` |
| `Cargo.lock` | EKOS bumped |
