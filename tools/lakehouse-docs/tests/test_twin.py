"""EKOS RFC 0297: the machine-readable twin (`_model/`)."""

import csv
import hashlib
import json

import yaml
from conftest import FIX
from jsonschema import Draft202012Validator, FormatChecker
from referencing import Registry, Resource

from lakehouse_docs import project
from lakehouse_docs.generate import generate

OL = FIX / "openlineage"


def _registry() -> Registry:
    resources = []
    for f in OL.glob("*.json"):
        doc = json.loads(f.read_text())
        resources.append((doc["$id"], Resource.from_contents(doc)))
    return Registry().with_resources(resources)


def _validate(instance: dict, url: str, registry: Registry) -> list[str]:
    base, _, pointer = url.partition("#")
    schema = {"$ref": url} if pointer else registry.contents(base)
    v = Draft202012Validator(schema, registry=registry, format_checker=FormatChecker())
    return [f"{'/'.join(map(str, e.absolute_path))}: {e.message}" for e in v.iter_errors(instance)]


def test_every_openlineage_file_validates_against_the_published_schemas(docs):
    registry = _registry()
    files = sorted((docs / "_model/openlineage").glob("*.json"))
    assert files
    for f in files:
        ev = json.loads(f.read_text())
        errors = _validate(ev, ev["schemaURL"], registry)
        # Each facet against its own schema, as the core schema only checks the base facet fields.
        facets = list(ev["job"]["facets"].items()) + [(k, v) for o in ev["outputs"] for k, v in o["facets"].items()]
        for name, facet in facets:
            errors += [f"{name}: {e}" for e in _validate(facet, facet["_schemaURL"], registry)]
        assert not errors, (f.name, errors[:5])
        assert ev["eventType"] == "OTHER" and "Design-time lineage" in ev["job"]["facets"]["documentation"]["description"]


def test_column_lineage_reaches_the_bronze_columns(docs):
    ev = json.loads((docs / "_model/openlineage/dbt.public__customer.json").read_text())
    fields = ev["outputs"][0]["facets"]["columnLineage"]["fields"]
    email = fields["email"]["inputFields"]
    assert email[0]["name"] == "iceberg.bronze_public.customer" and email[0]["field"] == "email", email
    assert email[0]["transformations"][0]["subtype"] == "TRANSFORMATION", "masked by a keyed hash"
    assert ev["inputs"] == [{"namespace": ev["outputs"][0]["namespace"], "name": "iceberg.bronze_public.customer"}]


def test_every_dataset_has_a_file_with_11179_fields(pipeline, docs):
    p = project.load(pipeline, FIX / "evidence")
    names = {f.name for f in (docs / "_model/datasets").glob("*.yaml")}
    assert len(names) == len(p.tables) + len(p.models), names
    gold = yaml.safe_load((docs / "_model/datasets/gold.gold__rentals_by_customer_month.yaml").read_text())
    assert gold["registration_status"] == "approved" and gold["primary_key"] == ["customer", "month"]
    assert gold["page"] == "target/gold/marts/rentals_by_customer_month.md" and gold["specification"].startswith("TR-")
    customer = yaml.safe_load((docs / "_model/datasets/silver.public__customer.yaml").read_text())
    email = next(c for c in customer["columns"] if c["name"] == "email")
    assert email["classification"] == "Restricted" and email["inputs"] == ["iceberg.bronze_public.customer.email"]
    for key in ("definition", "value_domain", "rules", "logical_type", "nullable"):
        assert key in email, key
    assert customer["steward"], "a data owner stewards every dataset"


def test_the_registers_and_stm_match_the_pages(docs):
    dq = yaml.safe_load((docs / "_model/dq-rules.yaml").read_text())["rules"]
    page = (docs / "quality/data-quality-rules.md").read_text()
    from test_governance import dq_patterns, dq_rows
    listed = dq_rows(page)
    assert set(listed) <= {r["id"] for r in dq}
    assert dq and len(listed) + dq_patterns(page) == len(dq), "each rule is listed or counted in a pattern"
    rows = list(csv.DictReader((docs / "_model/stm.csv").open()))
    gold = [r for r in rows if r["layer_pair"] == "silver-gold"]
    assert {r["target"].rsplit(".", 1)[1] for r in gold} == {"customer", "customer_email", "month", "rentals", "revenue"}
    assert all(r["source"] for r in gold)
    ids = json.loads((docs / "_model/ids.json").read_text())
    assert ids == json.loads((docs / "_ekos/ids.json").read_text())


def test_the_manifest_holds_every_file_and_a_rerun_changes_nothing(pipeline, docs):
    base = docs / "_model"
    manifest = json.loads((base / "manifest.json").read_text())
    on_disk = {str(f.relative_to(base)) for f in base.rglob("*") if f.is_file()} - {"manifest.json"}
    assert set(manifest["files"]) == on_disk
    for rel, digest in manifest["files"].items():
        assert hashlib.sha256((base / rel).read_bytes()).hexdigest() == digest, rel
    again = generate(pipeline, docs, FIX / "evidence", FIX / "lakehouse-docs.toml")
    assert not again.written, again.written


def test_no_twin_removes_the_old_one_and_keeps_a_hand_added_file(pipeline, docs):
    (docs / "_model/notes.txt").write_text("mine")
    res = generate(pipeline, docs, FIX / "evidence", FIX / "lakehouse-docs.toml", with_twin=False)
    assert any(r.startswith("_model/datasets/") for r in res.removed)
    left = [str(f.relative_to(docs)) for f in (docs / "_model").rglob("*") if f.is_file()]
    assert left == ["_model/notes.txt"], left
