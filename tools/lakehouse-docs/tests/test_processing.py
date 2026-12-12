"""EKOS RFC 0294: source-to-target mapping, transformation specifications, rules, requirements,
the pipeline catalog and error handling."""

import json
import re

from conftest import FIX

from lakehouse_docs.generate import generate
from lakehouse_docs.ids import Ids
from lakehouse_docs.steps import describe

PAGES = [
    "lineage/source-to-target-mapping.md", "lineage/stm/source-to-bronze.md", "lineage/stm/bronze-to-silver.md",
    "lineage/stm/silver-to-gold.md", "lineage/stm/gold-to-source.md", "lineage/column-lineage.md",
    "target/transformations/index.md", "business/business-rules.md", "business/requirements.md",
    "operations/pipeline-catalog.md", "operations/error-handling.md",
]


def rows(page: str, first: str) -> list[str]:
    return [r for r in page.splitlines() if r.startswith(first)]


def test_every_processing_page_is_written(docs):
    for rel in PAGES:
        assert (docs / rel).read_text().startswith("---\ntitle: "), rel
    assert "source-to-target-mapping.md" in (docs / "lineage/column-lineage.md").read_text()


def test_every_gold_column_has_a_complete_mapping_row(docs):
    gold = (docs / "lineage/stm/silver-to-gold.md").read_text()
    got = rows(gold, "| [gold__rentals_by_customer_month.")
    assert len(got) == 5, gold
    assert not any("incomplete" in r for r in got), gold
    revenue = next(r for r in got if ".revenue]" in r)
    # source, expression, type, null handling and rule ids are all filled.
    assert "`public__payment.amount`" in revenue and 'SUM("payment"."amount")' in revenue, revenue
    assert "`decimal(5,2)` (same)" in revenue and "BR-" in revenue, revenue
    back = (docs / "lineage/stm/gold-to-source.md").read_text()
    assert "no source" not in back
    assert re.search(r"rentals_by_customer_month\.revenue\].*public\.payment\.amount", back), back
    index = (docs / "lineage/source-to-target-mapping.md").read_text()
    assert re.search(r"Silver → gold\]\([^)]*\) \| 5 \| 5 \| 0 \|", index), index


def test_the_mapping_states_type_changes_masks_and_null_handling(docs):
    bronze = (docs / "lineage/stm/source-to-bronze.md").read_text()
    length = next(r for r in bronze.splitlines() if "bronze_public.film.length`" in r)
    assert "`smallint` → `integer` [widening]" in length, length
    silver = (docs / "lineage/stm/bronze-to-silver.md").read_text()
    email = next(r for r in silver.splitlines() if "public__customer.email]" in r)
    assert "| masked |" in email and "'var:ekos_pii_key'" in email, email
    # A column that passes through unchanged is counted, not listed (EKOS RFC 0298 R5); its
    # model page still shows it with its tests.
    assert not any("public__customer.customer_id]" in r for r in silver.splitlines())
    assert re.search(r"Of \d+ columns, \d+ follow \d+ pattern\(s\)", silver) and "columns are read unchanged" in silver, silver
    model = (docs / "target/silver/tables/public__customer.md").read_text()
    cid = next(r for r in model.splitlines() if r.startswith("| `customer_id` |"))
    assert "not_null" in cid, cid


def test_every_model_and_snapshot_has_a_specification(docs):
    specs = sorted((docs / "target/transformations").glob("TR-*.md"))
    # 8 silver models, 1 gold mart, 1 snapshot.
    assert len(specs) == 10, specs
    partial = [s for s in specs if "| Specification | partial" in s.read_text()]
    assert len(partial) <= len(specs) // 10, partial
    customer = next(s for s in specs if s.name.endswith("public__customer.md")).read_text()
    assert "Keep the latest row per `customer_id` by `_ekos_loaded_at`." in customer
    assert "Drop rows deleted in the source" in customer
    assert "`email` = `email` masked by a keyed hash." in customer
    assert "| Type | deduplication, filter, standardization |" in customer
    gold = next(s for s in specs if "gold__" in s.name).read_text()
    assert "| Type | aggregation, join/conform, filter, standardization |" in gold, gold
    assert "Keep only rows where `rental.return_date` is set (not NULL)." in gold
    assert "One row per `customer`, `customer_email`, `month`." in gold
    snap = next(s for s in specs if s.name.endswith("customer_history.md")).read_text()
    assert "| Type | history (SCD) |" in snap
    assert "add a new version when `last_update` is later" in snap


def test_without_requirements_the_page_shows_only_constraints(docs):
    page = (docs / "business/requirements.md").read_text()
    assert "No stated requirements were provided" in page
    # Kinds with many constraints are counted in one row each (EKOS RFC 0298 R5).
    assert "| Kind | Constraints | Ids | Enforced by |" in page, page
    listed = page.split("| ID | Constraint |", 1)[1] if "| ID | Constraint |" in page else ""
    ids = [r.split("|")[1].strip() for r in listed.splitlines()[2:] if r.startswith("| ")]
    assert all(i.startswith("CON-") for i in ids), ids
    assert "## Stated requirements" not in page


def test_stated_requirements_appear_and_the_mapping_cites_them(pipeline, tmp_path):
    (pipeline / "docs").mkdir()
    (pipeline / "docs/requirements.yaml").write_text(
        "requirements:\n"
        "  - id: REQ-007\n    title: Monthly revenue per customer\n    source: Retention brief\n"
        "    implemented_by: [rentals_by_customer_month.revenue]\n"
        "  - title: Count rentals per month\n"
    )
    mart = pipeline / "marts/rentals_by_customer_month.md"
    mart.write_text(mart.read_text().replace("filters:", "implements: [REQ-008]\nfilters:", 1))
    out = tmp_path / "d"
    generate(pipeline, out, FIX / "evidence", None)
    page = (out / "business/requirements.md").read_text()
    assert "## Stated requirements" in page and "No stated requirements" not in page
    assert "| REQ-007 | Monthly revenue per customer |" in page, page
    # The second has no id: it gets the next free number, and the mart's `implements` links it.
    assert "| REQ-008 | Count rentals per month |" in page and "`rentals_by_customer_month`" in page, page
    gold = (out / "lineage/stm/silver-to-gold.md").read_text()
    revenue = next(r for r in gold.splitlines() if ".revenue]" in r)
    assert "REQ-007" in revenue and "REQ-008" in revenue, revenue
    customer = next(r for r in gold.splitlines() if ".customer]" in r)
    assert "REQ-007" not in customer and "REQ-008" in customer, customer


def test_business_rules_come_from_mart_definitions_glossary_and_code(docs):
    page = (docs / "business/business-rules.md").read_text()
    assert "| mart measure |" in page and "sum of payment.amount" in page
    revenue = next(r for r in page.splitlines() if ".revenue` is" in r)
    assert "singular test `reconcile_rentals_by_customer_month_revenue`" in revenue, revenue
    assert "counts only rows where `rental.return_date is not null`" in page
    # "rental" is a glossary term the mart uses; "active customer" is not used by any mart.
    assert "**rental**" in page and "active customer" not in page


def test_ids_are_kept_and_never_reused(pipeline, tmp_path):
    out = tmp_path / "d"
    generate(pipeline, out, FIX / "evidence", None)
    first = json.loads((out / "_ekos/ids.json").read_text())
    assert first["TR"]["model:gold__rentals_by_customer_month"] == 1
    # A rerun changes nothing, the id file included.
    assert generate(pipeline, out, FIX / "evidence", None).written == []
    # Remove the mart and add one that sorts first: the new one gets the next number.
    gold = pipeline / "dbt/models/gold"
    sql = (gold / "gold__rentals_by_customer_month.sql").read_text()
    (gold / "gold__rentals_by_customer_month.sql").unlink()
    (gold / "_gold__rentals_by_customer_month.yml").unlink()
    (gold / "gold__a_first.sql").write_text(sql)
    generate(pipeline, out, FIX / "evidence", None)
    ids = json.loads((out / "_ekos/ids.json").read_text())
    assert ids["TR"]["model:gold__rentals_by_customer_month"] == 1
    assert ids["TR"]["model:gold__a_first"] == max(first["TR"].values()) + 1
    assert not (out / "target/transformations/TR-001-gold__rentals_by_customer_month.md").exists()
    assert (out / f"target/transformations/TR-{ids['TR']['model:gold__a_first']:03d}-gold__a_first.md").exists()


def test_a_written_id_that_is_taken_gets_a_new_number():
    ids = Ids()
    ids.reserve("REQ", ["req:a"])
    assert ids.claim("REQ", "req:b", 1) is False
    assert ids.claim("REQ", "req:c", 5) is True
    assert ids.get("REQ", "req:b") == "REQ-006"


def test_steps_name_what_they_know_and_show_the_rest_as_sql():
    logic = describe(
        "select trim(name) as name, lower(email) as email, nullif(code, '') as code, coalesce(qty, 0) as qty, "
        "case when x = 1 then 'a' end as flag, my_udf(y) as y from t where y is not null",
        "trino",
    )
    text = [s.text for s in logic.steps]
    assert "`name` = `name` trimmed." in text
    assert "`email` = `email` lower-cased." in text
    assert "`code` = `code`, NULL when it equals ''." in text
    assert "`qty` = `qty` or else 0 (first that is not NULL)." in text
    assert "Keep only rows where `y` is set (not NULL)." in text
    unknown = [s for s in logic.steps if s.raw]
    assert len(unknown) == 1 and "MY_UDF" in unknown[0].text.upper()
    assert logic.partial and logic.kinds() == ["filter", "standardization"]
    assert describe("select a, b from t", "trino").kinds() == ["pass-through"]
    bad = describe("select from where", "trino")
    assert bad.partial and not bad.parsed


def test_the_catalog_lists_every_job_with_its_schedule_and_runs(docs):
    page = (docs / "operations/pipeline-catalog.md").read_text()
    bronze = next(r for r in page.splitlines() if r.startswith("| bronze loads |"))
    assert "`0 * * * *`" in bronze and "8 source table(s)" in bronze and "median 2.1s per table" in bronze, bronze
    assert "bronze freshness" in bronze
    assert "Owner: Data platform team (#data-platform) (all 6 rows)." in page, "one owner for every job: said once"
    assert next(r for r in page.splitlines() if r.startswith("| Iceberg maintenance |")).count("`0 3 * * *`") == 1
    assert "silver --> gold" in page and "silver --> snap" in page


def test_error_handling_lists_dropped_masked_and_lossy_records(docs):
    page = (docs / "operations/error-handling.md").read_text()
    assert "`bronze_public.film.length` | `smallint` | `integer` | widening" in page
    customer = next(r for r in page.splitlines() if "public__customer]" in r)
    assert "rows deleted in the source" in customer and "`email`" in customer, customer


def test_lineage_has_the_system_level(docs):
    page = (docs / "lineage/index.md").read_text()
    assert "## System level" in page and "## Dataset level" in page
    assert 'c0(["Retention dashboard"])' in page and "g --> c0" in page
