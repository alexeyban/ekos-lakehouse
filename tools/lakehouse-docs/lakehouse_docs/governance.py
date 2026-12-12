"""EKOS RFC 0296: governance, data quality and decision records.

* ``quality/data-quality-rules.md``: every dbt test, singular test, reconciliation and ``lakehouse
  check`` metric as one rule ``DQ-nnn`` with a dimension, threshold, severity, kind and last result.
* ``architecture/decisions/``: one ADR per decision (platform, load pattern, masking, refused
  tables), the index, and this data product's part of the risk and technical-debt registers. The
  old ``architecture/decisions.md`` stays as a page that points to the new one.
* ``governance/``: four-level classification, RACI ownership and metadata management.

Nothing here is inferred: a class comes from an approved mask, a classifier candidate, an override
a person wrote, or the project default; an owner from ``[[owners]]``; a rule from a test that exists.
"""

from __future__ import annotations

import fnmatch
import re
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any

from .lineage import Node
from .md import code, esc, manual, table
from .models import Target
from .project import Model, SourceTable, Test
from .specs import _CODE_RULES, Processing

if TYPE_CHECKING:
    from .pages import Site

CLASSES = ("Public", "Internal", "Confidential", "Restricted")
SEVERITIES = ("Critical", "High", "Medium", "Low")
DQ_PAGE = "quality/data-quality-rules.md"
ADR_DIR = "architecture/decisions"
ADR_INDEX = f"{ADR_DIR}/index.md"
RISKS = f"{ADR_DIR}/risks.md"
DEBT = f"{ADR_DIR}/tech-debt.md"
OLD_DECISIONS = "architecture/decisions.md"

_DIMENSION = {
    "not_null": "Completeness",
    "unique": "Uniqueness",
    "ekos_unique_combination": "Uniqueness",
    "accepted_values": "Validity",
    "relationships": "Consistency",
    "recency": "Timeliness",
    "freshness": "Timeliness",
}
_CHECK_DIMENSION = {"drift": "Consistency", "lint": "Consistency"}
_FAILED = {"fail", "error", "failed", "diverged", "failing", "warn", "unverified"}


def _cls(name: str | None, default: str = "Internal") -> str:
    n = (name or "").strip().capitalize()
    return n if n in CLASSES else default


def _rank(c: str) -> int:
    return CLASSES.index(c)


# ══ DQ rules ═══════════════════════════════════════════════════════════════════════════════════


@dataclass
class DqRule:
    subject: str
    dataset: str                 # model name, source table or "pipeline"
    layer: str
    column: str
    expression: str
    dimension: str
    threshold: str
    severity: str
    kind: str                    # technical | business
    result: str | None           # raw status: pass / fail / green / … ; None = no result
    page: str = ""               # where the dataset is documented
    br: list[str] = field(default_factory=list)
    id: str = ""

    @property
    def failing(self) -> bool:
        return (self.result or "").lower() in _FAILED


def _expression(t: Test) -> str:
    col = t.column or ""
    if t.name == "not_null":
        return code(f"{col} IS NOT NULL")
    if t.name == "unique":
        return f"one row per {code(col)}"
    if t.name == "accepted_values":
        # EKOS RFC 0298 R2: each code with its label, never a bare list.
        return f"{code(col)} is one of {t.values_text()}"
    if t.name == "relationships":
        to = re.search(r"ref\('([^']+)'\)", str(t.args.get("to", "")))
        return code(f"{col} IN (SELECT {t.args.get('field', '')} FROM {to.group(1) if to else t.args.get('to', '')})")
    if t.name == "ekos_unique_combination":
        return f"one row per ({', '.join(code(str(c).strip(chr(34))) for c in t.args.get('columns', []))})"
    return code(t.describe())


def _threshold(t: Test) -> str:
    parts = [f"warn if failing rows {code(t.warn_if)}" if t.warn_if else "", f"error if {code(t.error_if)}" if t.error_if else ""]
    return "; ".join(x for x in parts if x) or "100 % (no failing row)"


class Quality:
    """Every rule, numbered, with the BR it checks when there is one."""

    def __init__(self, site: Site, pr: Processing) -> None:
        self.s, self.p, self.pr = site, site.p, pr
        self.rules: list[DqRule] = []
        sev = site.cfg.governance.get("severity") or {}
        self.severity_override: dict[str, str] = {str(k): str(v).capitalize() for k, v in sev.items()}

    def collect(self) -> list[DqRule]:
        br_of: dict[int, list[str]] = defaultdict(list)
        for r in self.pr.rules:
            if r.kind == "BR":
                for _, t in r.checked:
                    br_of[id(t)].append(r.id)
        models = self.pr.t.models + sorted(self.p.other_models, key=lambda x: x.name)
        seen: Counter[str] = Counter()
        for m in models:
            for t in m.all_tests():
                base = f"test:{m.name}:{t.column or '_model_'}:{t.describe()}"
                seen[base] += 1
                subject = base if seen[base] == 1 else f"{base}#{seen[base]}"
                self.rules.append(self._test(m, t, subject, sorted(set(br_of.get(id(t), [])))))
        self._singular()
        self._reconciliation()
        self._check()
        self.s.ids.reserve("DQ", [r.subject for r in self.rules])
        for r in self.rules:
            r.id = self.s.ids.get("DQ", r.subject)
            if r.id in self.severity_override and self.severity_override[r.id] in SEVERITIES:
                r.severity = self.severity_override[r.id]
        self.rules.sort(key=lambda r: r.id)
        return self.rules

    def _test(self, m: Model, t: Test, subject: str, br: list[str]) -> DqRule:
        business = bool(br) or t.rule in _CODE_RULES or bool(t.description and not t.rule)
        res = self.s.test_result(m, t)
        return DqRule(subject, m.name, m.layer, t.column or "", _expression(t), _DIMENSION.get(t.name, "Validity"),
                      _threshold(t), "High" if t.severity == "warn" else "Critical", "business" if business else "technical",
                      res.get("status") if res else None, self.s.model_page(m), br)

    def _singular(self) -> None:
        d = self.p.root / "dbt" / "tests"
        if not d.exists():
            return
        results = self.p.evidence.test_results()
        marts = {m.name.removeprefix("gold__"): m for m in self.p.gold}
        for f in sorted(x for x in d.rglob("*.sql") if "generic" not in x.relative_to(d).parts):
            stem = f.stem
            mart = next((name for name in sorted(marts, key=len, reverse=True) if name in stem), None)
            model = marts.get(mart) if mart else None
            br = sorted(r.id for r in self.pr.rules if r.kind == "BR" and mart and r.subject.startswith(f"mart:{mart}:")
                        and stem.endswith("_" + r.subject.rsplit(":", 1)[-1]))
            res = results.get(stem)
            self.rules.append(DqRule(
                f"singular:{stem}", model.name if model else "pipeline", model.layer if model else "", "",
                f"singular test {code(str(f.relative_to(self.p.root)))}", "Accuracy" if stem.startswith("reconcile") else "Validity",
                "100 % (no row returned)", "Critical", "business", res.get("status") if res else None,
                self.s.model_page(model) if model else "", br))

    def _reconciliation(self) -> None:
        for t in self.p.tables:
            r = self.s.recon(t.qualified)
            verdict = r.get("verdict") if r else None
            if r and r.get("control_fired") is False:
                verdict = "unverified"
            self.rules.append(DqRule(
                f"recon:{t.qualified}", t.qualified, "source → bronze", "",
                "source and bronze agree: V1 counts, V2 bucket hashes, V3 row hashes", "Accuracy",
                "0 divergences in every tier; the planted control detected", "Critical", "technical", verdict,
                self.s.source_page(t)))

    def _check(self) -> None:
        for x in self.p.evidence.check or []:
            metric = str(x.get("metric", ""))
            self.rules.append(DqRule(
                f"check:{metric}", "pipeline", "code", "", f"`lakehouse check`: {esc(str(x.get('method', metric)))}",
                _CHECK_DIMENSION.get(metric, "Completeness"), f"{metric} met as `lakehouse check` decides",
                "Medium", "technical", "pass" if x.get("passed") else "fail", "quality/code-quality.md"))


def _dataset(site: Site, here: str, r: DqRule) -> str:
    return site.link(here, r.page, r.dataset) if r.page else code(r.dataset)


_PATTERN_MIN = 6


def _shape(r: DqRule) -> tuple[str, str, str, str]:
    """A rule's check with its own column and the names it mentions replaced: (check, dimension,
    severity, kind). Rules that differ only by their column have one shape."""
    e = r.expression
    if r.column:
        e = re.sub(re.escape(r.column), "the column", e, flags=re.I)
    e = re.sub(r" is one of .*", " is one of its listed values", e)
    e = re.sub(r"\b[A-Za-z][A-Za-z0-9]*_[A-Za-z0-9_]*\b", "…", e)
    e = re.sub(r"'[^']*'", "'…'", e)
    return e, r.dimension, r.severity, r.kind


def dq_page(site: Site, rules: list[DqRule]) -> None:
    here = DQ_PAGE
    body = site.evidence_note()
    body += ("Every rule in one form: id, dataset, expression, dimension, threshold, severity, kind and last result. "
             "Each dbt test (generated or written), each singular test, each table's reconciliation and each "
             "`lakehouse check` metric is one rule. **Technical** rules come from source constraints and the generators; "
             "**business** rules check a business rule (`BR-nnn`), a claim from application code, or were described by a person. "
             "Severity: a test that fails the build is Critical, a `warn` test High, a check metric Medium; "
             "`[governance.severity]` in `lakehouse-docs.toml` overrides one by id.\n\n")

    def row(r: DqRule, with_dataset: bool) -> tuple[Any, ...]:
        cells = [r.id] + ([_dataset(site, here, r)] if with_dataset else [])
        return (*cells, code(r.column) if r.column else "—", r.expression, r.dimension, r.threshold, r.severity,
                r.kind + (f" ({', '.join(r.br)})" if r.br else ""), site.status_badge(r.result) if r.result else "not run")

    failing = [r for r in rules if r.failing]
    body += "## Failing rules\n\n"
    body += (table(["Rule", "Dataset", "Column", "Expression", "Dimension", "Threshold", "Severity", "Kind", "Last result"],
                   [row(r, True) for r in sorted(failing, key=lambda r: (SEVERITIES.index(r.severity), r.id))])
             if failing else "_None in the collected evidence._\n")
    body += "\n## Summary\n\n"
    dims = sorted({r.dimension for r in rules})
    kinds = Counter((r.dimension, r.kind) for r in rules)
    body += table(["Dimension", "Technical", "Business", "Failing"],
                  [(d, kinds[(d, "technical")], kinds[(d, "business")], sum(1 for r in failing if r.dimension == d)) for d in dims])
    body += f"\n{len(rules)} rules; {sum(1 for r in rules if r.result is None)} without a result in this evidence.\n"
    heads = ["Rule", "Column", "Expression", "Dimension", "Threshold", "Severity", "Kind", "Last result"]
    recon = [r for r in rules if r.layer == "source → bronze"]
    if recon:
        body += "\n## Source → bronze reconciliation\n\n" + table(heads[:1] + ["Dataset"] + heads[1:], [row(r, True) for r in recon])
    by_ds: dict[tuple[str, str], list[DqRule]] = defaultdict(list)
    for r in rules:
        if r.layer not in ("source → bronze", "code"):
            by_ds[(r.layer, r.dataset)].append(r)
    order = {"silver": 1, "snapshot": 2, "gold": 3}
    # EKOS RFC 0298 R5: rules of one shape (the same check on their own column) are counted once;
    # each dataset's page lists its own rules, and `_model/dq-rules.yaml` holds every one.
    shapes: dict[tuple[str, str, str, str], list[DqRule]] = defaultdict(list)
    for rs in by_ds.values():
        for r in rs:
            shapes[_shape(r)].append(r)
    common = {k for k, v in shapes.items() if len(v) >= _PATTERN_MIN}
    if common:
        body += "\n## Rules by pattern\n\n"
        prow = []
        for k in sorted(common, key=lambda k: (-len(shapes[k]), k)):
            rs = shapes[k]
            results = Counter(site.status_badge(r.result) if r.result else "not run" for r in rs)
            prow.append((k[0], len(rs), len({r.dataset for r in rs}), k[1], k[2], ", ".join(f"{v} {n}" for v, n in sorted(results.items()))))
        body += table(["Check", "Rules", "Datasets", "Dimension", "Severity", "Results"], prow)
        body += "\nEach dataset's page lists its own tests with their last results; `_model/dq-rules.yaml` holds every rule with its id.\n"
    rest = {k: [r for r in rs if _shape(r) not in common] for k, rs in by_ds.items()}
    rest = {k: v for k, v in rest.items() if v}
    if rest:
        body += "\n## Other rules by dataset\n"
    for (layer, _), rs in sorted(rest.items(), key=lambda kv: (order.get(kv[0][0], 5), kv[0][1])):
        body += f"\n### {_dataset(site, here, rs[0])} ({layer or 'pipeline'})\n\n" + table(heads, [row(r, False) for r in rs])
    code_rules = [r for r in rules if r.layer == "code"]
    if code_rules:
        body += "\n## Generated project (`lakehouse check`)\n\n" + table(heads, [row(r, False) for r in code_rules])
    site.add(here, "Data quality rules", 65, body)


# ══ Classification ═════════════════════════════════════════════════════════════════════════════


class Classification:
    def __init__(self, site: Site) -> None:
        self.s, self.p = site, site.p
        gov = site.cfg.governance
        self.default = _cls(gov.get("default-class") or gov.get("default_class"))
        self.overrides: dict[str, dict[str, str]] = {}
        for k, v in (gov.get("classification") or {}).items():
            self.overrides[str(k)] = v if isinstance(v, dict) else {"class": str(v)}
        self.masked = site._masked()
        self.columns: dict[str, tuple[str, str]] = {}   # schema.table.column → (class, why)
        for t in self.p.tables:
            for c in t.columns:
                key = f"{t.qualified}.{c.name}"
                self.columns[key] = self._decide(key, c.pii_candidate)

    def _decide(self, key: str, candidate: str | None) -> tuple[str, str]:
        if key in self.overrides:
            o = self.overrides[key]
            return _cls(o.get("class"), self.default), f"set by a person: {esc(o.get('reason') or 'no reason given')}"
        if key in self.masked:
            return "Restricted", f"approved mask ({self.masked[key]})" + (f"; classifier: {candidate}" if candidate else "")
        if candidate:
            return "Confidential", f"classifier candidate `{candidate}`, *pending review*"
        return self.default, "project default"

    def table_class(self, t: SourceTable) -> str:
        return max((self.columns[f"{t.qualified}.{c.name}"][0] for c in t.columns), key=_rank, default=self.default)

    def model_column(self, m: Model, column: str) -> str:
        roots = [f"{n.relation}.{n.column}" for n, _ in self.s.lin.roots(Node(m.layer, m.name, column))]
        return max((self.columns[k][0] for k in roots if k in self.columns), key=_rank, default=self.default)

    def model_class(self, m: Model) -> str:
        return max((self.model_column(m, c.name) for c in m.columns), key=_rank, default=self.default)


def classification_page(site: Site, cl: Classification) -> None:
    here, p = "governance/data-classification.md", site.p
    body = (f"Four levels: **Public**, **Internal**, **Confidential**, **Restricted**. A column with an approved mask is "
            f"Restricted; a personal-data candidate of the classifier that nobody has reviewed yet is Confidential, marked "
            f"*pending review*; any other column takes the project default (**{cl.default}**, `[governance] default-class`). "
            "A person overrides one column in `[governance.classification]` with a reason. A table takes the highest class "
            "of its columns; a silver or gold column the highest class of the source columns it comes from (a masked value "
            "is still personal data); the source system the highest class of its tables.\n\n")
    tables = sorted(p.tables, key=lambda t: t.qualified)
    system = max((cl.table_class(t) for t in tables), key=_rank, default=cl.default)
    body += f"**Source system ({esc(site.cfg.source_system)}): {system}.**\n\n"
    count = Counter(c for c, _ in cl.columns.values())
    body += table(["Class", "Source columns", "Source tables"],
                  [(c, count[c], sum(1 for t in tables if cl.table_class(t) == c)) for c in reversed(CLASSES)])
    body += "\n## Source tables\n\n" + table(["Table", "Class", "Columns above the default"], [
        (site.link(here, site.source_page(t), t.qualified), cl.table_class(t),
         ", ".join(code(c.name) for c in t.columns if _rank(cl.columns[f"{t.qualified}.{c.name}"][0]) > _rank(cl.default)) or "—")
        for t in tables])
    rows = [(code(k), c, why) for k, (c, why) in sorted(cl.columns.items()) if why != "project default"]
    body += "\n## Columns not at the default\n\n" + (table(["Column", "Class", "Why"], rows) if rows else "_None._\n")
    body += "\n## Silver and gold datasets\n\n" + table(["Dataset", "Layer", "Class", "Columns above the default"], [
        (site.link(here, site.model_page(m), m.name), m.layer, cl.model_class(m),
         ", ".join(code(c.name) for c in m.columns if _rank(cl.model_column(m, c.name)) > _rank(cl.default)) or "—")
        for m in Target(site).models])
    body += "\n## Handling per class\n\n" + manual("classification-handling", "_What each class allows: who may read it, where it may be copied, how long it is kept._")
    site.add(here, "Data classification", 73, body)


# ══ Ownership (RACI) ═══════════════════════════════════════════════════════════════════════════

_RACI = ("R", "A", "C", "I")
_DEFAULT_RACI = {"data owner": "A", "technical owner": "R"}


def _letters(role: str, raci: str) -> set[str]:
    """`raci = "R,C"` (letters only); without it, the role's default letter, if it has one."""
    if raci:
        return {ch for ch in raci.upper() if ch in _RACI}
    return set(_DEFAULT_RACI.get(role.strip().lower(), ""))


def ownership_page(site: Site) -> None:
    here, p, cfg = "governance/data-ownership.md", site.p, site.cfg
    rows_in: list[tuple[str, str, list[str]]] = []   # (label, kind, names it matches)
    for area in sorted({t.schema for t in p.tables}):
        rows_in.append((code(area), "functional area (source)", [area]))
    for m in Target(site).models:
        rows_in.append((site.link(here, site.model_page(m), m.name), f"dataset ({m.layer})",
                        [m.name, m.relation, m.name.removeprefix("gold__"), m.alias or ""]))
    rows, unaccountable = [], 0
    for label, kind, names in rows_in:
        cells: dict[str, list[str]] = {x: [] for x in _RACI}
        for o in cfg.owners:
            if o.scope and not any(n and fnmatch.fnmatchcase(n, o.scope) for n in names):
                continue
            for letter in sorted(_letters(o.role, o.raci)):
                cells[letter].append(esc(o.name) + (f" ({esc(o.role)})" if o.role else ""))
        if kind.startswith("dataset") and not cells["A"]:
            unaccountable += 1
        rows.append((label, kind, *("<br>".join(cells[x]) or "—" for x in _RACI)))
    datasets = sum(1 for _, k, _ in rows_in if k.startswith("dataset"))
    body = ("Responsible, Accountable, Consulted and Informed per functional area and dataset, from `[[owners]]` in "
            "`lakehouse-docs.toml`: `scope` limits a person to an area or a dataset glob (empty: everything), `raci` gives "
            "their letters. Without `raci`, a *Data owner* is Accountable and a *Technical owner* Responsible.\n\n")
    body += f"**Datasets without an accountable owner: {unaccountable} of {datasets}.**\n\n"
    body += table(["Area or dataset", "Kind", "Responsible", "Accountable", "Consulted", "Informed"], rows)
    unplaced = [o for o in cfg.owners if not _letters(o.role, o.raci)]
    if unplaced:
        body += "\nListed without a RACI letter (add `raci`): " + ", ".join(f"{esc(o.name)} ({esc(o.role)})" for o in unplaced) + ".\n"
    body += "\n## Other parties\n\n" + manual("raci-other", "_People and teams consulted or informed that are not in `[[owners]]`._")
    site.add(here, "Data ownership", 74, body)


# ══ Metadata ═══════════════════════════════════════════════════════════════════════════════════


def metadata_page(site: Site, rules: int) -> None:
    here = "governance/metadata.md"
    models = Target(site).models
    cols = sum(len(m.columns) for m in models)
    described = sum(1 for m in models for c in m.columns if c.description)
    body = "Where each kind of metadata about this data product is kept, and how a machine reads it.\n\n"
    body += table(["Metadata", "Kept in", "Shown on", "Machine-readable"], [
        ("Technical: source catalog, bronze plan, types", "`lakehouse.lock.json`; the EKOS ledger",
         site.link(here, "source/index.md", "Source") + ", " + site.link(here, "target/index.md", "Target"),
         "`lakehouse.lock.json`; `ekos export ossie`, `ekos export rdf`"),
        ("Technical: models, columns, tests", "the dbt project; `manifest.json`, `catalog.json`",
         site.link(here, "governance/data-dictionary.md", "Data dictionary"), "dbt `manifest.json` / `catalog.json`"),
        ("Business: terms, marts, rules, requirements", "`lakehouse-docs.toml`, `marts/*.md`, `docs/requirements.yaml`",
         site.link(here, "business/glossary.md", "Glossary") + ", " + site.link(here, "business/business-rules.md", "Business rules"),
         "`_ekos/ids.json` (stable ids); `ekos export linkml` for confirmed source meanings"),
        ("Operational: runs, health, reconciliation, test results", "run facts in the EKOS ledger; collected evidence",
         site.link(here, "quality/index.md", "Data quality") + ", " + site.link(here, "operations/pipeline-catalog.md", "Pipeline catalog"),
         "`lakehouse status --json`, `lakehouse reconcile --json`, dbt `run_results.json`"),
        ("Lineage: system, table, column", "SQL parsed with sqlglot; dbt `ref()` / `source()`",
         site.link(here, "lineage/index.md", "Lineage") + ", " + site.link(here, "lineage/source-to-target-mapping.md", "Source-to-target mapping"),
         "`ekos export rdf` (lineage edges); `ekos sparql`"),
        ("Governance: classification, owners, decisions", "`lakehouse-docs.toml`, `[extensions.lakehouse.pii]`, review decisions in the ledger",
         site.link(here, "governance/data-classification.md", "Classification") + ", " + site.link(here, ADR_INDEX, "Decisions"), "—"),
    ])
    body += f"\n**This data product:** {len(models)} silver and gold datasets, {cols} columns ({described} with a description), {rules} data-quality rules.\n"
    body += ("\n## The machine-readable twin\n\n`_model/` beside these pages (EKOS RFC 0297) holds the same content for tools "
             "and agents: one YAML file per dataset (`datasets/<layer>.<name>.yaml`, with the fields below), the "
             "source-to-target mapping (`stm.csv`), the rule registers (`dq-rules.yaml`, `business-rules.yaml`, "
             "`requirements.yaml`), the stable ids (`ids.json`), one OpenLineage document per job (`openlineage/`, "
             "design-time lineage) and a `manifest.json` with every file's SHA-256. `ekos docs check` tells when "
             "it no longer matches the pages or the ledger. Where it is published is `[docs.twin] publish` in "
             "`ekos.toml`; the other exports above stay where they are.\n")
    body += "\n## Data element fields (ISO/IEC 11179)\n\nWhat each silver and gold column (a data element) carries, and where:\n\n"
    dd = site.link(here, "governance/data-dictionary.md", "Data dictionary")
    body += table(["ISO/IEC 11179 field", "Comes from", "Shown on"], [
        ("Name", "the model column", dd),
        ("Definition", "the source comment or the mart definition; empty when nobody wrote one", dd),
        ("Data type / representation", "the engine type and the logical type", dd),
        ("Permissible values", "`accepted_values` tests and source enum labels", dd),
        ("Classification", "the rules of the classification page", dd),
        ("Provenance", "the column's lineage roots and transformation steps", dd),
        ("Steward", "`[[owners]]`, per dataset", site.link(here, "governance/data-ownership.md", "Data ownership")),
    ])
    body += "\n## Retention of metadata\n\n" + manual("metadata-retention", "_Who keeps the metadata stores, how long run evidence is kept, and where it is backed up._")
    site.add(here, "Metadata management", 75, body)


# ══ Decisions ══════════════════════════════════════════════════════════════════════════════════

_PLATFORM = [
    ("load-engine", "Load engine: Trino connectors", "EKOS must stay out of the data path.",
     "Trino `postgresql` → `iceberg` connectors move rows; EKOS only generates SQL.",
     "Large tables load through one connection unless key-range splitting applies.", ("source-catalog", "target-catalog", "full-refresh-max-rows")),
    ("change-capture", "Change capture: watermark + key-set diff", "No Kafka/Debezium in a self-serve install.",
     "Incremental only where a BEFORE UPDATE trigger proves the watermark; deletes by key-set diff.",
     "Updates without a proven watermark need full loads; reconciliation catches divergence.", ("watermarks",)),
    ("transforms", "Transforms: dbt-trino", "Readable, testable code that EKOS can compile back for lineage.",
     "Silver generated deterministically; gold drafted from descriptions.", "Hand edits are detected as drift and kept, not overwritten.", ()),
    ("orchestrator", "Orchestrator: Dagster (generated project)", "Asset model matches medallion layers.",
     "Dagster project generated outside the core.", "Replaceable later (e.g. Airflow).", ("bronze-schedule", "maintenance-schedule")),
    ("catalog", "Catalog: Polaris (Iceberg REST)", "Open REST catalog.", "Bronze, silver and gold are Iceberg tables in Polaris.",
     "Pin versions; REST catalogs evolve fast.", ("target-catalog", "namespace-prefix")),
    ("gold-authorship", "Gold authorship: draft, check, approve", "Business meaning is never inferred unconfirmed.",
     "A model drafts gold SQL under an anti-invention check; stakeholder + data engineer approve by merge.", "Vague descriptions come back as questions.", ()),
]


@dataclass
class Adr:
    subject: str
    title: str
    status: str
    kind: str
    context: str
    decision: str
    consequences: str
    evidence: str = ""
    id: str = ""

    @property
    def path(self) -> str:
        return f"{ADR_DIR}/{self.id}-{re.sub(r'[^a-z0-9]+', '-', self.title.lower()).strip('-')[:64].rstrip('-')}.md"


def _setting(v: Any) -> str:
    if isinstance(v, dict):
        return f"{len(v)} entries" if len(v) > 3 else ", ".join(f"{code(k)} = {code(str(x))}" for k, x in sorted(v.items()))
    return code(str(v))


def _load_pattern(t: SourceTable) -> tuple[str, str]:
    deletes = "deletes by key-set diff" if t.keyset_deletes else "no delete detection"
    if t.mode == "incremental":
        return f"incremental:{t.keyset_deletes}", f"Load pattern: incremental on a watermark, {deletes}"
    return f"{t.mode}:{t.keyset_deletes}", f"Load pattern: {t.mode} load, {deletes}"


def collect_adrs(site: Site) -> list[Adr]:
    p, settings = site.p, site.p.settings
    adrs: list[Adr] = []
    for i, (key, title, ctx, dec, cons, keys) in enumerate(_PLATFORM, 1):
        subject = f"platform:{key}"
        if subject not in site.ids.known["ADR"]:
            site.ids.claim("ADR", subject, i)
        # The project keeps the lock's settings in snake_case; the page names them as the lock writes them.
        used = [f"{code(k)}: {_setting(settings[k.replace('-', '_')])}" for k in keys if k.replace("-", "_") in settings]
        adrs.append(Adr(subject, title, "Accepted", "platform", ctx + (" Settings in the plan: " + "; ".join(used) + "." if used else ""), dec, cons))
    patterns: dict[str, tuple[str, list[SourceTable]]] = {}
    for t in p.tables:
        key, title = _load_pattern(t)
        patterns.setdefault(key, (title, []))[1].append(t)
    for key, (title, tables) in sorted(patterns.items()):
        adrs.append(Adr(f"load:{key}", title, "Accepted", "load pattern",
                        "Each source table gets the cheapest load mode its catalog facts prove safe.",
                        f"{len(tables)} tables load this way; the generator recorded the evidence for each.",
                        "A table changes pattern when its evidence changes (a trigger appears or disappears); the plan records it.",
                        _tables_evidence(site, tables)))
    masked = site._masked()
    if masked:
        adrs.append(Adr("masking", "Masking of personal data in silver", "Accepted", "review",
                        "The name classifier proposes personal-data columns; nothing is masked without approval.",
                        f"{len(masked)} columns are masked in silver as approved in `[extensions.lakehouse.pii]`.",
                        "Bronze keeps source values: restrict bronze to the pipeline's service identities.",
                        table(["Column", "Method"], [(code(k), v) for k, v in sorted(masked.items())])))
    if p.refused:
        adrs.append(Adr("refused", "Refused tables", "Accepted", "review",
                        "A table with any column that has no faithful Iceberg landing would lose data in bronze.",
                        f"{len(p.refused)} tables are refused whole; bronze never drops a column.",
                        "Their data is not in the lakehouse until the landing is solved.",
                        table(["Table", "Reasons"], [(code(r.qualified), "; ".join(r.reasons)) for r in p.refused])))
    site.ids.reserve("ADR", [a.subject for a in adrs])
    for a in adrs:
        a.id = site.ids.get("ADR", a.subject)
    adrs.sort(key=lambda a: a.id)
    return adrs


def _tables_evidence(site: Site, tables: list[SourceTable]) -> str:
    here = ADR_INDEX   # any page in the ADR folder: links are relative to the folder
    return table(["Table", "Watermark", "Evidence", "Notes"], [
        (site.link(here, site.source_page(t), t.qualified), code(t.watermark), "; ".join(t.mode_evidence) or "—", "; ".join(t.mode_notes))
        for t in sorted(tables, key=lambda t: t.qualified)])


def adr_pages(site: Site, adrs: list[Adr]) -> None:
    for a in adrs:
        # EKOS RFC 0298 R1: what the record is, in a sentence, before its fields.
        body = (f"This decision record says what was decided about the {a.kind}, why, and what follows from it.\n\n"
                f"- **Status:** {a.status}\n- **Kind:** {a.kind}\n\n## Context\n\n{a.context}\n\n## Decision\n\n{a.decision}\n\n")
        # An ADR keeps all its sections (RFC 0296): an empty one says so in a sentence, which the
        # decision's owner replaces (EKOS RFC 0298 R9: no prompt is shown).
        body += "## Alternatives\n\n" + manual(f"{a.id.lower()}-alternatives", "Not recorded yet: the options considered and why they were not taken.")
        body += "\n## Rationale\n\n" + manual(f"{a.id.lower()}-rationale", "Not recorded yet: why this option, the forces that decided it.")
        body += f"\n## Consequences\n\n{a.consequences}\n"
        if a.evidence:
            body += "\n## Evidence\n\n" + a.evidence
        site.add(a.path, f"{a.id} — {a.title}", 30 + int(a.id.split("-")[1]), body)
    here = ADR_INDEX
    body = ("One record per decision: context, decision, alternatives, rationale, consequences and status (Proposed, "
            "Accepted, Deprecated, Superseded). Platform decisions come from RFC 0190 with the plan's settings; load "
            "patterns list their tables and the evidence for each; masking and refused tables are review decisions.\n\n")
    body += table(["ADR", "Decision", "Kind", "Status"], [(site.link(here, a.path, a.id), esc(a.title), a.kind, a.status) for a in adrs])
    body += ("\n## Registers\n\n- " + site.link(here, RISKS, "Risk register") + "\n- " + site.link(here, DEBT, "Technical debt register") + "\n")
    body += "\n## Project decisions\n\n" + manual("adr-project", "_Add decisions specific to this project (ADR-1xx): context, decision, consequences, date, approver._")
    site.add(here, "Architecture decision records", 21, body)
    site.add(OLD_DECISIONS, "Architecture decisions (moved)", 22,
             "The decision log is now one record per decision: see " + site.link(OLD_DECISIONS, ADR_INDEX, "Architecture decision records") + ".\n")


# ══ Registers ══════════════════════════════════════════════════════════════════════════════════


def _impact(site: Site, dataset: str) -> str:
    """Datasets that read this one, from the dbt graph (`ref`)."""
    p = site.p
    t = p.table(dataset)
    name = t.model if t else dataset
    seen, stack = set(), [name]
    while stack:
        for m in p.consumers_of(stack.pop()):
            if m.name not in seen:
                seen.add(m.name)
                stack.append(m.name)
    first = [name] if t and name in p.models else []
    out = first + sorted(seen)
    return f"{len(out)} dataset{'s' if len(out) != 1 else ''}: " + ", ".join(code(x) for x in out[:6]) + (" …" if len(out) > 6 else "") if out else "—"


def risks_page(site: Site, rules: list[DqRule], cl: Classification) -> None:
    here, rows = RISKS, []
    for r in rules:
        if r.failing and r.severity == "Critical":
            rows.append(("High", f"Rule {r.id} fails: {r.expression}", site.link(here, DQ_PAGE, r.id) + f" ({site.status_badge(r.result)})", _impact(site, r.dataset)))
    for h in site.p.evidence.status or []:
        if h.get("state") in ("failing", "unverified", "late"):
            rows.append(("High" if h.get("state") != "late" else "Medium", f"{code(h.get('table'))} ({h.get('layer')}) is {h.get('state')}" + (f": {esc(h['cause'])}" if h.get("cause") else ""),
                         site.link(here, "quality/health.md", "Pipeline health"), _impact(site, str(h.get("table")))))
    pending = sorted(k for k, (c, why) in cl.columns.items() if "pending review" in why)
    if pending:
        rows.append(("Medium", f"{len(pending)} personal-data candidates not reviewed: " + ", ".join(code(k) for k in pending[:8]) + (" …" if len(pending) > 8 else ""),
                     site.link(here, "governance/data-classification.md", "Data classification"), "reach silver and gold unmasked until reviewed"))
    if site.p.refused:
        rows.append(("Medium", f"{len(site.p.refused)} source tables refused: their data is not in the lakehouse", site.link(here, ADR_INDEX, "Refused tables ADR"), "—"))
    rows.sort(key=lambda r: SEVERITIES.index(r[0]))
    body = site.evidence_note()
    body += ("Risks this data product's own evidence shows: failing Critical data-quality rules, tables whose pipeline "
             "state is failing, unverified or late, personal data not yet reviewed and refused tables. Impact is what reads "
             "the dataset downstream. Mitigation is for a person to write.\n\n")
    body += table(["Severity", "Risk", "Evidence", "Impact"], rows) if rows else "_No risk in the collected evidence._\n"
    body += "\n## Mitigations\n\n" + manual("risk-mitigations", "_Per risk: the mitigation, its owner and the date it is due._")
    site.add(here, "Risk register", 40, body)


def debt_page(site: Site) -> None:
    here, rows = DEBT, []
    for x in site.p.evidence.check or []:
        if not x.get("passed"):
            gaps = x.get("gaps") or []
            rows.append((f"`lakehouse check`: {esc(str(x.get('metric')))}", f"{x.get('measured')}/{x.get('of')}",
                         ", ".join(code(str(g)) for g in gaps[:10]) + (f" … {len(gaps) - 10} more" if len(gaps) > 10 else ""),
                         site.link(here, "quality/code-quality.md", "Code quality")))
    for tr in site.partial_specs:
        rows.append((f"{tr}: logic only partly described", "—", "steps shown as raw SQL", site.link(here, "target/transformations/index.md", "Transformations")))
    body = site.evidence_note()
    body += ("Quality metrics of the generated project below their target, and transformation specifications whose logic "
             "could only partly be described. Each is work owed, not a defect in the data.\n\n")
    body += table(["Debt", "Measured", "Where", "Evidence"], rows) if rows else "_None in the collected evidence._\n"
    body += "\n## Plan\n\n" + manual("debt-plan", "_Which debt is paid down when, and by whom._")
    site.add(here, "Technical debt register", 41, body)


def build(site: Site, pr: Processing) -> None:
    rules = Quality(site, pr).collect()
    site.dq_rules = rules
    dq_page(site, rules)
    cl = Classification(site)
    site.classification = cl
    classification_page(site, cl)
    ownership_page(site)
    metadata_page(site, len(rules))
    adr_pages(site, collect_adrs(site))
    risks_page(site, rules, cl)
    debt_page(site)
