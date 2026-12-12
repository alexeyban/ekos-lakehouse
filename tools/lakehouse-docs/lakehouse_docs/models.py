"""EKOS RFC 0293: the target's data model at three levels, the dimensional model, the history
strategy and the naming conventions.

Built from the plan (`lakehouse.lock.json`), the dbt project and mart definitions only; no value is
read from a table. Allowed values come from `accepted_values` tests and the source's enum labels.
"""

from __future__ import annotations

import re
from collections import Counter, defaultdict
from typing import TYPE_CHECKING

from .lineage import Node
from .md import code, m_id, m_label, mermaid, table
from .project import Column, Model

if TYPE_CHECKING:
    from .pages import Site

# Columns every bronze row carries; the logical model states them once.
META_PREFIX = "_ekos_"
# One diagram draws at most this many entities (the best connected).
MAX_ENTITIES = 40

LOGICAL_TYPES = table(
    ["Logical type", "Rule"],
    [
        ("identifier", "a key column (primary key, `relationships` test) or a numeric column named `…_id`"),
        ("flag", "a boolean column"),
        ("code", "a column with an `accepted_values` test or a source enum"),
        ("timestamp / date", "an engine type with a time, or a date type"),
        ("amount / quantity", "a numeric column named for an amount (`amount`, `price`, `cost`, `total`, `balance`) or a quantity (`qty`, `quantity`, `count`)"),
        ("number", "any other numeric column"),
        ("text", "a character column"),
    ],
)

_NUMERIC = ("int", "decimal", "numeric", "double", "real", "float", "bigint", "smallint", "number")


def _ref(test_to: object) -> str | None:
    m = re.search(r"ref\('([^']+)'\)", str(test_to))
    return m.group(1) if m else None


class Target:
    """What every model page reads, computed once from the project."""

    def __init__(self, site: Site) -> None:
        self.s = site
        self.p = site.p
        self.models = sorted(self.p.silver, key=lambda m: m.name) + sorted(self.p.gold, key=lambda m: m.name)
        self.names = {m.name for m in self.models}

    # ── columns ──────────────────────────────────────────────────────────────────────────────

    def roots(self, m: Model, column: str) -> list[Column]:
        """The source columns a column comes from (its lineage roots)."""
        out = []
        for n, _ in self.s.lin.roots(Node(m.layer, m.name, column)):
            t = self.p.table(n.relation)
            sc = t.column(n.column) if t else None
            if sc:
                out.append(sc)
        return out

    def engine_type(self, m: Model, column: str) -> str:
        c = m.column(column)
        if c and c.data_type:
            return c.data_type
        t = self.p.table_by_model(m.name)
        sc = t.column(column) if t else None
        if sc:
            return sc.iceberg_type
        # A derived column with no declared type: its source's, when it has one source.
        types = {r.iceberg_type for r in self.roots(m, column)}
        return types.pop() if len(types) == 1 else ""

    def primary_key(self, m: Model) -> list[str]:
        t = self.p.table_by_model(m.name)
        if t:
            return list(t.primary_key)
        mart = self.s._mart(m)
        if mart and mart.grain:
            return list(mart.grain)
        return [c.name for c in m.columns if any(x.name == "unique" for x in c.tests)]

    def references(self, m: Model) -> list[tuple[str, str, bool]]:
        """(column, referenced model, nullable) from `relationships` tests."""
        out = []
        for c in m.columns:
            for t in c.tests:
                if t.name == "relationships":
                    to = _ref(t.args.get("to"))
                    if to in self.names and to != m.name:
                        out.append((c.name, to, not any(x.name == "not_null" for x in c.tests)))
        return out

    def allowed(self, m: Model, column: str) -> list[str]:
        values: list[str] = []
        c = m.column(column)
        for t in c.tests if c else []:
            if t.name == "accepted_values":
                values += [str(v) for v in t.args.get("values", []) or []]
        if not values:
            t = self.p.table_by_model(m.name)
            sc = t.column(column) if t else None
            values = list(sc.enum_labels) if sc else []
        return values

    def allowed_text(self, m: Model, column: str) -> str:
        """The allowed values for people: each code with its label (EKOS RFC 0298 R2)."""
        c = m.column(column)
        for t in c.tests if c else []:
            if t.name == "accepted_values":
                return t.values_text()
        values = self.allowed(m, column)
        return ", ".join(f"`{v}`" for v in values) + " (label unknown)" if values else ""

    def logical_type(self, m: Model, column: str, keys: set[str]) -> str:
        # The column's own name, then its sources' (`revenue` = sum(payment.amount)).
        name = " ".join([column.lower()] + [r.name.lower() for r in self.roots(m, column)])
        ty = self.engine_type(m, column).lower()
        numeric = any(k in ty for k in _NUMERIC)
        if column in keys or (numeric and column.lower().endswith("_id")):
            return "identifier"
        if ty.startswith("bool"):
            return "flag"
        if self.allowed(m, column):
            return "code"
        if "time" in ty:
            return "timestamp"
        if ty.startswith("date"):
            return "date"
        if numeric:
            if any(k in name for k in ("amount", "price", "cost", "total", "balance", "sum")):
                return "amount"
            if any(k in name for k in ("qty", "quantity", "count")):
                return "quantity"
            return "number"
        if any(k in ty for k in ("char", "text", "string")):
            return "text"
        return "other"

    def keys(self, m: Model) -> set[str]:
        """Identifier columns: a single-column primary key and the referencing columns (a column
        of a composite grain, such as a month, keeps its own type)."""
        pk = self.primary_key(m)
        return (set(pk) if len(pk) == 1 else set()) | {c for c, _, _ in self.references(m)}


def _ranked(entities: list[str], edges: list[tuple[str, str]]) -> list[str]:
    degree = Counter({e: 0 for e in entities})
    for a, b in edges:
        degree[a] += 1
        degree[b] += 1
    return [e for e, _ in sorted(degree.items(), key=lambda x: (-x[1], x[0]))][:MAX_ENTITIES]


# ── conceptual ───────────────────────────────────────────────────────────────────────────────


def conceptual(t: Target) -> None:
    here = "target/conceptual-model.md"
    silver = [m for m in t.models if m.layer == "silver"]
    rels: dict[tuple[str, str], set[str]] = defaultdict(set)
    for m in silver:
        for col, to, _ in t.references(m):
            rels[(to, m.name)].add(col)
    drawn = _ranked([m.name for m in silver], list(rels))
    lines = ["erDiagram"]
    linked = set()
    for (parent, child), cols in sorted(rels.items()):
        if parent in drawn and child in drawn:
            lines.append(f'  {m_id(parent)} ||--o{{ {m_id(child)} : "{m_label(", ".join(sorted(cols)))}"')
            linked |= {parent, child}
    lines += [f"  {m_id(e)} {{\n  }}" for e in drawn if e not in linked]
    body = (
        "The business entities the lakehouse delivers and how they relate: one per conformed silver "
        "model, related where a `relationships` test checks a key. No attributes, no keys.\n\n"
    )
    body += table(["", "Count"], [("Entities", len(silver)), ("Relationships", len(rels)), ("Gold marts", len(t.p.gold))]) + "\n"
    body += mermaid("\n".join(lines))
    if len(silver) > len(drawn):
        body += f"\n{len(silver) - len(drawn)} more entit(ies) are not drawn (the best connected are).\n"
    if t.p.gold:
        body += "\n## Marts over the entities\n\n" + table(
            ["Mart", "Reads"],
            [(t.s.link(here, t.s.model_page(g), g.name), ", ".join(code(r) for r in sorted(g.refs)) or "—") for g in sorted(t.p.gold, key=lambda x: x.name)],
        )
    t.s.add(here, "Target conceptual data model", 39, body)


# ── logical ──────────────────────────────────────────────────────────────────────────────────


def _cardinality(nullable: bool, one_to_one: bool) -> str:
    return {(False, True): "||--o|", (False, False): "||--o{", (True, True): "|o--o|", (True, False): "|o--o{"}[
        (nullable, one_to_one)
    ]


def logical(t: Target) -> None:
    here = "target/logical-model.md"
    body = (
        "Silver and gold entities with their attributes and relationships, independent of the engine: a "
        "logical type instead of the engine's. Engine types and materialization are on the "
        f"{t.s.link(here, 'target/physical-model.md', 'physical model')}.\n\n## Logical types\n\n" + LOGICAL_TYPES
    )
    body += (
        "\n## Cardinality\n\n`||` the parent is required (the key column has a `not_null` test), `|o` it may be "
        "missing; `o{` any number of children, `o|` at most one (the key is the child's whole primary key).\n"
    )
    meta = sorted({c.name for m in t.models for c in m.columns if c.name.startswith(META_PREFIX)})
    if meta:
        body += "\n## Columns every table carries\n\nLeft out of the diagrams: " + ", ".join(code(c) for c in meta) + ".\n"
    for layer in ("silver", "gold"):
        models = [m for m in t.models if m.layer == layer]
        if not models:
            continue
        edges = [(to, m.name) for m in models for _, to, _ in t.references(m)]
        drawn = set(_ranked([m.name for m in models], edges))
        lines = ["erDiagram"]
        for m in models:
            if m.name not in drawn:
                continue
            keys, pk = t.keys(m), set(t.primary_key(m))
            fks = {c for c, _, _ in t.references(m)}
            lines.append(f"  {m_id(m.name)} {{")
            for c in m.columns:
                if c.name.startswith(META_PREFIX):
                    continue
                k = ",".join(x for x, on in (("PK", c.name in pk), ("FK", c.name in fks)) if on)
                line = f"    {t.logical_type(m, c.name, keys)} {m_id(c.name)}" + (f" {k}" if k else "")
                if c.description:
                    line += f' "{m_label(c.description)}"'
                lines.append(line)
            lines.append("  }")
        for m in models:
            for col, to, nullable in t.references(m):
                if m.name in drawn and to in drawn:
                    one = t.primary_key(m) == [col]
                    lines.append(f'  {m_id(to)} {_cardinality(nullable, one)} {m_id(m.name)} : "{m_label(col)}"')
        body += f"\n## {layer.capitalize()}\n\n" + mermaid("\n".join(lines))
        if len(models) > len(drawn):
            body += f"\n{len(models) - len(drawn)} more model(s) are not drawn (the best connected are).\n"
    t.s.add(here, "Target logical data model", 39, body)


# ── physical ─────────────────────────────────────────────────────────────────────────────────


def physical(t: Target) -> None:
    here = "target/physical-model.md"
    p = t.p
    body = (
        "The tables as built: Apache Iceberg tables in the target catalog, written by the bronze loader "
        f"and by dbt. Each model's page has its columns and tests; the {t.s.link(here, 'target/bronze.md', 'bronze page')} "
        "has the source → Iceberg type mapping. Partitioning and sort order are not declared in the plan or "
        "the dbt project, so none is listed.\n\n"
    )
    body += f"Target catalog: {code(p.settings.get('target_catalog'))}.\n\n## Bronze\n\n"
    body += table(
        ["Table", "Source", "Columns", "Primary key", "Load"],
        [(code(x.bronze), t.s.link(here, t.s.source_page(x), x.qualified), len(x.columns), ", ".join(code(k) for k in x.primary_key) or "—", x.mode) for x in p.tables],
    )
    for layer in ("silver", "gold"):
        models = [m for m in t.models if m.layer == layer]
        if not models:
            continue
        rows = []
        for m in models:
            types = Counter(t.engine_type(m, c.name).split("(")[0] or "?" for c in m.columns)
            tests = Counter(x.name for x in m.all_tests())
            rows.append(
                (
                    t.s.link(here, t.s.model_page(m), m.name),
                    code(m.relation),
                    m.materialized,
                    m.engine,
                    len(m.columns),
                    ", ".join(code(k) for k in t.primary_key(m)) or "—",
                    ", ".join(f"{k} {n}" for k, n in sorted(types.items())),
                    ", ".join(f"{k} {n}" for k, n in sorted(tests.items())) or "—",
                )
            )
        body += f"\n## {layer.capitalize()}\n\n" + table(
            ["Model", "Relation", "Materialized", "Engine", "Columns", "Key", "Types", "Tests"], rows
        )
    t.s.add(here, "Target physical data model", 39, body)


# ── dimensional ──────────────────────────────────────────────────────────────────────────────


def classify(t: Target) -> list[tuple[Model, str, str]]:
    """(gold model, fact | dimension | other, why). A mart's `kind:` overrides the rule."""
    gold = [m for m in t.models if m.layer == "gold"]
    referenced = {to for m in gold for _, to, _ in t.references(m)}
    out = []
    for m in gold:
        mart = t.s._mart(m)
        if mart and mart.kind in ("fact", "dimension"):
            out.append((m, mart.kind, "stated in the mart definition (`kind:`)"))
            continue
        keys = t.keys(m)
        measures = [c.name for c in m.columns if t.logical_type(m, c.name, keys) in ("amount", "quantity", "number")]
        if mart and mart.measures:
            measures = sorted(set(measures) | set(mart.measures))
        targets = {to for _, to, _ in t.references(m)}
        if measures and len(targets) >= 2:
            out.append((m, "fact", f"measures ({', '.join(measures[:4])}) and keys to {len(targets)} gold models"))
        elif m.name in referenced:
            out.append((m, "dimension", "other gold models reference it"))
        else:
            why = "no measures" if not measures else f"keys to {len(targets)} gold model(s), a fact needs two"
            out.append((m, "other", why))
    return out


def dimensional(t: Target) -> None:
    here = "target/gold/dimensional-model.md"
    body = (
        "Each gold mart classified for a dimensional reading. A mart is a **fact** when it has numeric "
        "measures and keys (`relationships` tests) to two or more other gold models, a **dimension** when "
        "other gold models reference it, else **other**. A mart definition's `kind: fact | dimension` "
        "overrides the rule.\n\n"
    )
    rows = [(t.s.link(here, t.s.model_page(m), m.name), kind, why) for m, kind, why in classify(t)]
    body += table(["Mart", "Class", "Why"], rows) if rows else "_No gold marts yet._\n"
    t.s.add(here, "Dimensional model", 49, body)


# ── history ──────────────────────────────────────────────────────────────────────────────────


def history(t: Target) -> None:
    here = "target/history-strategy.md"
    p = t.p
    snaps = {_ref(s.relation) or s.relation: s for s in p.snapshots}
    body = (
        "How each layer keeps history. Bronze appends every load (`_ekos_loaded_at`, `_ekos_run_id`; a "
        "deleted source row becomes a tombstone with `_ekos_op = 'delete'` when key-set deletes are on). "
        "Silver and gold are rebuilt from bronze; a dbt snapshot keeps a row's versions (SCD type 2) with "
        "`dbt_valid_from` / `dbt_valid_to`.\n\n## Bronze\n\n"
    )
    body += table(
        ["Table", "Load", "Watermark", "Deleted rows"],
        [(code(x.bronze), x.mode, code(x.watermark) if x.watermark else "—", "tombstone" if x.keyset_deletes else "kept as last loaded") for x in p.tables],
    )
    rows = []
    for m in t.models:
        s = snaps.get(m.name)
        if s:
            kind, valid = f"snapshot / SCD2 ({s.strategy})", "`dbt_valid_from`, `dbt_valid_to`"
            key = s.unique_key if isinstance(s.unique_key, str) else ", ".join(map(str, s.unique_key or []))
            where = code(s.alias or s.name)
        elif m.materialized == "incremental":
            kind, valid, key, where = "append-only (incremental)", "—", ", ".join(t.primary_key(m)), "—"
        else:
            kind, valid, key, where = "none (rebuilt each run)", "—", ", ".join(t.primary_key(m)), "—"
        rows.append((t.s.link(here, t.s.model_page(m), m.name), m.layer, kind, code(key) if key else "—", valid, where))
    body += "\n## Silver and gold\n\n" + table(["Model", "Layer", "History", "Key", "Validity", "History table"], rows)
    t.s.add(here, "History strategy", 39, body)


# ── naming ───────────────────────────────────────────────────────────────────────────────────

_SNAKE = re.compile(r"^[a-z_][a-z0-9_]*$")


def naming(t: Target) -> None:
    here = "architecture/naming-conventions.md"
    p = t.p
    prefix = p.settings.get("namespace_prefix", "bronze_")
    rules = [
        ("Bronze namespace", f"`{prefix}<source schema>`", "namespace-prefix in the plan"),
        ("Bronze table", "the source table's name", "bronze loader"),
        ("Bronze row metadata", "`_ekos_loaded_at`, `_ekos_run_id`, `_ekos_source_lsn`, `_ekos_op`", "bronze loader"),
        ("Silver model", "`<source schema>__<table>`", "silver generator"),
        ("Gold model", "`gold__<mart>`", "gold generator"),
        ("Snapshot", "`<silver model>_history`", "silver generator"),
        ("Column", "lower-case snake case, the source's name", "generators"),
    ]
    body = "The conventions the generators apply, then every object that breaks one.\n\n" + table(["Object", "Convention", "Applied by"], rules)
    breaks = []
    for x in p.tables:
        if x.namespace != f"{prefix}{x.schema}":
            breaks.append((code(x.bronze), "bronze namespace", f"expected `{prefix}{x.schema}`"))
    for m in t.models:
        if m.layer == "silver" and not p.table_by_model(m.name):
            breaks.append((code(m.name), "silver model", "no source table named `<schema>__<table>`"))
        if m.layer == "gold" and not m.name.startswith("gold__"):
            breaks.append((code(m.name), "gold model", "no `gold__` prefix"))
        for c in m.columns:
            if not _SNAKE.match(c.name):
                breaks.append((code(f"{m.name}.{c.name}"), "column", "not lower-case snake case"))
    for s in p.snapshots:
        if not s.name.endswith("_history"):
            breaks.append((code(s.name), "snapshot", "no `_history` suffix"))
    # EKOS RFC 0298 R5: a convention broken the same way many times is one row with examples.
    groups: dict[tuple[str, str], list[str]] = {}
    for obj, conv, how in breaks:
        groups.setdefault((conv, how), []).append(obj)
    rows = []
    for (conv, how), objs in sorted(groups.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        if len(objs) >= 6:
            rows.append((f"{len(objs)} {conv}s, e.g. {', '.join(objs[:3])}", conv, how))
        else:
            rows += [(o, conv, how) for o in objs]
    body += "\n## Objects that break a convention\n\n" + (table(["Object", "Convention", "How"], rows) if rows else "None.\n")
    t.s.add(here, "Naming conventions", 25, body)


def build(site: Site) -> None:
    t = Target(site)
    conceptual(t)
    logical(t)
    physical(t)
    dimensional(t)
    history(t)
    naming(t)
