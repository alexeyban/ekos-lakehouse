"""EKOS RFC 0296: data-quality rules, decision records, risk and debt registers, classification,
ownership and metadata."""

import json
import re

from conftest import FIX

from lakehouse_docs import project
from lakehouse_docs.generate import generate

PAGES = [
    "quality/data-quality-rules.md", "architecture/decisions/index.md", "architecture/decisions/risks.md",
    "architecture/decisions/tech-debt.md", "architecture/decisions.md", "governance/data-classification.md",
    "governance/data-ownership.md", "governance/metadata.md",
]
DIMENSIONS = {"Completeness", "Uniqueness", "Validity", "Consistency", "Timeliness", "Accuracy"}
SEVERITIES = {"Critical", "High", "Medium", "Low"}


def dq_rows(page: str) -> dict[str, str]:
    """`DQ-nnn` → its row, each rule counted once (the failing list repeats some)."""
    out: dict[str, str] = {}
    for line in page.split("## Source → bronze reconciliation", 1)[1].splitlines():
        m = re.match(r"\| (DQ-\d{3}) \|", line)
        if m:
            assert m.group(1) not in out, f"{m.group(1)} listed twice"
            out[m.group(1)] = line
    return out


def dq_patterns(page: str) -> int:
    """How many rules the *Rules by pattern* table counts (EKOS RFC 0298 R5)."""
    if "## Rules by pattern" not in page:
        return 0
    part = page.split("## Rules by pattern", 1)[1].split("\n## ", 1)[0]
    return sum(int(line.split("|")[2]) for line in part.splitlines() if line.startswith("| ") and not line.startswith("| Check"))


def test_every_page_is_written(docs):
    for rel in PAGES:
        assert (docs / rel).read_text().startswith("---\ntitle: "), rel


def test_every_dbt_test_is_one_rule_with_a_dimension_and_a_severity(pipeline, docs):
    p = project.load(pipeline, FIX / "evidence")
    generic = sum(len(m.all_tests()) for m in p.models.values())
    singular = [f for f in (pipeline / "dbt/tests").rglob("*.sql") if "generic" not in f.parts]
    ids = json.loads((docs / "_ekos/ids.json").read_text())["DQ"]
    tests = [s for s in ids if s.startswith(("test:", "singular:"))]
    assert len(tests) == generic + len(singular) == len(set(tests))
    text = (docs / "quality/data-quality-rules.md").read_text()
    rows = dq_rows(text)
    assert len(rows) + dq_patterns(text) == len(ids), "every rule is listed once or counted in a pattern"
    # A value every row of a table shares is said once above it (EKOS RFC 0298 R13).
    banner = {v for line in text.splitlines() for v in DIMENSIONS | SEVERITIES if line.endswith(" rows).") and f": {v} (all" in line}
    for rid, row in rows.items():
        cells = [c.strip() for c in row.strip("|").split("|")]
        assert DIMENSIONS & (set(cells) | banner), (rid, row)
        assert SEVERITIES & (set(cells) | banner), (rid, row)
    # One per source table for reconciliation, one per check metric.
    assert sum(s.startswith("recon:") for s in ids) == len(p.tables)
    assert sum(s.startswith("check:") for s in ids) == len(p.evidence.check or [])


def test_failing_rules_lead_and_dimensions_follow_the_test_type(docs):
    page = (docs / "quality/data-quality-rules.md").read_text()
    failing = page.split("## Failing rules", 1)[1].split("## Summary", 1)[0]
    assert "❌ diverged" in failing and "`rental_id IN (SELECT rental_id FROM public__rental)`" in failing, failing
    assert page.index("## Failing rules") < page.index("## Rules by pattern")
    assert re.search(r"`the column IS NOT NULL` \| \d+ \| \d+ \| Completeness \|", page), page
    assert re.search(r"one row per `the column` \| \d+ \| \d+ \| Uniqueness \|", page), page
    assert re.search(r"reconcile_rentals_by_customer_month_revenue\.sql` \| Accuracy \| .* \| Critical \| business", page), page


def test_a_warn_test_is_high_with_its_threshold(pipeline, tmp_path):
    yml = pipeline / "dbt/models/gold/_gold__rentals_by_customer_month.yml"
    yml.write_text(yml.read_text().replace(
        "  - name: revenue\n",
        "  - name: revenue\n    data_tests:\n    - not_null:\n        config:\n          severity: warn\n          warn_if: '>10'\n"))
    out = tmp_path / "w"
    generate(pipeline, out, FIX / "evidence", FIX / "lakehouse-docs.toml")
    page = (out / "quality/data-quality-rules.md").read_text()
    row = next(r for r in page.splitlines() if "`revenue IS NOT NULL`" in r)
    assert "| High |" in row and "warn if failing rows `>10`" in row, row
    # A test on a mart measure checks a business rule: it is a business rule with its BR id.
    assert re.search(r"\| business \(BR-\d{3}\) \|", row), row


def test_dq_and_adr_ids_are_stable_across_runs(pipeline, tmp_path):
    out = tmp_path / "s"
    generate(pipeline, out, FIX / "evidence", FIX / "lakehouse-docs.toml")
    first = json.loads((out / "_ekos/ids.json").read_text())
    again = generate(pipeline, out, FIX / "evidence", FIX / "lakehouse-docs.toml")
    assert json.loads((out / "_ekos/ids.json").read_text()) == first
    assert not again.written, again.written
    adr = first["ADR"]
    assert [adr[f"platform:{k}"] for k in ("load-engine", "change-capture", "transforms", "orchestrator", "catalog", "gold-authorship")] == [1, 2, 3, 4, 5, 6]


def test_decisions_are_one_file_each_and_the_old_page_points_to_them(docs):
    d = docs / "architecture/decisions"
    files = sorted(x.name for x in d.glob("ADR-*.md"))
    assert files[0].startswith("ADR-001-load-engine") and len(files) >= 8, files
    index = (d / "index.md").read_text()
    for f in files:
        assert f in index, f
    one = (d / files[0]).read_text()
    assert "Settings in the plan: `source-catalog`: `pagila`" in one, one
    for section in ("## Context", "## Decision", "## Alternatives", "## Rationale", "## Consequences", "**Status:** Accepted"):
        assert section in one, section
    # Per-table load decisions: one ADR per pattern, listing every table under it once.
    patterns = [(d / f).read_text() for f in files if "load-pattern" in f]
    listed = [r for page in patterns for r in page.splitlines() if r.startswith("| [public.")]
    assert len(listed) == 8, listed
    assert "decisions/index.md" in (docs / "architecture/decisions.md").read_text()
    assert "## Per-table load decisions" not in (docs / "architecture/decisions.md").read_text()


def test_risks_carry_failing_critical_rules_with_impact(docs):
    page = (docs / "architecture/decisions/risks.md").read_text()
    row = next(r for r in page.splitlines() if "diverged" in r)
    assert row.startswith("| High |") and "gold__rentals_by_customer_month" in row, row
    assert "personal-data candidates not reviewed" in page
    debt = (docs / "architecture/decisions/tech-debt.md").read_text()
    assert "doc coverage" in debt and "4/8" in debt, debt


def test_classification_from_masks_candidates_overrides_and_the_default(pipeline, tmp_path):
    cfg = tmp_path / "docs.toml"
    cfg.write_text((FIX / "lakehouse-docs.toml").read_text() + '\n[governance]\ndefault-class = "public"\n'
                   '[governance.classification."public.film.title"]\nclass = "Confidential"\nreason = "unreleased titles"\n')
    out = tmp_path / "c"
    generate(pipeline, out, FIX / "evidence", cfg)
    page = (out / "governance/data-classification.md").read_text()
    assert "| `public.customer.email` | Restricted | approved mask (hmac)" in page, page
    assert "| `public.customer.first_name` | Confidential | classifier candidate `person_name`, *pending review* |" in page
    assert "| `public.film.title` | Confidential | set by a person: unreleased titles |" in page
    assert "(**Public**" in page
    assert re.search(r"\[public__customer\]\([^)]*\) \| silver \| Restricted \|", page)
    dictionary = (out / "governance/data-dictionary.md").read_text()
    assert "| Class |" in dictionary


def test_raci_follows_scope_and_letters(pipeline, tmp_path):
    cfg = tmp_path / "docs.toml"
    cfg.write_text((FIX / "lakehouse-docs.toml").read_text().replace(
        'name = "Head of Retention"', 'name = "Head of Retention"\nscope = "gold__*"') +
        '\n[[owners]]\nrole = "Data steward"\nname = "Finance analyst"\nscope = "*payment*"\nraci = "C,I"\n')
    out = tmp_path / "r"
    generate(pipeline, out, FIX / "evidence", cfg)
    page = (out / "governance/data-ownership.md").read_text()
    assert "Datasets without an accountable owner: 8 of 9." in page, page
    # Columns only one or two rows fill are said in sentences after the table (EKOS RFC 0298 R9).
    payment = "[public__payment](../target/silver/tables/public__payment.md) (Finance analyst (Data steward))"
    assert f"Consulted is given for 1 of 10 rows only: {payment}." in page, page
    assert f"Informed is given for 1 of 10 rows only: {payment}." in page, page
    assert "Accountable is given for 1 of 10 rows only: [gold__rentals_by_customer_month]" in page
    assert "public__payment](../target/silver/tables/public__payment.md) (Head of Retention" not in page


def test_metadata_names_the_stores_and_the_11179_fields(docs):
    page = (docs / "governance/metadata.md").read_text()
    for word in ("Technical", "Business", "Operational", "Lineage", "ISO/IEC 11179", "Permissible values", "ekos export rdf"):
        assert word in page, word
