"""EKOS RFC 0297: the machine-readable twin of the documentation, `_model/` beside the pages.

Rendered from the same in-memory model as the Markdown (the project, its lineage, the processing
and governance collections), so the two agree by construction:

* ``datasets/<layer>.<name>.yaml`` — every bronze, silver, gold and other dataset: columns with
  type, nullability, logical type, class and ISO/IEC 11179 data-element fields, rules, inputs;
* ``stm.csv`` — the source-to-target mapping, one row per target column and input;
* ``dq-rules.yaml``, ``business-rules.yaml``, ``requirements.yaml`` — the registers;
* ``ids.json`` — the stable ids;
* ``openlineage/<job>.json`` — one RunEvent-shaped document per job, **design-time** lineage;
* ``manifest.json`` — every file above with its SHA-256.

Byte-identical for an unchanged input: no clock is read, ids are stable, lists are sorted.
"""

from __future__ import annotations

import csv
import hashlib
import io
import json
import re
import uuid
from collections import defaultdict
from typing import TYPE_CHECKING, Any

import yaml

from .lineage import Node
from .models import Target

if TYPE_CHECKING:
    from .pages import Site

DIR = "_model"
OL_SCHEMA = "https://openlineage.io/spec/2-0-2/OpenLineage.json#/$defs/RunEvent"
OL_FACETS = {
    "schema": "https://openlineage.io/spec/facets/1-2-0/SchemaDatasetFacet.json#/$defs/SchemaDatasetFacet",
    "columnLineage": "https://openlineage.io/spec/facets/1-2-0/ColumnLineageDatasetFacet.json#/$defs/ColumnLineageDatasetFacet",
    "jobType": "https://openlineage.io/spec/facets/2-0-4/JobTypeJobFacet.json#/$defs/JobTypeJobFacet",
    "documentation": "https://openlineage.io/spec/facets/1-1-0/DocumentationJobFacet.json#/$defs/DocumentationJobFacet",
}
PRODUCER = "https://github.com/alexeyban/ekos-lakehouse/tree/main/tools/lakehouse-docs"
DESIGN_TIME = ("Design-time lineage: compiled by EKOS from the pipeline's code and plan (SQL parsed, the "
               "bronze mapping), not an event from a real run.")
_NS_UUID = uuid.UUID("6f5c2a9e-0c0b-4f61-9d4e-2b8e5e0f7a31")


def plain(s: Any) -> str:
    """Markdown cell text as plain text: no links, code marks or bold."""
    t = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", str(s or ""))
    return t.replace("`", "").replace("**", "").replace("<br>", "; ").strip()


def _yaml(doc: Any) -> str:
    return yaml.safe_dump(doc, sort_keys=False, allow_unicode=True, width=120)


def _json(doc: Any) -> str:
    return json.dumps(doc, indent=1, ensure_ascii=False, sort_keys=False) + "\n"


class Twin:
    def __init__(self, site: Site) -> None:
        self.s, self.p = site, site.p
        self.t = Target(site)
        self.pr = site.processing
        self.cl = site.classification
        self.rules_by_col: dict[tuple[str, str], list[dict[str, str]]] = defaultdict(list)
        for r in site.dq_rules:
            self.rules_by_col[(r.dataset, r.column)].append({"id": r.id, "expression": plain(r.expression), "dimension": r.dimension})
        settings = ((self.p.evidence.tables or {}).get("settings") or {})
        host = re.sub(r"^https?://", "", str(settings.get("trino") or "")).rstrip("/")
        self.ns = f"trino://{host}" if host else "trino"
        self.catalog = self.p.settings.get("target_catalog") or "iceberg"
        self.source_catalog = self.p.settings.get("source_catalog") or "source"
        self.job_ns = re.sub(r"[^a-z0-9]+", "-", site.cfg.project.lower()).strip("-") or "ekos-lakehouse"

    # ── names ─────────────────────────────────────────────────────────────────────────────────
    def ds_name(self, n: Node) -> str:
        if n.layer == "source":
            return f"{self.source_catalog}.{n.relation}"
        if n.layer == "bronze":
            return f"{self.catalog}.{n.relation}"
        m = self.p.models.get(n.relation)
        return f"{self.catalog}.{m.relation}" if m else f"{self.catalog}.{n.relation}"

    # ── datasets ──────────────────────────────────────────────────────────────────────────────
    def _steward(self, names: list[str]) -> list[str]:
        import fnmatch

        from .governance import _letters
        out = []
        for o in self.s.cfg.owners:
            if o.scope and not any(n and fnmatch.fnmatchcase(n, o.scope) for n in names):
                continue
            if _letters(o.role, o.raci) & {"A", "R"}:
                out.append(f"{o.name} ({o.role})")
        return out

    def bronze(self, t: Any) -> tuple[str, dict[str, Any]]:
        cols = []
        for c in t.columns:
            klass = self.cl.columns.get(f"{t.qualified}.{c.name}", ("", ""))[0] if self.cl else ""
            cols.append({
                "name": c.name, "type": c.iceberg_type, "source_type": c.pg_type, "nullable": not c.not_null,
                "classification": klass, "definition": c.comment or "", "value_domain": list(c.enum_labels),
                "lossiness": c.lossiness, "rules": self.rules_by_col.get((t.bronze, c.name), []),
                "inputs": [f"{self.source_catalog}.{t.qualified}.{c.name}"],
            })
        doc = {
            "name": f"{self.catalog}.{t.bronze}", "layer": "bronze", "page": self.s.source_page(t),
            "description": t.comment or "", "primary_key": list(t.primary_key), "load_mode": t.mode,
            "steward": self._steward([t.schema, t.qualified]), "registration_status": "recorded",
            "rules": self.rules_by_col.get((t.qualified, ""), []), "inputs": [f"{self.source_catalog}.{t.qualified}"],
            "columns": cols,
        }
        return f"datasets/bronze.{t.bronze}.yaml", doc

    def model(self, m: Any) -> tuple[str, dict[str, Any]]:
        keys = self.t.keys(m)
        spec = self.pr.spec_of(m.name) if self.pr else None
        cols, inputs = [], set()
        for c in m.columns:
            ups = self.s.lin.up.get(Node(m.layer, m.name, c.name), [])
            ins = sorted({f"{self.ds_name(e.src)}.{e.src.column}" for e in ups})
            inputs |= {self.ds_name(e.src) for e in ups}
            cols.append({
                "name": c.name, "type": self.t.engine_type(m, c.name), "nullable": not any(x.name == "not_null" for x in c.tests),
                "logical_type": self.t.logical_type(m, c.name, keys),
                "classification": self.cl.model_column(m, c.name) if self.cl else "",
                "definition": c.description or "", "value_domain": [str(v) for v in self.t.allowed(m, c.name)],
                "rules": self.rules_by_col.get((m.name, c.name), []), "inputs": ins,
                "transformation": sorted({e.transform for e in ups}),
            })
        doc = {
            "name": f"{self.catalog}.{m.relation}", "layer": m.layer, "model": m.name, "page": self.s.model_page(m).split("#")[0],
            "specification": spec.tr if spec else "", "description": m.description or "", "primary_key": list(self.t.primary_key(m)),
            "steward": self._steward([m.name, m.relation, m.name.removeprefix("gold__"), m.alias or ""]),
            # Gold is merged into the pipeline repository only by an approval; silver is generated.
            "registration_status": "approved" if m.layer == "gold" else "recorded",
            "rules": self.rules_by_col.get((m.name, ""), []), "inputs": sorted(inputs), "columns": cols,
        }
        return f"datasets/{m.layer}.{m.name}.yaml", doc

    # ── registers ─────────────────────────────────────────────────────────────────────────────
    def dq(self) -> list[dict[str, Any]]:
        return [{"id": r.id, "dataset": r.dataset, "layer": r.layer, "column": r.column, "expression": plain(r.expression),
                 "dimension": r.dimension, "threshold": plain(r.threshold), "severity": r.severity, "kind": r.kind,
                 "business_rules": r.br, "last_result": r.result} for r in self.s.dq_rules]

    def rules(self) -> list[dict[str, Any]]:
        if not self.pr:
            return []
        out = []
        for r in sorted(self.pr.rules, key=lambda r: (r.kind, r.id)):
            out.append({"id": r.id, "kind": r.kind, "category": r.category, "statement": plain(r.statement),
                        "implemented": [plain(x) for x in r.implemented], "evidence": plain(r.evidence),
                        "checked_by": sorted({f"{m.name}: {t.describe()}" for m, t in r.checked}),
                        "columns": sorted(f"{a}.{b}" for a, b in r.columns)})
        return out

    def requirements(self) -> list[dict[str, Any]]:
        return [{"id": q.id, "title": q.title, "text": q.text, "source": q.source, "implemented_by": q.targets}
                for q in (self.pr.reqs if self.pr else [])]

    def stm(self) -> str:
        buf = io.StringIO()
        w = csv.writer(buf, lineterminator="\n")
        w.writerow(["layer_pair", "target", "target_type", "source", "expression", "kind", "rules"])
        rows = []
        for t in self.p.tables:
            for c in t.columns:
                rows.append(("source-bronze", f"{self.catalog}.{t.bronze}.{c.name}", c.iceberg_type,
                             f"{self.source_catalog}.{t.qualified}.{c.name}", c.expr or c.name, "mapped",
                             self.pr.cite((t.bronze, c.name)) if self.pr else ""))
        for m in sorted(self.p.models.values(), key=lambda x: (x.layer, x.name)):
            pair = {"silver": "bronze-silver", "gold": "silver-gold"}.get(m.layer, f"to-{m.layer}")
            for c in m.columns:
                if c.name.startswith("_ekos"):
                    continue
                ups = sorted(self.s.lin.up.get(Node(m.layer, m.name, c.name), []), key=lambda e: (e.src.label, e.transform))
                for e in ups or [None]:
                    rows.append((pair, f"{self.catalog}.{m.relation}.{c.name}", self.t.engine_type(m, c.name),
                                 f"{self.ds_name(e.src)}.{e.src.column}" if e else "", e.transform if e else "",
                                 e.kind if e else "unresolved", self.pr.cite((m.name, c.name)) if self.pr else ""))
        w.writerows(rows)
        return buf.getvalue()

    # ── OpenLineage ───────────────────────────────────────────────────────────────────────────
    def _facet(self, name: str, body: dict[str, Any]) -> dict[str, Any]:
        return {"_producer": PRODUCER, "_schemaURL": OL_FACETS[name], **body}

    def _event(self, job: str, integration: str, job_type: str, inputs: list[str], output: str,
               fields: list[tuple[str, str]], lineage: dict[str, list[tuple[Node, str]]]) -> dict[str, Any]:
        col_lineage = {}
        for col, edges in sorted(lineage.items()):
            col_lineage[col] = {"inputFields": [{
                "namespace": self.ns, "name": self.ds_name(src), "field": src.column,
                "transformations": [{"type": "DIRECT", "subtype": "IDENTITY" if tr in ("pass-through", "") else "TRANSFORMATION",
                                     "description": tr}],
            } for src, tr in edges]}
        out: dict[str, Any] = {"namespace": self.ns, "name": output, "facets": {
            "schema": self._facet("schema", {"fields": [{"name": n, "type": t} for n, t in fields]})}}
        if col_lineage:
            out["facets"]["columnLineage"] = self._facet("columnLineage", {"fields": col_lineage})
        return {
            # Not a run: the time is the epoch and the run id is derived from the job, so the file
            # changes only when the lineage does.
            "eventTime": "1970-01-01T00:00:00Z",
            "eventType": "OTHER",
            "producer": PRODUCER,
            "schemaURL": OL_SCHEMA,
            "run": {"runId": str(uuid.uuid5(_NS_UUID, f"{self.job_ns}/{job}"))},
            "job": {"namespace": self.job_ns, "name": job, "facets": {
                "jobType": self._facet("jobType", {"processingType": "BATCH", "integration": integration, "jobType": job_type}),
                "documentation": self._facet("documentation", {"description": DESIGN_TIME}),
            }},
            "inputs": [{"namespace": self.ns, "name": i} for i in sorted(set(inputs))],
            "outputs": [out],
        }

    def openlineage(self) -> dict[str, dict[str, Any]]:
        docs: dict[str, dict[str, Any]] = {}
        for t in self.p.tables:
            src = f"{self.source_catalog}.{t.qualified}"
            lin = {c.name: [(Node("source", t.qualified, c.name), c.expr if c.expr.strip('"') != c.name else "pass-through")] for c in t.columns}
            docs[f"bronze.{t.qualified}"] = self._event(f"bronze.{t.qualified}", "TRINO", "QUERY", [src], f"{self.catalog}.{t.bronze}",
                                                        [(c.name, c.iceberg_type) for c in t.columns], lin)
        for m in sorted(self.p.models.values(), key=lambda x: x.name):
            lin: dict[str, list[tuple[Node, str]]] = {}
            inputs: set[str] = set()
            for c in m.columns:
                ups = sorted(self.s.lin.up.get(Node(m.layer, m.name, c.name), []), key=lambda e: (e.src.label, e.transform))
                if ups:
                    lin[c.name] = [(e.src, e.transform) for e in ups]
                    inputs |= {self.ds_name(e.src) for e in ups}
            docs[f"dbt.{m.name}"] = self._event(f"dbt.{m.name}", "DBT", "MODEL", sorted(inputs), f"{self.catalog}.{m.relation}",
                                                [(c.name, self.t.engine_type(m, c.name)) for c in m.columns], lin)
        return docs

    # ── all files ─────────────────────────────────────────────────────────────────────────────
    def files(self) -> dict[str, str]:
        out: dict[str, str] = {}
        for t in self.p.tables:
            path, doc = self.bronze(t)
            out[path] = _yaml(doc)
        for m in sorted(self.p.models.values(), key=lambda x: x.name):
            path, doc = self.model(m)
            out[path] = _yaml(doc)
        out["stm.csv"] = self.stm()
        out["dq-rules.yaml"] = _yaml({"rules": self.dq()})
        out["business-rules.yaml"] = _yaml({"rules": self.rules()})
        out["requirements.yaml"] = _yaml({"requirements": self.requirements()})
        out["ids.json"] = json.dumps(self.s.ids.known, indent=1, sort_keys=True) + "\n"
        for job, doc in self.openlineage().items():
            out[f"openlineage/{job}.json"] = _json(doc)
        out["manifest.json"] = _json(manifest(out, {"generator": "lakehouse-docs", "pipeline_head": self.p.evidence.meta.get("head") or ""}))
        return out


def manifest(files: dict[str, str], extra: dict[str, Any]) -> dict[str, Any]:
    return {"ekos_twin": 1, **extra,
            "files": {k: hashlib.sha256(v.encode("utf-8")).hexdigest() for k, v in sorted(files.items()) if k != "manifest.json"}}


def build(site: Site) -> dict[str, str]:
    return Twin(site).files()
