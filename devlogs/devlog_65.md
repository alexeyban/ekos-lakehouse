# Devlog 65 — Trino's meaning on DataFusion (EKOS RFC 0308 P4.6)

**Date:** 2026-12-19
**Branch:** main

## Summary

The spike built equal silver tables and still found 27 of 53 expressions that answer differently. This closes the
gap: a whitelist dialect (`crates/lake-sql`) and engine functions with Trino's values, types and errors
(`lakehouse-engine/src/trino`). Trino's own answers are recorded and checked without it.

| Recorded from Trino 483 | Result |
|---|---|
| 1,445 result types of `+ - * / %` | all equal |
| 199 expressions: value and type | 198 equal; 1 fails where Trino answers; 0 differ |

Two defects planted (integer overflow wraps, `concat` passed through) were both caught.

iDempiere built again with the dialect from the bronze Trino loaded, compared by Trino (`EXCEPT ALL` both ways, names and
types): silver 849 of 849 tables, gold 4 of 4, the load expressions 849 of 849.

## Knowledge Captured

- **A rule on the text is not enough.** Whether `CAST(x AS bigint)` rounds, or `a / b` truncates, depends on types the
  text does not show. The dialect writes `ekos_*` functions, which see them.
- **Types matter as much as values**: `sum(decimal(10,2))`, `avg`, `a / b` and `row_number()` all come out of DataFusion
  in another type than Trino's, so the column of the table would differ.
- **`DataFrame::schema()` is the schema before coercion.** Take a table's columns from the physical plan.
- Trino's decimal division is SQL Server's rule: scale `max(6, s1 + p2 + 1)`.
- Trino turns a double into a decimal through its shortest text; `trim` removes 25 characters and not U+00A0; `upper('ß')`
  is `ß`.
- sqlparser 0.53 reads no bare `VALUES 1, 2`, and its generic dialect no `FILTER`.
- **A long sum nests.** `a + b + …` becomes one call inside another: sixty terms passed the parser's depth when the
  dialect went through text, and 140 overflow DataFusion on a 2 MB stack. The dialect builds trees, refuses a chain of
  more than 100, and `ekos-lake` runs on 16 MB stacks. The comparison of iDempiere found it; no unit test had.
- A scratch script called `types.py` breaks every Python program started beside it.

## Open

- `ekos_sum` and `ekos_avg` have no grouped accumulator, so many small groups are slower than DataFusion's own.
- Refused in the Pentaho and Talend corpora, by count: snapshots, `UNNEST(sequence(…))`, `parse_datetime`,
  `rtrim(x, y)`, `char(n)`. `cargo run -p ekos-lakehouse-lake-sql --example coverage -- <dir>` lists them.
