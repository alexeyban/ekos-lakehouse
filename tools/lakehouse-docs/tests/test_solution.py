"""EKOS RFC 0295: solution architecture and operations pages."""

import re
import shutil

from conftest import FIX

from lakehouse_docs.generate import generate
from lakehouse_docs.solution import Runs, _pct

PAGES = [
    "source/systems.md", "architecture/data-flow.md", "architecture/integration-patterns.md",
    "architecture/data-lifecycle.md", "architecture/consumers.md", "architecture/system-context.md",
    "architecture/containers.md", "architecture/components.md", "architecture/deployment.md",
    "architecture/security.md", "architecture/technology-stack.md", "architecture/nfr.md",
    "architecture/capacity.md", "operations/monitoring.md", "operations/runbooks/index.md",
    "operations/runbooks/bronze.md", "operations/runbooks/maintenance.md", "operations/backup-recovery.md",
    "operations/ci-cd.md",
]
SERVICES = {"postgres": "17.6", "storage": "4.48", "polaris": "1.8.0", "trino": "483"}


def test_every_page_is_written(docs):
    for rel in PAGES:
        assert (docs / rel).read_text().startswith("---\ntitle: "), rel


def test_containers_draw_every_compose_service_with_its_version(docs):
    page = (docs / "architecture/containers.md").read_text()
    assert "```mermaid\nC4Container" in page
    for name, version in SERVICES.items():
        assert re.search(rf"\| `{name}` \| `deploy/docker-compose.yml` \| [^|]+ \| `{re.escape(version)}` \|", page), name
        assert f'"{name}"' in page.split("```mermaid", 1)[1].split("```", 1)[0], f"{name} drawn"
    assert "`built from ./dagster`" in page
    stack = (docs / "architecture/technology-stack.md").read_text()
    assert "| Trino | `483` |" in stack and "| Apache Polaris | `1.8.0` |" in stack, stack


def test_an_undeclared_deployment_draws_nothing(pipeline, tmp_path):
    shutil.rmtree(pipeline / "deploy")
    out = tmp_path / "nd"
    generate(pipeline, out, FIX / "evidence", FIX / "lakehouse-docs.toml")
    page = (out / "architecture/containers.md").read_text()
    assert "The deployment is not declared" in page and "C4Container" not in page, page
    assert "`http://127.0.0.1:58080`" in page, "the endpoints lakehouse reports are listed"


def test_a_deployment_named_in_the_config_is_read(pipeline, tmp_path):
    outside = tmp_path / "stack"
    outside.mkdir()
    (outside / "docker-compose.extra.yml").write_text("services:\n  superset:\n    image: apache/superset:5.0.0\n")
    cfg = tmp_path / "docs.toml"
    cfg.write_text(f'deployment = ["{outside / "docker-compose.extra.yml"}", "missing.yml"]\n' + (FIX / "lakehouse-docs.toml").read_text())
    out = tmp_path / "dc"
    generate(pipeline, out, FIX / "evidence", cfg)
    page = (out / "architecture/containers.md").read_text()
    assert "| `superset` |" in page and "| Apache Superset | `5.0.0` |" in page, page
    assert "missing.yml (not found)" in page


def test_a_deployment_file_outside_the_repository_is_shown_as_named(pipeline, tmp_path):
    sibling = pipeline.parent / "stack-beside"
    sibling.mkdir(exist_ok=True)
    (sibling / "docker-compose.yml").write_text("services:\n  superset:\n    image: apache/superset:5.0.0\n")
    cfg = tmp_path / "docs.toml"
    cfg.write_text('deployment = ["../stack-beside/docker-compose.yml"]\n' + (FIX / "lakehouse-docs.toml").read_text())
    out = tmp_path / "dn"
    generate(pipeline, out, FIX / "evidence", cfg)
    page = (out / "architecture/containers.md").read_text()
    assert "| `superset` | `../stack-beside/docker-compose.yml` |" in page, page


def test_secret_values_never_reach_a_page(docs):
    for f in docs.rglob("*.md"):
        assert "fixture-only" not in f.read_text(), f
    sec = (docs / "architecture/security.md").read_text()
    for name in ("`AWS_SECRET_ACCESS_KEY` (deployment)", "`POSTGRES_PASSWORD` (deployment)", "`EKOS_LH_PII_KEY`"):
        assert name in sec, name
    pii = (docs / "governance/pii-and-security.md").read_text()
    assert "## Credentials" not in pii and "architecture/security.md" in pii


def test_runbooks_have_measured_run_times(docs):
    bronze = (docs / "operations/runbooks/bronze.md").read_text()
    assert re.search(r"\| Expected run time \| median [\d.]+ s, p95 [\d.]+ s over 3 runs \|", bronze), bronze
    assert "| Idempotency |" in bronze and "| Retry policy |" in bronze
    assert "`r-116` | `public.payment`" in bronze, "a recorded failure is listed"
    assert "this job writes no run report" in (docs / "operations/runbooks/maintenance.md").read_text()
    assert "operations/runbooks/index.md" in (docs / "operations/runbook.md").read_text()


def test_nfr_measures_freshness_and_reconciliation_for_every_bronze_table(docs):
    page = (docs / "architecture/nfr.md").read_text()
    rows = [r for r in page.split("## Freshness and reconciliation per bronze table", 1)[1].splitlines() if r.startswith("| [public.")]
    assert len(rows) == 8, rows
    assert all(re.search(r"\| \d+ min \|", r) for r in rows) or "Age at collection: 18 min (all 8 rows)." in page, rows
    assert any("❌ diverged" in r for r in rows) and any("missed" in r for r in rows)
    assert "| Availability | 07:00–20:00 CET, business days (gold availability) |" in page, "a target from [sla]"
    assert "| Reliability | — | 1 failed of 48 recorded loads and builds |" in page


def test_patterns_lifecycle_capacity_consumers_and_ci(docs):
    pat = (docs / "architecture/integration-patterns.md").read_text()
    assert "| Full refresh |" in pat and "| Incremental (watermark) |" in pat and "| History snapshot |" in pat
    assert "File landing" not in pat, "only the patterns the project uses"
    cap = (docs / "architecture/capacity.md").read_text()
    assert "| full | table size | +3 rows per run |" in cap and "Last run rows: 100 (all 8 rows)." in cap, cap
    cons = (docs / "architecture/consumers.md").read_text()
    assert "| Customer retention | Superset dashboard | `gold.rentals_by_customer_month` |" in cons, cons
    assert "| Retention dashboard | declared consumer |" in cons
    ci = (docs / "operations/ci-cd.md").read_text()
    assert "`.github/workflows/dbt.yml`" in ci and "pull_request" in ci, ci
    ctx = (docs / "architecture/system-context.md").read_text()
    assert 'Person(p0, "Head of Retention"' in ctx and "System_Ext(src" in ctx
    systems = (docs / "source/systems.md").read_text()
    assert "| Restricted |" in systems and "7 incremental" in systems, systems


def test_run_times_are_wall_clock_per_run():
    runs = Runs([
        {"run_id": "a", "at": 100, "duration_ms": 10_000},
        {"run_id": "a", "at": 130, "duration_ms": 5_000},
        {"run_id": "b", "at": 500, "duration_ms": 20_000},
    ])
    assert sorted(runs.wall_times()) == [20.0, 40.0]
    assert _pct([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 0.95) == 10
    assert Runs([]).summary() == "no run recorded"
