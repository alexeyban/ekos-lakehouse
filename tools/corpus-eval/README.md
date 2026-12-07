# corpus-eval — the translator corpus harness (EKOS RFC 0278)

Every change to the Talend and Pentaho translators is measured on the same third-party projects:
25 public projects plus EKOS's Talend fixtures B–E, pinned by commit in `corpus.toml`. They are
fetched, never vendored; `scoreboard.json` holds counts, folded gap reasons and table names only.

```bash
# once: the corpus and a dbt with the Trino adapter (both under the git-ignored .local/)
scripts/corpus-fetch.sh .local/corpus
uv venv --python 3.12 .local/dbt && VIRTUAL_ENV=.local/dbt uv pip install dbt-trino==1.11.0
export EKOS_CORPUS_DIR=$PWD/.local/corpus EKOS_DBT=$PWD/.local/dbt/bin/dbt

# before each push that touches a translator
cargo run --release -p ekos-lakehouse-corpus-eval -- scoreboard --out .local/out --write .local/scoreboard.json
cargo run --release -p ekos-lakehouse-corpus-eval -- compare tools/corpus-eval/scoreboard.json .local/scoreboard.json
cp .local/scoreboard.json tools/corpus-eval/scoreboard.json   # commit it with the change; explain moves in the devlog
cargo test -p ekos-lakehouse-corpus-eval                       # the dbt parse gate (corpus when EKOS_CORPUS_DIR is set)
```

| Subcommand | Does |
|---|---|
| `scoreboard` | every corpus project → read, synthetic plan, translate, `dbt parse` → `scoreboard.json` (`--only a,b`, `--no-dbt`, `--out` writes each package as the repository a run deploys) |
| `talend <dir>` / `pentaho <dir> [--pg-mode]` | one directory outside the list, one JSON line per project |
| `rootcause <out>` | Pentaho root causes vs cascades of the reports under `<out>` |
| `dbt-parse <out>` | `dbt parse` of every package under `<out>` |
| `compare <old> <new>` | exit 1 when a project is missing, panics, reads or translates less, enables fewer models, or stops passing `dbt parse` (a package that failed `dbt parse` and passes now: fewer models or translated components are listed, not failed — the old counts were models dbt refused) |

`--pg-mode` (and the `pentaho-pg/…` rows) treat every connection as PostgreSQL, in memory. Since RFC 0280
native mode binds one synthetic lakehouse source per engine a package reads (`synth.rs`); pg mode stays as a
reference — it reads MySQL text as PostgreSQL, so it can be below native (MARLO-BI 609 vs 808) as well as above
(breadboard: a table read through two engines lands in one synthetic source only, as `etl-sources` requires).

`known-dbt-parse-failures.txt` lists the corpus packages that do not parse. Empty since S2 (every corpus
package parses); the gate fails on an unlisted failure and on a listed package that parses: the list only shrinks.
