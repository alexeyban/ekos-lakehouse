"""EKOS RFC 0294: processing documentation.

* ``lineage/source-to-target-mapping.md`` and ``lineage/stm/*.md``: one row per target column, per
  layer pair, with expression, type conversion, default, null handling, tests and rule ids;
* ``target/transformations/``: one specification per silver, gold or translated model and per
  snapshot, with numbered logic steps rendered from the SQL (``steps.py``);
* ``business/business-rules.md`` (``BR-nnn``) and ``business/requirements.md`` (``REQ-nnn`` a person
  wrote, ``CON-nnn`` the systems enforce);
* ``operations/pipeline-catalog.md`` and ``operations/error-handling.md``.

Every statement comes from the plan, the dbt project, the mart definitions, ``lakehouse-docs.toml``,
the requirements file or the collected evidence. Ids are stable across runs (``ids.py``).
"""

from __future__ import annotations

import re
import statistics
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING, Any

import yaml

from .lineage import Node, _resolve_jinja, dialect_of
from .md import code, esc, m_id, m_label, manual, mermaid, slug, table
from .models import Target
from .project import Model, Snapshot, SourceTable, Test
from .steps import PATTERN_MIN, Logic, Step, collapse_steps, describe

if TYPE_CHECKING:
    from .pages import Site

STM = "lineage/source-to-target-mapping.md"
STM_PAGES = {
    "source-bronze": ("lineage/stm/source-to-bronze.md", "Source → bronze"),
    "bronze-silver": ("lineage/stm/bronze-to-silver.md", "Bronze → silver"),
    "silver-gold": ("lineage/stm/silver-to-gold.md", "Silver → gold"),
    "gold-source": ("lineage/stm/gold-to-source.md", "Gold back to source"),
}
TR_INDEX = "target/transformations/index.md"
RULES = "business/business-rules.md"
REQS = "business/requirements.md"
CATALOG = "operations/pipeline-catalog.md"
ERRORS = "operations/error-handling.md"

# A test generated from a source constraint, and the constraint it checks.
_SOURCE_RULES = {
    "primary-key": "primary key",
    "not-null": "not null",
    "foreign-key": "foreign key",
    "enum-labels": "allowed values",
    "check-constraint": "check constraint",
}
# Tests whose rule comes from application code: business rules (code assumptions), not constraints.
_CODE_RULES = ("code-list", "code-flag", "code-reference")


@dataclass
class Rule:
    """One BR or CON: what it says, where it is implemented and where it is checked."""

    kind: str                       # "BR" | "CON"
    subject: str                    # stable key for ids.json
    statement: str
    category: str
    implemented: list[str] = field(default_factory=list)
    checked: list[tuple[Model, Test]] = field(default_factory=list)
    evidence: str = ""
    also_checked: list[str] = field(default_factory=list)   # singular tests, by name
    columns: set[tuple[str, str]] = field(default_factory=set)   # (model or bronze relation, column)
    id: str = ""


@dataclass
class Requirement:
    subject: str
    id: str
    title: str
    text: str
    source: str
    targets: list[str]


@dataclass
class Spec:
    tr: str
    name: str
    layer: str
    model: Model | None
    snapshot: Snapshot | None
    logic: Logic
    path: str


class Processing:
    def __init__(self, site: Site) -> None:
        self.s = site
        self.p = site.p
        self.t = Target(site)
        self.ids = site.ids
        self.rules: list[Rule] = []
        self.reqs: list[Requirement] = []
        self.req_warnings: list[str] = []
        self.specs: list[Spec] = []
        self.by_column: dict[tuple[str, str], list[str]] = defaultdict(list)

    # ══ collection ═════════════════════════════════════════════════════════════════════════════

    def collect(self) -> None:
        self._constraints()
        self._business_rules()
        self._requirements()
        for kind in ("CON", "BR"):
            self.ids.reserve(kind, [r.subject for r in self.rules if r.kind == kind])
        for r in self.rules:
            r.id = self.ids.get(r.kind, r.subject)
            for col in r.columns:
                self.by_column[col].append(r.id)
        for q in self.reqs:
            for target in q.targets:
                for col in self._targets(target):
                    self.by_column[col].append(q.id)
        self._specs()

    def _targets(self, target: str) -> list[tuple[str, str]]:
        """`gold.mart.column`, `mart.column`, `model.column`, or a whole model → (model, column) pairs."""
        parts = target.split(".")
        for i in (len(parts), len(parts) - 1):
            name, col = ".".join(parts[:i]), ".".join(parts[i:])
            m = self._model_named(name)
            if m:
                cols = [c.name for c in m.columns if not col or c.name == col]
                return [(m.name, c) for c in cols]
        return []

    def _model_named(self, name: str) -> Model | None:
        for m in self.p.models.values():
            if name in (m.name, m.relation, m.name.removeprefix("gold__"), m.alias):
                return m
        return None

    def _constraints(self) -> None:
        p = self.p
        groups: dict[str, Rule] = {}
        for m in self.t.models + sorted(p.other_models, key=lambda x: x.name):
            src = p.table_by_model(m.name)
            for test in m.all_tests():
                if test.rule in _CODE_RULES:
                    continue
                rule = self._constraint_for(m, src, test, groups)
                rule.checked.append((m, test))
                if test.column:
                    rule.columns.add((m.name, test.column))
                elif test.name == "ekos_unique_combination":
                    rule.columns |= {(m.name, str(c).strip('"')) for c in test.args.get("columns", [])}
        for t in p.tables:
            how = f"incremental on {code(t.watermark)}" if t.mode == "incremental" and t.watermark else t.mode
            dele = "; source deletes found by a key-set diff and kept as tombstones" if t.keyset_deletes else ""
            r = Rule("CON", f"load:{t.qualified}", f"{code(t.bronze)} holds every row of {code(t.qualified)} as of the last load ({how}{dele}).",
                     "load mode", [f"bronze loader, plan decision for {code(t.qualified)}"], evidence="; ".join(t.mode_evidence))
            r.columns |= {(t.bronze, c.name) for c in t.columns}
            groups[r.subject] = r
        for s in p.snapshots:
            key = s.unique_key if isinstance(s.unique_key, str) else ", ".join(map(str, s.unique_key or []))
            base = re.search(r"ref\('([^']+)'\)", s.relation)
            when = f"`{s.updated_at}` changes" if s.updated_at else f"a checked column changes ({s.check_cols})"
            groups[f"history:{s.name}"] = Rule(
                "CON", f"history:{s.name}", f"{code(s.alias or s.name)} keeps every version of each {code(key)} row of "
                f"{code(base.group(1) if base else s.relation)}: a new version when {when}.", "history",
                [f"dbt snapshot {code(s.name)} ({s.strategy} strategy)"])
        self.rules += sorted(groups.values(), key=lambda r: r.subject)

    def _constraint_for(self, m: Model, src: SourceTable | None, test: Test, groups: dict[str, Rule]) -> Rule:
        source = code(src.qualified) if src else None
        col = code(test.column) if test.column else ""
        if test.rule == "primary-key" or (test.name == "unique" and not test.rule):
            key = f"pk:{m.name}"
            pk = ", ".join(code(k) for k in (src.primary_key if src else [test.column or ""]))
            stmt = f"{code(m.relation)} has one row per {pk}."
            impl = [f"source primary key of {source}"] if src and test.rule else [f"`unique` test on {code(m.name)}"]
            return groups.setdefault(key, Rule("CON", key, stmt, "primary key", impl, evidence=test.evidence or ""))
        if test.rule == "not-null" or (test.name == "not_null" and not test.rule):
            key = f"not-null:{m.name}"
            rule = groups.setdefault(key, Rule("CON", key, "", "not null", [f"NOT NULL columns of {source}"] if src and test.rule else [f"`not_null` tests on {code(m.name)}"], evidence=test.evidence or ""))
            cols = sorted({c for mm, c in rule.columns} | {test.column or ""})
            rule.statement = f"{code(m.relation)}: {', '.join(code(c) for c in cols)} never NULL."
            return rule
        if test.name == "ekos_unique_combination":
            cols = [str(c).strip('"') for c in test.args.get("columns", [])]
            key = f"grain:{m.name}"
            mart = self.s._mart(m)
            return groups.setdefault(key, Rule("CON", key, f"{code(m.relation)} has one row per {', '.join(code(c) for c in cols)}.", "grain",
                                               [f"mart definition {code(mart.path)} (grain)"] if mart else [f"SQL of {code(m.name)}"]))
        key = f"test:{m.name}:{test.column or '_model_'}:{test.rule or test.name}"
        category = _SOURCE_RULES.get(test.rule or "", test.name.replace("_", " "))
        if test.name == "relationships":
            stmt = f"{code(m.name)}.{col} references {test.describe().removeprefix('relationships → ')}."
        elif test.name == "accepted_values":
            stmt = f"{code(m.name)}.{col} takes only the values {test.values_text()}."
        else:
            stmt = test.description or f"{code(m.name)}{'.' + col if col else ''}: {test.describe()}."
        impl = [f"{category} of {source}"] if src and test.rule in _SOURCE_RULES else [f"dbt test on {code(m.name)}"]
        return groups.setdefault(key, Rule("CON", key, stmt, category, impl, evidence=test.evidence or ""))

    def _business_rules(self) -> None:
        for m in sorted(self.p.gold, key=lambda x: x.name):
            self.rules += self._mart_rules(m)
        self.rules += self._glossary_rules()
        for m in self.t.models:
            self.rules += [r for test in m.all_tests() if (r := self._test_rule(m, test))]

    def _mart_rules(self, m: Model) -> list[Rule]:
        """A mart's dimensions, measures and filters, as written in its definition."""
        mart = self.s._mart(m)
        if not mart:
            return []
        out = []
        name = m.name.removeprefix("gold__")
        singular = self._singular_tests(name)
        results = self.p.evidence.test_results()
        evidence = f"mart definition {code(mart.path)}"
        for kind, items in (("dimension", mart.dimensions), ("measure", mart.measures)):
            for term, definition in sorted(items.items()):
                r = Rule("BR", f"mart:{name}:{term}", f"{code(name + '.' + term)} is {esc(definition)}.", f"mart {kind}",
                         [f"{code(m.name)}.{code(term)}: {self._expression(m, term)}"], evidence=evidence)
                r.checked = [(m, x) for x in m.all_tests() if x.column == term]
                r.also_checked = [f"singular test {code(t)} {self.s.status_badge(results[t].get('status')) if t in results else '—'}"
                                  for t in singular if t.endswith(f"_{term}")]
                r.columns.add((m.name, term))
                out.append(r)
        for f in mart.filters:
            r = Rule("BR", f"mart:{name}:filter:{f}", f"{code(name)} counts only rows where {code(f)}.", "mart filter",
                     [f"`where` of {code(m.name)}"], evidence=evidence)
            r.columns |= {(m.name, c.name) for c in m.columns}
            out.append(r)
        return out

    def _glossary_rules(self) -> list[Rule]:
        """Glossary terms a gold mart uses (in its description or its definitions)."""
        texts = {}
        for m in sorted(self.p.gold, key=lambda x: x.name):
            mart = self.s._mart(m)
            terms = (mart.dimensions | mart.measures) if mart else {}
            texts[m.name] = " ".join([m.description, mart.prose if mart else ""] + [f"{k} {v}" for k, v in terms.items()]).lower()
        out = []
        for term, definition in sorted(self.s.cfg.glossary.items(), key=lambda kv: kv[0].lower()):
            low = term.lower()
            where = [name for name, text in texts.items() if re.search(rf"\b{re.escape(low)}", text)]
            if where:
                out.append(Rule("BR", f"glossary:{low}", f"**{esc(term)}**: {esc(definition)}", "glossary term",
                                [f"used by {code(name)}" for name in where], evidence="`lakehouse-docs.toml` glossary"))
        return out

    @staticmethod
    def _test_rule(m: Model, test: Test) -> Rule | None:
        """A test a person described: a business rule. A claim from application code is a
        constraint the data is checked against (EKOS RFC 0298 R7): it goes to the requirements and
        constraints page and the data-quality register, not to the business rules."""
        if test.rule in _CODE_RULES:
            r = Rule("CON", f"code:{m.name}:{test.column}:{test.rule}",
                     f"{code(m.name)}.{code(test.column or '')}: {test.shown()} (from application code).", "code assumption",
                     ["application code"], [(m, test)], evidence=test.evidence or "")
        elif test.description and not test.rule:
            r = Rule("BR", f"described:{m.name}:{test.column}:{test.name}", esc(test.description), "described test",
                     [f"dbt test on {code(m.name)}"], [(m, test)])
        else:
            return None
        if test.column:
            r.columns.add((m.name, test.column))
        return r

    def _singular_tests(self, mart: str) -> list[str]:
        d = self.p.root / "dbt" / "tests" / "gold"
        return sorted(x.stem for x in d.glob(f"*{mart}*.sql")) if d.exists() else []

    def _expression(self, m: Model, column: str) -> str:
        ups = self.s.lin.up.get(Node(m.layer, m.name, column), [])
        tr = sorted({e.transform for e in ups})
        return ", ".join(code(x) for x in tr) or "—"

    def _requirements(self) -> None:
        cfg, p = self.s.cfg, self.p
        raw: list[dict[str, Any]] = list(cfg.requirements)
        path = Path(cfg.requirements_file) if cfg.requirements_file else p.root / "docs" / "requirements.yaml"
        if not path.is_absolute():
            path = p.root / path
        if path.exists():
            doc = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
            raw += list(doc.get("requirements", []) if isinstance(doc, dict) else doc)
        written: dict[str, list[str]] = defaultdict(list)
        for mart in p.marts:
            for r in mart.implements:
                written[r].append(mart.mart)
        for item in raw:
            title = str(item.get("title") or item.get("text") or "").strip()
            if not title:
                self.req_warnings.append(f"a requirement without a title or text was left out: {item}")
                continue
            subject = f"req:{title}"
            stated = str(item.get("id") or "")
            m = re.fullmatch(r"REQ-(\d+)", stated)
            if m and not self.ids.claim("REQ", subject, int(m.group(1))):
                self.req_warnings.append(f"{stated} is already used by another requirement; {title!r} got a new id")
            rid = self.ids.get("REQ", subject)
            targets = [str(x) for x in item.get("implemented_by", item.get("implemented-by", [])) or []]
            targets += written.get(rid, [])
            self.reqs.append(Requirement(subject, rid, title, str(item.get("text") or "").strip(), str(item.get("source") or ""), targets))
        self.reqs.sort(key=lambda r: r.id)

    def _specs(self) -> None:
        p = self.p
        models = self.t.models + sorted(p.other_models, key=lambda x: x.name)
        subjects = [f"model:{m.name}" for m in models] + [f"snapshot:{s.name}" for s in p.snapshots]
        self.ids.reserve("TR", subjects)
        for m in models:
            tr = self.ids.get("TR", f"model:{m.name}")
            logic = describe(_resolve_jinja(m.sql, sources_are_models=m.engine == "duckdb"), dialect_of(m))
            self.specs.append(Spec(tr, m.name, m.layer, m, None, logic, f"target/transformations/{tr}-{slug(m.name)}.md"))
        for s in sorted(p.snapshots, key=lambda x: x.name):
            tr = self.ids.get("TR", f"snapshot:{s.name}")
            self.specs.append(Spec(tr, s.name, "snapshot", None, s, _snapshot_logic(s), f"target/transformations/{tr}-{slug(s.name)}.md"))
        self.specs.sort(key=lambda x: x.tr)

    # ══ helpers ════════════════════════════════════════════════════════════════════════════════

    def cite(self, *cols: tuple[str, str]) -> str:
        ids = sorted({i for c in cols for i in self.by_column.get(c, [])}, key=_id_order)
        return ", ".join(ids)

    def tests_on(self, m: Model, column: str) -> str:
        return ", ".join(x.shown() + (" (warn)" if x.severity == "warn" else "") for x in m.all_tests() if x.column == column)

    def result(self, m: Model, t: Test) -> str:
        r = self.s.test_result(m, t)
        return self.s.status_badge(r.get("status")) if r else "—"

    def checked(self, r: Rule, only: Model | None = None) -> str:
        """The tests that check a rule, one line per (model, test kind), with their last results."""
        groups: dict[tuple[str, str], Counter[str]] = defaultdict(Counter)
        for m, t in r.checked:
            if only is None or m is only:
                res = self.s.test_result(m, t)
                groups[(m.name, t.shown())][self.s.status_badge(res.get("status")) if res else "not run"] += 1
        lines = []
        for (model, test), results in sorted(groups.items()):
            n = sum(results.values())
            where = "" if only is not None else f" on {code(model)}"
            lines.append(f"{test}{where}" + (f" ({n} columns)" if n > 1 else "") + ": " + ", ".join(f"{k} {v}" if n > 1 else k for k, v in sorted(results.items())))
        return "<br>".join(lines + r.also_checked) or "—"

    def spec_of(self, name: str) -> Spec | None:
        return next((x for x in self.specs if x.name == name), None)


def _id_order(i: str) -> tuple[int, str]:
    return ({"REQ": 0, "BR": 1, "CON": 2}.get(i.split("-")[0], 3), i)


def _snapshot_logic(s: Snapshot) -> Logic:
    key = s.unique_key if isinstance(s.unique_key, str) else ", ".join(map(str, s.unique_key or []))
    base = re.search(r"ref\('([^']+)'\)", s.relation)
    steps = [Step(f"Read {code(base.group(1) if base else s.relation)}.")]
    if s.strategy == "timestamp" and s.updated_at:
        steps.append(Step(f"For each {code(key)}, add a new version when {code(s.updated_at)} is later than the current version's."))
    elif s.check_cols:
        steps.append(Step(f"For each {code(key)}, add a new version when any of {code(s.check_cols)} differs from the current version."))
    else:
        steps.append(Step(f"For each {code(key)}, add a new version on change ({s.strategy} strategy)."))
    steps.append(Step("Close the previous version: `dbt_valid_to` is set, the new version's `dbt_valid_from` starts."))
    return Logic(steps, {"history (SCD)"})


# ══ pages ══════════════════════════════════════════════════════════════════════════════════════


def _null_handling(expr: str, dropped: list[str], tested: bool, column: str, masked: bool) -> tuple[str, str]:
    """(default, null handling) for one target column, read from its expression and its model."""
    default, notes = "—", []
    m = re.search(r"COALESCE\((.*),\s*('[^']*'|-?\d+(?:\.\d+)?|TRUE|FALSE)\s*\)", expr, re.IGNORECASE)
    if m:
        default = m.group(2)
        notes.append(f"NULL → {m.group(2)}")
    n = re.search(r"NULLIF\((.*?),\s*('[^']*'|-?\d+)\s*\)", expr, re.IGNORECASE)
    if n:
        notes.append(f"{n.group(2)} → NULL")
    if any(f"`{column}`" in d or d.endswith(f".{column}` is NULL") for d in dropped if "is NULL" in d):
        notes.append("rows with NULL dropped")
    if masked:
        notes.append("masked")
    if tested:
        notes.append("NULL fails the `not_null` test")
    return default, "; ".join(notes) or "kept as is"


def _type_change(a: str, b: str) -> str:
    if not a and not b:
        return "—"
    if a.lower() == b.lower() or not b:
        return code(a) + " (same)"
    return f"{code(a or '?')} → {code(b)}"


Rows = tuple[list[tuple[Any, ...]], int, int]   # rows, columns, complete columns


def _bronze_rows(pr: Processing) -> Rows:
    s, here = pr.s, STM_PAGES["source-bronze"][0]
    rows = []
    for t in pr.p.tables:
        for c in t.columns:
            expr = "pass-through" if c.expr.strip('"') == c.name else code(c.expr)
            rows.append((
                code(f"{t.bronze}.{c.name}"), s.link(here, s.source_page(t), f"{t.qualified}.{c.name}"), expr,
                _type_change(c.pg_type, c.iceberg_type) + ("" if c.lossiness == "exact" else f" [{c.lossiness}]"),
                "source default" if c.has_default else "—", "NOT NULL in the source" if c.not_null else "nullable, kept as is",
                "—", pr.cite((t.bronze, c.name)),
            ))
    # The plan maps every bronze column explicitly: each row is complete.
    return rows, len(rows), len(rows)


def _model_rows(pr: Processing, pair: str, layer: str) -> Rows:
    here = STM_PAGES[pair][0]
    rows, complete = [], 0
    for m in sorted((x for x in pr.p.models.values() if x.layer == layer), key=lambda x: x.name):
        spec = pr.spec_of(m.name)
        logic = spec.logic if spec else Logic()
        for c in m.columns:
            if c.name.startswith("_ekos"):
                continue
            row, ok = _model_row(pr, here, m, c.name, logic)
            rows.append(row)
            complete += ok
    return rows, len(rows), complete


def _model_row(pr: Processing, here: str, m: Model, column: str, logic: Logic) -> tuple[tuple[Any, ...], bool]:
    ups = pr.s.lin.up.get(Node(m.layer, m.name, column), [])
    srcs = sorted({e.src.label for e in ups})
    trs = sorted({e.transform for e in ups})
    expr = "<br>".join(x if x.startswith("pass-through") else code(x) for x in trs) or "—"
    up_types = sorted({_upstream_type(pr, e.src) for e in ups} - {""})
    ty = pr.t.engine_type(m, column)
    col = m.column(column)
    tested = bool(col) and any(x.name == "not_null" for x in col.tests)
    default, nulls = _null_handling(" ".join(trs), logic.dropped, tested, column, column in logic.masked)
    ok = bool(ups) and all(e.kind != "inferred" for e in ups) and bool(ty)
    row = (
        pr.s.link(here, pr.s.model_page(m), f"{m.name}.{column}"), "<br>".join(code(x) for x in srcs) or "—", expr,
        _type_change(" / ".join(up_types), ty), default, nulls, pr.tests_on(m, column) or "—",
        pr.cite((m.name, column)) + ("" if ok else " ⚠ incomplete"),
    )
    return row, ok


def _gold_back_rows(pr: Processing) -> Rows:
    s, p, here = pr.s, pr.p, STM_PAGES["gold-source"][0]
    rows, total, complete = [], 0, 0
    for m in sorted(p.gold, key=lambda x: x.name):
        for c in m.columns:
            roots = pr.s.lin.roots(Node("gold", m.name, c.name))
            total += 1
            complete += bool(roots)
            for n, path in roots or [(None, [])]:
                src = p.table(n.relation) if n else None
                sc = src.column(n.column) if src and n else None
                rows.append((
                    s.link(here, s.model_page(m), f"{m.name.removeprefix('gold__')}.{c.name}"),
                    s.link(here, s.source_page(src), n.label) if src and n else "⚠ no source",
                    " → ".join(e.transform if e.transform.startswith("pass-through") else code(e.transform) for e in path) or "—",
                    _type_change(sc.pg_type if sc else "", pr.t.engine_type(m, c.name)), pr.cite((m.name, c.name)),
                ))
    return rows, total, complete


def _stm_shape(row: tuple[Any, ...]) -> tuple[str, str]:
    """A row's expression with its own column replaced, and its type change: rows that differ only
    by the column they map have one shape."""
    target = re.sub(r"[\[\]`]", "", str(row[0]).split("](")[0])
    col = target.rsplit(".", 1)[-1]
    expr = str(row[2])
    if col:
        expr = re.sub(re.escape(col), "{c}", expr, flags=re.I)
    ty = re.sub(r"\s+", " ", str(row[3]))
    return expr, ty


def _stm_pattern(rows: list[tuple[Any, ...]]) -> tuple[list[tuple[Any, ...]], str]:
    """EKOS RFC 0298 R5: rows of one shape — the same expression on their own column, the same
    type change — six or more times are counted in one line each; only the others are listed.
    Each model's page keeps its full column mapping, and the twin's `stm.csv` holds every row."""
    groups: dict[tuple[str, str], int] = {}
    for r in rows:
        if "incomplete" not in str(r[-1]):
            k = _stm_shape(r)
            groups[k] = groups.get(k, 0) + 1
    common = {k for k, n in groups.items() if n >= PATTERN_MIN}
    if not common:
        return rows, ""
    rest = [r for r in rows if "incomplete" in str(r[-1]) or _stm_shape(r) not in common]
    lines = []
    for (expr, ty), n in sorted(groups.items(), key=lambda x: (-x[1], x[0])):
        if (expr, ty) not in common:
            continue
        if "WHEN 'Y' THEN TRUE" in expr and "boolean" in ty:
            lines.append(f"- {n} Y/N flags become booleans (`Y` true, `N` false).")
        elif expr.startswith("pass-through") or re.fullmatch(r'`\w+\."\{c\}"`', expr):
            lines.append(f"- {n} columns are read unchanged: {ty}.")
        else:
            lines.append(f"- {n} columns are each {expr.replace('{c}', 'the column')}: {ty}.")
    said = (f"Of {len(rows)} columns, {len(rows) - len(rest)} follow {len(lines)} pattern(s); the {len(rest)} others "
            "are listed below. Each model's page shows every one of its columns with its source and transform.\n\n"
            + "\n".join(lines) + "\n\n")
    return rest, said


def stm(pr: Processing) -> None:
    s = pr.s
    built = {
        "source-bronze": _bronze_rows(pr),
        "bronze-silver": _model_rows(pr, "bronze-silver", "silver"),
        "silver-gold": _model_rows(pr, "silver-gold", "gold"),
        "gold-source": _gold_back_rows(pr),
    }
    head = ["Target column", "Source column", "Expression", "Type (source → target)", "Default", "Null handling", "DQ tests", "Rules"]
    intro = {
        "source-bronze": "Every bronze column from the deployed plan's mapping: expression, the PostgreSQL → Iceberg type and its lossiness.",
        "bronze-silver": "Every silver column, parsed from the dbt SQL. Bronze row metadata (`_ekos_*`) is left out.",
        "silver-gold": "Every gold column, parsed from the mart SQL.",
        "gold-source": "Every gold column back to the source columns it derives from, with the transform at each layer.",
    }
    for key, (path, title) in STM_PAGES.items():
        h = ["Gold column", "Source column", "Transform chain (bronze → silver → gold)", "Type (source → gold)", "Rules"] if key == "gold-source" else head
        rows = built[key][0]
        body = intro[key] + " Rule ids: " + s.link(path, REQS, "requirements and constraints") + ", " + s.link(path, RULES, "business rules") + ".\n\n"
        if key != "gold-source":
            body_rows, said = _stm_pattern(rows)
            body += said
            rows = body_rows
        s.add(path, f"Source-to-target mapping: {title.lower()}", 52 + list(STM_PAGES).index(key),
              body + table(h, rows, none="Every column follows the patterns above."))
    summary = [(s.link(STM, path, title), built[k][1], built[k][2], built[k][1] - built[k][2]) for k, (path, title) in STM_PAGES.items()]
    body = (
        "One row per target column: where it comes from, the expression, the type conversion, the default, how NULLs are "
        "handled, the data-quality tests on it and the rules it carries (`REQ` stated requirements, `BR` business rules, "
        "`CON` implemented constraints). A row is **complete** when its source is resolved from the SQL (not matched by "
        "name) and its target type is known.\n\n"
    )
    body += table(["Layer pair", "Columns", "Complete", "Incomplete"], summary)
    body += "\nEach model's page also lists its columns' sources and transforms; the gold mart pages draw them.\n"
    s.add(STM, "Source-to-target mapping", 51, body)
    s.add("lineage/column-lineage.md", "Column lineage (moved)", 59,
          f"This page moved: the column-level mapping is now the {s.link('lineage/column-lineage.md', STM, 'source-to-target mapping')}.\n")


def _upstream_type(pr: Processing, n: Node) -> str:
    if n.layer == "bronze":
        t = next((x for x in pr.p.tables if x.bronze == n.relation), None)
        c = t.column(n.column) if t else None
        return c.iceberg_type if c else ""
    m = pr.p.models.get(n.relation)
    return pr.t.engine_type(m, n.column) if m else ""


def transformations(pr: Processing) -> None:
    s = pr.s
    rows = []
    for x in pr.specs:
        out = s.link(TR_INDEX, s.model_page(x.model), x.name) if x.model else code(x.snapshot.alias or x.name if x.snapshot else x.name)
        rows.append((s.link(TR_INDEX, x.path, x.tr), out, x.layer, ", ".join(x.logic.kinds()), "partial" if x.logic.partial else "complete"))
        _spec_page(pr, x)
    n_partial = sum(x.logic.partial for x in pr.specs)
    body = (
        "One specification per transformation: each silver and gold model, each translated model and each snapshot. "
        "The logic is rendered step by step from the SQL; a part no template covers is shown as SQL and marks the "
        "specification **partial**.\n\n"
    )
    body += table(["", ""], [("Specifications", len(pr.specs)), ("Partial", f"{n_partial} ({100 * n_partial // max(len(pr.specs), 1)} %)")])
    body += "\n" + table(["ID", "Output", "Layer", "Type", "Specification"], rows)
    s.add(TR_INDEX, "Transformation specifications", 45, body)


def _owner(pr: Processing) -> str:
    o = next((x for x in pr.s.cfg.owners if "technical" in x.role.lower()), None)
    return f"{esc(o.name)}" + (f" ({esc(o.contact)})" if o and o.contact else "") if o else "_not stated (`owners` in lakehouse-docs.toml)_"


def _inputs(pr: Processing, here: str, m: Model) -> list[str]:
    s, p = pr.s, pr.p
    out = []
    for a, b in m.sources:
        t = next((x for x in p.tables if x.bronze == f"{a}.{b}"), None)
        out.append(code(f"{a}.{b}") + (f" (from {s.link(here, s.source_page(t), t.qualified)})" if t else ""))
    out += [s.link(here, s.model_page(p.models[r]), r) if r in p.models else code(r) for r in m.refs]
    return out


def _spec_page(pr: Processing, x: Spec) -> None:
    s, p, here = pr.s, pr.p, x.path
    sched = code(p.settings.get("bronze_schedule"))
    if x.model:
        m = x.model
        inputs = _inputs(pr, here, m)
        output = f"{code(m.relation)} — {s.link(here, s.model_page(m), 'model page')}"
        runner = "the dbt-duckdb project `gold-duckdb`" if m.engine == "duckdb" else "`dbt build`"
        execution = f"{runner} ({m.materialized}), in the Dagster job `bronze` on {sched}, after its inputs"
        tests = m.all_tests()
    else:
        snap = x.snapshot
        base = re.search(r"ref\('([^']+)'\)", snap.relation) if snap else None
        inputs = [s.link(here, s.model_page(p.models[base.group(1)]), base.group(1)) if base and base.group(1) in p.models else code(snap.relation if snap else "")]
        output = code(snap.alias or snap.name) if snap else ""
        execution = f"`dbt build` (snapshot), in the Dagster job `bronze` on {sched}"
        tests = []
    res = p.evidence.model_results().get(x.name)
    info = [
        ("ID", x.tr), ("Input", "<br>".join(inputs) or "—"), ("Output", output), ("Type", ", ".join(x.logic.kinds())),
        ("Execution", execution), ("Owner", _owner(pr)),
        ("Specification", "partial: a step is shown as SQL" if x.logic.partial else "complete"),
    ]
    if res:
        info.append(("Last run", f"{s.status_badge(res.get('status'))} in {res.get('execution_time', 0):.1f}s"))
    # EKOS RFC 0298 R1: a sentence on what the page covers comes first.
    body = (f"How {output.split(' — ')[0]} is built from {len(inputs)} input(s), step by step, which rules check it "
            "and what happens when a check fails. For engineers changing or reviewing the transformation.\n\n")
    body += table(["", ""], info)
    body += "\n## Logic\n\n" + "\n".join(f"{i}. {line}" for i, line in enumerate(collapse_steps(x.logic.steps), 1)) + "\n"
    cols = {(x.name, c.name) for c in (x.model.columns if x.model else [])}
    rules = [r for r in pr.rules if r.columns & cols or any(mm is x.model for mm, _ in r.checked)]
    body += "\n## Business rules and constraints\n\n" + (_rules_by_pattern(pr, rules, x.model) if rules else "_None._\n")
    body += "\n## Error handling\n\n" + _error_lines(x, tests)
    outputs = [output]
    if x.model:
        outputs.append("run results (status, rows, time) recorded in the ledger by `lakehouse run-report` after each build")
    body += "\n## Outputs\n\n" + "\n".join(f"- {o}" for o in outputs) + "\n- no rejected-records table\n"
    body += "\n## Why\n\n" + manual(f"tr-{slug(x.name)}-why", "_Why this transformation exists, or a link to the architecture decision that decided it._")
    s.add(here, f"{x.tr} {x.name}", 400 + pr.specs.index(x), body)


def _rule_shape(r: Rule) -> tuple[str, str, str]:
    """Rules that differ only by the names they mention have one shape."""
    s = re.sub(r"`[^`]*`|\"[^\"]*\"|'[^']*'", "_", r.statement)
    s = re.sub(r"\b[A-Za-z0-9]*_[A-Za-z0-9_.]*\b|\b[A-Z][A-Z0-9]{2,}\b", "X", s)
    return r.kind, r.category, s


def _rules_by_pattern(pr: Processing, rules: list[Rule], model: Model | None) -> str:
    """EKOS RFC 0298 R5: rules of one shape (a foreign key per column, a code list per column) are
    said once with the count and the columns; the others stay a table."""
    ordered = sorted(rules, key=lambda r: _id_order(r.id))
    groups: dict[tuple[str, str, str], list[Rule]] = defaultdict(list)
    for r in ordered:
        groups[_rule_shape(r)].append(r)
    singles = [r for r in ordered if len(groups[_rule_shape(r)]) < PATTERN_MIN]
    out = table(["ID", "Rule", "Checked by"], [(r.id, r.statement, pr.checked(r, model)) for r in singles]) if singles else ""
    lines = []
    for (_kind, category, _), g in groups.items():
        if len(g) < PATTERN_MIN:
            continue
        cols = sorted({c for r in g for _, c in r.columns}) if all(len(r.columns) == 1 for r in g) else []
        status: Counter[str] = Counter()
        for r in g:
            for m, t in r.checked:
                if model is None or m is model:
                    res = pr.s.test_result(m, t)
                    status[pr.s.status_badge(res.get("status")) if res else "not run"] += 1
        checked = ", ".join(f"{k} {v}" for k, v in sorted(status.items())) or "no test"
        on = f" on {', '.join(code(c) for c in cols)}" if cols else ""
        lines.append(f"- **{len(g)} {category} rules** of one kind, like {g[0].statement.rstrip('.')}{on} "
                     f"({g[0].id} to {g[-1].id}; tests: {checked}).")
    if lines:
        out += ("\n" if out else "") + "\n".join(lines) + "\n"
    return out


def _error_lines(x: Spec, tests: list[Test]) -> str:
    out = []
    if x.logic.dropped:
        out.append("Rows dropped, not kept anywhere: " + "; ".join(x.logic.dropped) + ".")
    else:
        out.append("No row is dropped by a filter.")
    if x.logic.masked:
        out.append("Masked columns: " + ", ".join(code(c) for c in x.logic.masked) + " (the source value is not stored).")
    sev = Counter(t.severity for t in tests)
    if sev.get("error"):
        out.append(f"{sev['error']} test(s) stop the build when they fail: `dbt build` skips the models downstream and the table's health becomes `failing`.")
    if sev.get("warn"):
        out.append(f"{sev['warn']} test(s) only warn: the build continues and the warning is recorded.")
    if not tests:
        out.append("No tests.")
    return "\n".join(f"- {o}" for o in out) + "\n"


def business_rules(pr: Processing) -> None:
    s = pr.s
    rules = [r for r in pr.rules if r.kind == "BR"]
    body = (
        "Rules with business meaning: the definitions of mart dimensions and measures, mart filters, glossary terms the "
        "marts use, assumptions taken from application code and tests that carry a description. Each states where it "
        "is implemented and where it is checked. Constraints the systems enforce are on "
        f"{s.link(RULES, REQS, 'requirements and implemented constraints')}.\n\n"
    )
    body += table(["ID", "Rule", "Kind", "Implemented in", "Checked by", "Evidence"], [
        (r.id, r.statement, r.category, "<br>".join(r.implemented), pr.checked(r), r.evidence)
        for r in sorted(rules, key=lambda r: _id_order(r.id))
    ])
    body += "\n## Notes\n\n" + manual("business-rules-notes", "_Rules only people know: exceptions, the reason behind a rule, who decides changes._")
    s.add(RULES, "Business rules", 12, body)


REQ_FORMAT = """```yaml
# <pipeline>/docs/requirements.yaml (or `requirements = [...]` in lakehouse-docs.toml)
requirements:
  - id: REQ-001              # optional: kept when free, else the next number
    title: Monthly revenue per customer
    text: Finance needs revenue per customer and month, net of refunds.
    source: Retention team brief, 2026-10
    implemented_by: [rentals_by_customer_month.revenue]
```
A mart can also state `implements: [REQ-001]` in its front matter."""


def requirements(pr: Processing) -> None:
    s = pr.s
    cons = [r for r in pr.rules if r.kind == "CON"]
    if pr.reqs:
        body = "Stated requirements (`REQ`) people wrote, then the constraints the systems already enforce (`CON`).\n\n## Stated requirements\n\n"
        body += table(["ID", "Requirement", "Text", "Source", "Implemented by"], [
            (q.id, q.title, q.text, q.source, ", ".join(code(t) for t in q.targets) or "_not linked_") for q in pr.reqs
        ])
    else:
        body = "**Implemented constraints. No stated requirements were provided.** Add them in this format:\n\n" + REQ_FORMAT + "\n"
    if pr.req_warnings:
        body += "\n" + "\n".join(f"> ⚠ {esc(w)}" for w in pr.req_warnings) + "\n"
    body += "\n## Implemented constraints\n\nWhat the source and the pipeline enforce, with where each is checked and the last result.\n\n"
    # EKOS RFC 0298 R5: a kind of constraint with many members (one per table or column) is one
    # row with its count; each is on its transformation specification and in the twin.
    by_kind: dict[str, list[Rule]] = defaultdict(list)
    for r in cons:
        by_kind[r.category].append(r)
    common = {k for k, rs in by_kind.items() if len(rs) >= PATTERN_MIN}
    if common:
        rows = []
        for k in sorted(common, key=lambda k: (-len(by_kind[k]), k)):
            rs = sorted(by_kind[k], key=lambda r: _id_order(r.id))
            rows.append((k, len(rs), f"{rs[0].id} to {rs[-1].id}", "<br>".join(sorted({i for r in rs for i in r.implemented})[:3])))
        body += table(["Kind", "Constraints", "Ids", "Enforced by"], rows)
        body += ("\nEach of these is listed with its columns and last result on the "
                 + s.link(REQS, TR_INDEX, "transformation specification") + " of the table it constrains; "
                 "`_model/requirements.yaml` holds every one.\n\n")
    rest = [r for r in cons if r.category not in common]
    if rest or not common:
        body += table(["ID", "Constraint", "Kind", "Enforced by", "Checked by", "Evidence"], [
            (r.id, r.statement, r.category, "<br>".join(r.implemented),
             pr.checked(r), r.evidence)
            for r in sorted(rest, key=lambda r: _id_order(r.id))
        ])
    s.add(REQS, "Requirements and implemented constraints", 13, body)


def _sla(pr: Processing, word: str) -> str:
    return "<br>".join(f"{esc(k)}: {esc(v)}" for k, v in sorted(pr.s.cfg.sla.items()) if word in k.lower()) or "—"


def catalog(pr: Processing) -> None:
    s, p = pr.s, pr.p
    sched, maint = p.settings.get("bronze_schedule"), p.settings.get("maintenance_schedule")
    status = p.evidence.status or []
    results = p.evidence.model_results()

    def bronze_runs() -> tuple[str, str]:
        runs = [h.get("last_run") or {} for h in status if h.get("layer") == "bronze"]
        if not runs:
            return "—", "—"
        states = Counter(h.get("state") for h in status if h.get("layer") == "bronze")
        ms = [r["duration_ms"] for r in runs if r.get("duration_ms") is not None]
        dur = f"median {statistics.median(ms) / 1000:.1f}s per table ({len(ms)} tables, last run)" if ms else "—"
        return ", ".join(f"{s.status_badge(k)} {n}" for k, n in sorted(states.items())), dur

    def dbt_runs(names: list[str]) -> tuple[str, str]:
        rs = [results[n] for n in names if n in results]
        if not rs:
            return "—", "—"
        st = Counter(r.get("status") for r in rs)
        return ", ".join(f"{s.status_badge(k)} {n}" for k, n in sorted(st.items())), f"{sum(r.get('execution_time', 0) for r in rs):.1f}s in total (last run)"

    owner = _owner(pr)
    rows = []
    state, dur = bronze_runs()
    rows.append(("bronze loads", "Dagster assets (group `bronze`) in job `bronze`", code(sched), f"{len(p.tables)} source table(s) in {code(p.settings.get('source_catalog'))}",
                 f"{len(p.tables)} bronze table(s)", owner, _sla(pr, "bronze"), state, dur))
    layers = [("silver models", "silver", "dbt selection `models/silver`"), ("gold marts", "gold", "dbt selection `models/gold`")]
    for label, layer, kind in layers:
        ms = sorted(m.name for m in p.models.values() if m.layer == layer and m.engine != "duckdb")
        if not ms:
            continue
        ins = "bronze tables" if layer == "silver" else "silver models"
        state, dur = dbt_runs(ms)
        rows.append((label, f"{kind}, `dbt build` in job `bronze`", code(sched), ins, f"{len(ms)} model(s)", owner, _sla(pr, layer), state, dur))
    duck = sorted(m.name for m in p.models.values() if m.engine == "duckdb")
    if duck:
        state, dur = dbt_runs(duck)
        rows.append(("gold marts on DuckDB", "dbt-duckdb project `gold-duckdb` (group `gold_duckdb`) in job `bronze`", code(sched), "silver models",
                     f"{len(duck)} model(s)", owner, _sla(pr, "gold"), state, dur))
    other = sorted(m.name for m in p.other_models)
    if other:
        state, dur = dbt_runs(other)
        rows.append(("translated models", "dbt models outside silver and gold (Pentaho / Talend translations)", code(sched), "bronze tables",
                     f"{len(other)} model(s)", owner, "—", state, dur))
    if p.snapshots:
        state, dur = dbt_runs([x.name for x in p.snapshots])
        rows.append(("history snapshots", "dbt snapshots, `dbt build` in job `bronze`", code(sched), "silver models", f"{len(p.snapshots)} snapshot(s)", owner, "—", state, dur))
    rows.append(("health", "Dagster asset `lakehouse/health` in job `bronze`", code(sched), "every load and build", "alerts, metrics, health states", owner, "—", "—", "—"))
    rows.append(("Iceberg maintenance", "Dagster job `bronze_maintenance_job`", code(maint), "bronze tables", "compacted files, expired snapshots", owner, "—", "—", "—"))
    body = (
        "Every job the pipeline runs: what triggers it, what it reads and writes, who owns it, its freshness target and "
        f"its recorded runs. What to do when one fails is in the {s.link(CATALOG, 'operations/runbooks/index.md', 'runbooks')}; "
        f"how bad records are treated is on {s.link(CATALOG, ERRORS, 'error handling')}.\n\n"
    )
    body += table(["Job", "Kind", "Schedule", "Inputs", "Outputs", "Owner", "Freshness SLA", "Last run", "Recorded time"], rows)
    if not p.evidence.status and not p.evidence.run_results:
        body += "\n> No run evidence collected: last run and time are empty (run `python -m lakehouse_docs collect`).\n"
    nodes = [("bronze", f"bronze loads<br/>{len(p.tables)} tables", None)]
    if p.silver:
        nodes.append(("silver", f"silver<br/>{len(p.silver)} models", "bronze"))
    if p.snapshots:
        nodes.append(("snap", f"snapshots<br/>{len(p.snapshots)}", "silver" if p.silver else "bronze"))
    if p.gold:
        nodes.append(("gold", f"gold<br/>{len(p.gold)} marts", "silver" if p.silver else "bronze"))
    if p.other_models:
        nodes.append(("other", f"translated<br/>{len(p.other_models)} models", "bronze"))
    lines = ["flowchart LR", f'  cron1(("{m_label(str(sched))}"))', f'  cron2(("{m_label(str(maint))}"))', '  subgraph job_bronze["job: bronze"]']
    lines += [f'    {k}["{v}"]' for k, v, _ in nodes] + ['    health["health"]', "  end", "  cron1 --> bronze"]
    lines += [f"  {up} --> {k}" for k, _, up in nodes if up]
    fed = {up for _, _, up in nodes if up}
    lines += [f"  {k} --> health" for k, _, _ in nodes if k not in fed]
    lines += ['  maint["job: bronze_maintenance_job<br/>Iceberg maintenance"]', "  cron2 --> maint"]
    body += "\n## Jobs by layer\n\n" + mermaid("\n".join(lines))
    s.add(CATALOG, "Pipeline catalog", 85, body)


def error_handling(pr: Processing) -> None:
    s, p = pr.s, pr.p
    body = (
        "What happens to records that cannot be loaded or do not pass a rule, layer by layer. The generated pipeline keeps "
        "no rejected-records or quarantine table: a row a filter drops is not stored, a failing test stops what depends on it.\n\n"
    )
    body += "## Bronze\n\n"
    body += ("Tables the plan refused (not loaded):\n\n" + table(["Table", "Reasons"], [(code(r.qualified), "<br>".join(r.reasons)) for r in p.refused])) if p.refused else "No table was refused by the plan.\n"
    lossy = [(code(f"{t.bronze}.{c.name}"), code(c.pg_type), code(c.iceberg_type), c.lossiness, c.rationale) for t in p.tables for c in t.columns if c.lossiness != "exact"]
    body += "\nColumns whose values change on the way to Iceberg:\n\n" + table(["Column", "Source type", "Bronze type", "Class", "Why"], lossy[:200])
    if len(lossy) > 200:
        body += f"\n…and {len(lossy) - 200} more; all are on the {s.link(ERRORS, STM_PAGES['source-bronze'][0], 'source → bronze mapping')}.\n"
    body += "\nA source row deleted between loads becomes a tombstone (`_ekos_op = 'delete'`) when the table has key-set deletes; a failed load sets the table's health to `failing`.\n"
    body += "\n## Silver, gold and translated models\n\n"
    rows = []
    for x in pr.specs:
        if not x.model:
            continue
        tests = x.model.all_tests()
        sev = Counter(t.severity for t in tests)
        rows.append((s.link(ERRORS, x.path, f"{x.tr} {x.name}"), "; ".join(x.logic.dropped) or "none",
                     ", ".join(code(c) for c in x.logic.masked) or "—", sev.get("error", 0), sev.get("warn", 0)))
    body += table(["Transformation", "Rows dropped", "Masked columns", "Tests that stop the build", "Tests that warn"], rows)
    body += (
        "\n## On test failure\n\n"
        "- A test with the default severity (`error`) fails `dbt build`: the models downstream of it are skipped in that "
        "run, the run is recorded with `lakehouse run-report`, and the table's health becomes `failing`.\n"
        "- A test with `severity: warn` (claims from application code) is recorded and the build continues.\n"
    )
    body += "\n## Escalation\n\n" + manual("error-handling-escalation", "_Who is told when a load or a test fails, and how records are corrected at the source._")
    s.add(ERRORS, "Error handling", 86, body)


def system_lineage(site: Site) -> str:
    """The system level of lineage: source system → lakehouse layers → consumers."""
    p, cfg = site.p, site.cfg
    lines = ["flowchart LR", f'  src[("{m_label(cfg.source_system)}<br/>catalog {m_label(str(p.settings.get("source_catalog")))}")]',
             '  subgraph lake["Lakehouse"]', f'    b["bronze<br/>{len(p.tables)} tables"]']
    last = "b"
    if p.silver:
        lines.append(f'    s["silver<br/>{len(p.silver)} models"]')
        lines.append(f"    {last} --> s")
        last = "s"
    if p.gold:
        lines.append(f'    g[["gold<br/>{len(p.gold)} marts"]]')
        lines.append(f"    {last} --> g")
        last = "g"
    lines.append("  end")
    lines.append("  src --> b")
    for i, c in enumerate(cfg.consumers):
        cid = m_id(f"c{i}")
        lines.append(f'  {cid}(["{m_label(c.get("name", "consumer"))}"])')
        lines.append(f"  {last} --> {cid}")
    body = mermaid("\n".join(lines))
    if cfg.consumers:
        body += "\n" + table(["Consumer", "Uses", "Notes"], [(c.get("name", ""), code(c.get("uses", "")), c.get("notes", "")) for c in cfg.consumers])
    else:
        body += "\nNo consumers are stated: add `[[consumers]]` to `lakehouse-docs.toml`.\n"
    return body


def build(site: Site) -> Processing:
    pr = Processing(site)
    pr.collect()
    stm(pr)
    transformations(pr)
    business_rules(pr)
    requirements(pr)
    catalog(pr)
    error_handling(pr)
    site.warnings += [f"requirements: {w}" for w in pr.req_warnings]
    site.partial_specs = [x.tr for x in pr.specs if x.logic.partial]
    return pr
