import re
import shutil
import subprocess
import tempfile
from pathlib import Path

import pytest

from conftest import FIX
from lakehouse_docs import lineage, project
from lakehouse_docs.generate import generate
from lakehouse_docs.lineage import Node

EXPECTED = [
    "index.md", "business/index.md", "business/glossary.md", "architecture/index.md",
    "architecture/decisions.md", "source/index.md", "source/er-diagram.md",
    "source/tables/public.customer.md", "target/index.md", "target/bronze.md",
    "target/silver/index.md", "target/silver/er-diagram.md", "target/silver/tables/public__payment.md",
    "target/gold/index.md", "target/gold/marts/rentals_by_customer_month.md", "lineage/index.md",
    "lineage/column-lineage.md", "quality/index.md", "quality/reconciliation.md",
    "quality/data-tests.md", "quality/code-quality.md", "quality/health.md",
    "governance/data-dictionary.md", "governance/pii-and-security.md", "operations/runbook.md",
    "operations/sla.md", "operations/schema-changes.md", "operations/changelog.md",
    # EKOS RFC 0293
    "target/conceptual-model.md", "target/logical-model.md", "target/physical-model.md",
    "target/gold/dimensional-model.md", "target/history-strategy.md", "architecture/naming-conventions.md",
]


def test_every_page_is_written(docs):
    for rel in EXPECTED:
        assert (docs / rel).exists(), rel
        assert (docs / rel).read_text().startswith("---\ntitle: ")


def test_internal_links_resolve(docs):
    for page in docs.rglob("*.md"):
        for target in re.findall(r"\]\(([^)#]+\.md)(?:#[^)]*)?\)", page.read_text()):
            assert (page.parent / target).resolve().exists(), f"{page}: {target}"


@pytest.mark.skipif(shutil.which("mmdc") is None, reason="mermaid-cli not installed")
def test_every_mermaid_diagram_renders(docs):
    blocks = [b for p in docs.rglob("*.md") for b in re.findall(r"```mermaid\n(.*?)```", p.read_text(), re.S)]
    assert len(blocks) >= 10
    for b in blocks:
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "a.mmd").write_text(b)
            r = subprocess.run(["mmdc", "-i", f"{d}/a.mmd", "-o", f"{d}/a.svg", "-q"], capture_output=True, text=True)
            assert r.returncode == 0 and (Path(d) / "a.svg").exists(), b[:300] + r.stderr[-300:]


def test_column_lineage_reaches_source_through_every_layer(pipeline):
    p = project.load(pipeline, FIX / "evidence")
    lin = lineage.build(p)
    assert lin.unresolved == []
    roots = lin.roots(Node("gold", "gold__rentals_by_customer_month", "revenue"))
    assert [n.label for n, _ in roots] == ["public.payment.amount"]
    month = lin.roots(Node("gold", "gold__rentals_by_customer_month", "month"))
    assert month[0][0].label == "public.rental.rental_date"
    assert "DATE_TRUNC" in month[0][1][-1].transform
    email = lin.up[Node("silver", "public__customer", "email")][0]
    assert "HMAC_SHA256" in email.transform


def test_column_lineage_matches_upper_case_oracle_names(pipeline):
    """sqlglot's Trino dialect lower-cases identifiers, quoted ones too; an Oracle pipeline's models
    and columns are upper case. Gold must still reach the silver column it reads."""
    p = project.load(pipeline, FIX / "evidence")
    silver = project.Model(
        name="ADEMPIERE__C_ORDER", layer="silver", path="x.sql", sql='select "C_ORDER_ID", "GRANDTOTAL" from t',
        columns=[project.ModelColumn("C_ORDER_ID"), project.ModelColumn("GRANDTOTAL")],
    )
    gold = project.Model(
        name="gold__orders", layer="gold", path="y.sql",
        sql='select sum("C_ORDER"."GRANDTOTAL") as "total"\nfrom {{ ref(\'ADEMPIERE__C_ORDER\') }} as "C_ORDER"',
        columns=[project.ModelColumn("total")], refs=["ADEMPIERE__C_ORDER"],
    )
    p.models[silver.name] = silver
    p.models[gold.name] = gold
    lin = lineage.build(p)
    assert "gold__orders.total: no upstream column" not in lin.unresolved
    [edge] = lin.up[Node("gold", "gold__orders", "total")]
    assert edge.src == Node("silver", "ADEMPIERE__C_ORDER", "GRANDTOTAL")
    assert edge.kind == "parsed"


def test_er_diagram_has_declared_relations(docs):
    er = (docs / "source/er-diagram.md").read_text()
    assert 'public_payment }o--|| public_rental : "rental_id"' in er
    assert "integer customer_id PK" in er
    silver = (docs / "target/silver/er-diagram.md").read_text()
    assert "public__payment }o--|| public__customer" in silver


def test_evidence_shows_up(docs):
    q = (docs / "quality/index.md").read_text()
    assert "6 green, 1 diverged, 1 unverified" in q
    assert "7/8 passed" in q
    assert "❌ fail (1 rows)" in (docs / "target/silver/tables/public__payment.md").read_text()
    assert "schema pending" in (docs / "target/silver/index.md").read_text()


def test_masking_is_reported_from_the_sql(docs):
    pii = (docs / "governance/pii-and-security.md").read_text()
    assert "| `public.customer.email` | email | hmac |" in pii
    assert "| `public.address.phone` | phone | null |" in pii
    assert "⚠️ not masked" in pii


def test_manual_sections_survive_and_reruns_are_noops(pipeline, tmp_path):
    out = tmp_path / "d"
    generate(pipeline, out, FIX / "evidence", None)
    page = out / "source/tables/public.customer.md"
    # An unfilled section waits at the end of the page as a comment (EKOS RFC 0298 §4.5).
    first = page.read_text()
    assert "_Business meaning" not in first
    page.write_text(first.replace("<!-- Business meaning of this table, known quirks, data owner. -->", "Owned by CRM."))
    res = generate(pipeline, out, FIX / "evidence", None)
    assert "Owned by CRM." in page.read_text()
    assert res.written == ["source/tables/public.customer.md"], "the note moves to its place"
    res = generate(pipeline, out, FIX / "evidence", None)
    assert "Owned by CRM." in page.read_text()
    assert res.written == []


def test_no_page_carries_the_day_it_was_generated(docs):
    # EKOS RFC 0292: the composed tree must be byte-identical on a rerun tomorrow, so the home
    # shows the pipeline commit's date, never the day of the run (the fixture commits today, so
    # the date itself proves nothing here).
    home = (docs / "index.md").read_text()
    assert "| Generated |" not in home
    assert re.search(r"\| Pipeline commit date \| \d{4}-\d{2}-\d{2} \|", home), home


def test_stale_generated_pages_are_removed_and_hand_pages_kept(pipeline, tmp_path):
    out = tmp_path / "d"
    generate(pipeline, out, FIX / "evidence", None)
    (out / "notes.md").write_text("# My notes\n")
    (out / "source/tables/public.gone.md").write_text('---\ntitle: "x"\nekos_generated: true\n---\n')
    res = generate(pipeline, out, FIX / "evidence", None)
    assert "source/tables/public.gone.md" in res.removed
    assert (out / "notes.md").exists()


def test_without_evidence_quality_pages_say_so(pipeline, tmp_path):
    out = tmp_path / "d"
    res = generate(pipeline, out, tmp_path / "none", None)
    assert "No run evidence collected yet" in (out / "quality/index.md").read_text()
    assert any("no run evidence" in w for w in res.warnings)


def test_plan_settings_reach_the_pages(docs):
    # The lock's settings are kebab-case; every page that names them must show the values.
    home = (docs / "index.md").read_text()
    assert "| Source catalog (Trino) | `pagila` |" in home, home
    assert "| Target catalog (Iceberg) | `iceberg` |" in home
    runbooks = (docs / "operations/runbooks/index.md").read_text()
    assert "| `bronze` | `0 * * * *` |" in runbooks, runbooks
    assert "| `bronze_maintenance_job` | `0 3 * * *` |" in runbooks
    assert "namespace `bronze_<schema>`" in (docs / "architecture/index.md").read_text()


def test_a_duckdb_mart_is_parsed_in_duckdbs_dialect(pipeline, tmp_path):
    """EKOS RFC 0259 L7: a gold mart of the dbt-duckdb project reads silver as sources named after
    the silver models; its lineage is parsed with sqlglot's DuckDB dialect and still reaches the
    source column through every layer."""
    trino_sql = (pipeline / "dbt/models/gold/gold__rentals_by_customer_month.sql").read_text()
    duck = pipeline / "gold-duckdb/models/gold"
    duck.mkdir(parents=True)
    duck_sql = re.sub(r"\{\{ ref\('(public__\w+)'\) \}\}", r"{{ source('silver_public', '\1') }}", trino_sql)
    # DuckDB-only syntax: a `::` cast and GROUP BY ALL.
    duck_sql = duck_sql.replace('sum("payment"."amount")', 'sum("payment"."amount")::decimal(18, 2)')
    duck_sql = duck_sql.replace("group by 1, 2, 3", "group by all")
    (duck / "gold__rentals_by_customer_month.sql").write_text(duck_sql)
    (pipeline / "dbt/models/gold/_gold__rentals_by_customer_month.yml").rename(
        duck / "_gold__rentals_by_customer_month.yml")
    (pipeline / "dbt/models/gold/gold__rentals_by_customer_month.sql").unlink()

    p = project.load(pipeline, FIX / "evidence")
    mart = p.models["gold__rentals_by_customer_month"]
    assert mart.engine == "duckdb" and mart.layer == "gold"
    assert "public__payment" in mart.refs and mart.sources == []
    lin = lineage.build(p)
    assert lin.dialects["gold__rentals_by_customer_month"] == "duckdb"
    assert lin.dialects["public__payment"] == "trino"
    assert lin.unresolved == []
    assert not [f for f in lin.fallbacks if f.startswith("gold__")], lin.fallbacks
    roots = lin.roots(Node("gold", "gold__rentals_by_customer_month", "revenue"))
    assert [n.label for n, _ in roots] == ["public.payment.amount"]
    month = lin.roots(Node("gold", "gold__rentals_by_customer_month", "month"))
    assert month[0][0].label == "public.rental.rental_date"

    out = tmp_path / "docs-duck"
    generate(pipeline, out, FIX / "evidence", FIX / "lakehouse-docs.toml")
    page = (out / "lineage/index.md").read_text()
    assert "parsed in DuckDB's dialect" in page


# ── EKOS RFC 0293: the target's models ─────────────────────────────────────────────────────────


def test_the_target_models_have_types_cardinality_and_history(docs):
    logical = (docs / "target/logical-model.md").read_text()
    assert "identifier address_id PK" in logical
    assert "public__city ||--o{ public__address" in logical or "public__city |o--o{ public__address" in logical, logical
    assert "amount revenue" in logical, "a derived column takes its source's type and name"
    assert "timestamp month PK" in logical, "a column of a composite grain keeps its own type"
    history = (docs / "target/history-strategy.md").read_text()
    assert "| snapshot / SCD2 (timestamp) | `customer_id` |" in history, history
    physical = (docs / "target/physical-model.md").read_text()
    assert "| Bronze" not in physical and "## Bronze" in physical and "## Silver" in physical
    concept = (docs / "target/conceptual-model.md").read_text()
    assert "| Entities |" in concept and "erDiagram" in concept


def test_the_dictionary_shows_allowed_values_only_from_tests_and_enums(docs):
    d = (docs / "governance/data-dictionary.md").read_text()
    assert "| Logical type |" in d and "| Transformation |" in d
    # accepted_values in the fixture's silver YAML reach the page; nothing else fills the column,
    # so (EKOS RFC 0298 R9) the column leaves the table and its one value is said in a sentence.
    rating = next(r for r in d.splitlines() if r.startswith("| `rating` |"))
    assert "| code |" in rating, rating
    assert "rows only: `rating` (`G`, `PG`, `PG-13`, `R`, `NC-17` (label unknown))" in d, d
    said = [line for line in d.splitlines() if line.startswith("Allowed values is given for")]
    assert said and all("`rating` (" in line for line in said), said


def test_a_mart_kind_overrides_the_dimensional_rule(pipeline, tmp_path):
    mart = pipeline / "marts/rentals_by_customer_month.md"
    mart.write_text(mart.read_text().replace("mart: rentals_by_customer_month", "mart: rentals_by_customer_month\nkind: fact", 1))
    out = tmp_path / "d"
    generate(pipeline, out, FIX / "evidence", None)
    dim = (out / "target/gold/dimensional-model.md").read_text()
    assert "| fact | stated in the mart definition (`kind:`) |" in dim, dim


def test_objects_that_break_a_naming_convention_are_listed(pipeline):
    from lakehouse_docs import config, models
    from lakehouse_docs.pages import Site

    p = project.load(pipeline, FIX / "evidence")
    gold = next(m for m in p.models.values() if m.layer == "gold")
    gold.name = "rentals_mart"
    gold.columns[0].name = "CustomerId"
    site = Site(p, config.load(None), lineage.build(p))
    models.naming(models.Target(site))
    page = next(x for x in site.pages if x.path == "architecture/naming-conventions.md").body
    assert "`rentals_mart` | gold model | no `gold__` prefix" in page, page
    assert "`rentals_mart.CustomerId` | column | not lower-case snake case" in page, page
