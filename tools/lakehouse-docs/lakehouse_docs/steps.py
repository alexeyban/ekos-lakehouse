"""EKOS RFC 0294: a model's SQL as numbered logic steps and transformation types.

The steps are rendered from the sqlglot AST by templates, never by a model: *trim `name`*,
*keep the latest row per `id` by `updated`*. An AST node with no template is shown as its SQL
fragment and marks the specification *partial*; it is never paraphrased.

Types, in the order they are reported: history (SCD), deduplication, aggregation, join/conform,
pivot, filter, standardization, pass-through.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from typing import Any

TYPES = ("history (SCD)", "deduplication", "aggregation", "join/conform", "pivot", "filter", "standardization", "pass-through")

_AGG = {"Count": "count", "Sum": "sum", "Avg": "average", "Min": "minimum", "Max": "maximum"}
_HASH_NAMES = ("hmac", "sha", "md5", "hash")


@dataclass
class Step:
    text: str
    raw: bool = False   # shown as SQL: no template knows this node


@dataclass
class Logic:
    steps: list[Step] = field(default_factory=list)
    types: set[str] = field(default_factory=set)
    parsed: bool = True
    dropped: list[str] = field(default_factory=list)   # rows a filter drops, in words
    masked: list[str] = field(default_factory=list)    # output columns replaced by a hash or NULL

    @property
    def partial(self) -> bool:
        return not self.parsed or any(s.raw for s in self.steps)

    def kinds(self) -> list[str]:
        found = [t for t in TYPES if t in self.types]
        return found or ["pass-through"]


def _arg(node: Any, name: str) -> Any:
    """sqlglot renamed some args (``from`` → ``from_``); read either."""
    v = node.args.get(name)
    return v if v is not None else node.args.get(name + "_")


def _c(s: str) -> str:
    return "`" + s.replace("`", "'") + "`"


class _Renderer:
    def __init__(self, dialect: str) -> None:
        from sqlglot import exp

        self.exp = exp
        self.dialect = dialect
        self.logic = Logic()
        self.ranks: dict[str, tuple[list[str], str, bool]] = {}   # rn column → (partition, order col, newest first)

    # ── expressions ──────────────────────────────────────────────────────────────────────────

    def sql(self, e: Any) -> str:
        return e.sql(dialect=self.dialect)

    def col(self, e: Any) -> str:
        return ".".join(p for p in (e.table, e.name) if p)

    def phrase(self, e: Any) -> tuple[str, bool]:
        """(words, known). Unknown nodes come back as their SQL with known=False."""
        exp = self.exp
        if isinstance(e, exp.Column):
            return _c(self.col(e)), True
        if isinstance(e, exp.Star):
            return "every column", True
        if isinstance(e, exp.Null):
            return "NULL", True
        if isinstance(e, (exp.Literal, exp.Boolean)):
            return self.sql(e), True
        if isinstance(e, exp.Paren):
            return self.phrase(e.this)
        if self._is_hash(e):
            cols = sorted({self.col(c) for c in e.find_all(exp.Column)})
            self.logic.types.add("standardization")
            return f"{', '.join(_c(c) for c in cols) or 'a value'} masked by a keyed hash", True
        return self._function(e)

    def _function(self, e: Any) -> tuple[str, bool]:
        exp = self.exp
        name = type(e).__name__
        if name in _AGG:
            self.logic.types.add("aggregation")
            inner = e.this
            if isinstance(e, exp.Count) and (inner is None or isinstance(inner, exp.Star)):
                return "the number of rows", True
            if isinstance(inner, exp.Distinct):
                words, ok = self.phrase(inner.expressions[0]) if inner.expressions else ("a value", True)
                return f"the number of distinct {words}", ok
            words, ok = self.phrase(inner)
            return f"the {_AGG[name]} of {words}", ok
        simple = {
            "Lower": "lower-cased", "Upper": "upper-cased", "Trim": "trimmed", "Abs": "absolute value of",
            "Year": "the year of", "Month": "the month of", "Day": "the day of",
        }
        if name in simple:
            self.logic.types.add("standardization")
            words, ok = self.phrase(e.this)
            return (f"{words} {simple[name]}" if simple[name].endswith("ed") else f"{simple[name]} {words}"), ok
        if isinstance(e, (exp.Cast, exp.TryCast)):
            self.logic.types.add("standardization")
            words, ok = self.phrase(e.this)
            soft = " (NULL when it does not convert)" if isinstance(e, exp.TryCast) else ""
            return f"{words} as {self.sql(e.to)}{soft}", ok
        if isinstance(e, (exp.Encode, exp.Decode)):
            return self.phrase(e.this)
        if isinstance(e, exp.Coalesce):
            self.logic.types.add("standardization")
            parts = [self.phrase(x) for x in [e.this, *e.expressions]]
            return " or else ".join(w for w, _ in parts) + " (first that is not NULL)", all(ok for _, ok in parts)
        if isinstance(e, exp.Nullif):
            self.logic.types.add("standardization")
            (a, ok1), (b, ok2) = self.phrase(e.this), self.phrase(e.expression)
            return f"{a}, NULL when it equals {b}", ok1 and ok2
        if isinstance(e, (exp.TimestampTrunc, exp.DateTrunc)):
            self.logic.types.add("standardization")
            unit = e.args.get("unit")
            words, ok = self.phrase(e.this)
            return f"{words} truncated to the {self.sql(unit).strip(chr(39)).lower() if unit is not None else 'unit'}", ok
        if isinstance(e, exp.Extract):
            words, ok = self.phrase(e.expression)
            return f"the {self.sql(e.this).lower()} of {words}", ok
        if isinstance(e, exp.Round):
            words, ok = self.phrase(e.this)
            d = e.args.get("decimals")
            return f"{words} rounded" + (f" to {self.sql(d)} decimals" if d is not None else ""), ok
        if isinstance(e, (exp.Concat, exp.DPipe)):
            self.logic.types.add("standardization")
            parts = [self.phrase(x) for x in (e.expressions if isinstance(e, exp.Concat) else [e.this, e.expression])]
            return " joined with ".join(w for w, _ in parts), all(ok for _, ok in parts)
        if isinstance(e, (exp.Case, exp.If, exp.Add, exp.Sub, exp.Mul, exp.Div, exp.Neg, exp.Substring)):
            self.logic.types.add("standardization")
            return f"computed as {_c(self.sql(e))}", True
        if isinstance(e, (exp.CurrentTimestamp, exp.CurrentDate)):
            return "the time of the run", True
        return _c(self.sql(e)), False

    def _is_hash(self, e: Any) -> bool:
        for n in e.walk():
            name = (n.name if isinstance(n, self.exp.Anonymous) else type(n).__name__).lower()
            if any(h in name for h in _HASH_NAMES):
                return True
        return False

    # ── conditions ───────────────────────────────────────────────────────────────────────────

    def condition(self, e: Any, where: str) -> Step:
        exp = self.exp
        if isinstance(e, exp.EQ) and isinstance(e.this, exp.Column) and e.this.name in self.ranks:
            part, order, desc = self.ranks[e.this.name]
            self.logic.types.add("deduplication")
            first = "latest" if desc else "earliest"
            self.logic.dropped.append(f"older versions of each {', '.join(part)}")
            return Step(f"Keep the {first} row per {', '.join(_c(p) for p in part)} by {_c(order)}.")
        if isinstance(e, exp.NEQ) and isinstance(e.this, exp.Column) and e.this.name == "_ekos_op":
            self.logic.types.add("filter")
            self.logic.dropped.append("rows deleted in the source (tombstones)")
            return Step("Drop rows deleted in the source (`_ekos_op = 'delete'`).")
        self.logic.types.add("filter")
        col = e.this if isinstance(e, (exp.Is, exp.Not)) else None
        if isinstance(e, exp.Not) and isinstance(e.this, exp.Is):
            col = e.this.this
            if isinstance(e.this.expression, exp.Null) and isinstance(col, exp.Column):
                self.logic.dropped.append(f"rows where {_c(self.col(col))} is NULL")
                return Step(f"Keep only rows where {_c(self.col(col))} is set (not NULL).")
        if isinstance(e, exp.Is) and isinstance(e.expression, exp.Null) and isinstance(col, exp.Column):
            self.logic.dropped.append(f"rows where {_c(self.col(col))} is set")
            return Step(f"Keep only rows where {_c(self.col(col))} is NULL.")
        known = (exp.EQ, exp.NEQ, exp.GT, exp.GTE, exp.LT, exp.LTE, exp.In, exp.Like, exp.ILike, exp.Between, exp.Is, exp.Not, exp.Or)
        self.logic.dropped.append(f"rows failing {_c(self.sql(e))}")
        return Step(f"Keep {where} where {_c(self.sql(e))}.", raw=not isinstance(e, known))

    def conditions(self, e: Any, where: str) -> list[Step]:
        if isinstance(e, self.exp.And):
            return self.conditions(e.this, where) + self.conditions(e.expression, where)
        if isinstance(e, self.exp.Paren):
            return self.conditions(e.this, where)
        return [self.condition(e, where)]

    # ── statements ───────────────────────────────────────────────────────────────────────────

    def relation(self, t: Any) -> str:
        exp = self.exp
        if isinstance(t, exp.Table):
            name = ".".join(p for p in (t.args.get("db") and t.db, t.name) if p)
            return _c(name.removeprefix("__ref__.")) + (f" as {_c(t.alias)}" if t.alias and t.alias != t.name else "")
        if isinstance(t, exp.Subquery):
            self.select(t.this, "a subquery")
            return "the subquery above" + (f" as {_c(t.alias)}" if t.alias else "")
        return _c(self.sql(t))

    def select(self, s: Any, stage: str | None) -> None:
        exp = self.exp
        add = self.logic.steps.append
        prefix = f"({stage}) " if stage else ""
        if isinstance(s, exp.Union | exp.Except | exp.Intersect):
            self.logic.types.add("join/conform")
            self.select(s.this, stage)
            self.select(s.expression, stage)
            kind = {"Union": "Append", "Except": "Remove", "Intersect": "Keep only"}[type(s).__name__]
            add(Step(f"{prefix}{kind} the rows of the second query ({type(s).__name__.lower()}{'' if s.args.get('distinct') else ' all'})."))
            return
        if not isinstance(s, exp.Select):
            add(Step(prefix + _c(self.sql(s)), raw=True))
            return
        frm = _arg(s, "from")
        if frm is not None:
            add(Step(f"{prefix}Read {self.relation(frm.this)}."))
        for j in s.args.get("joins") or []:
            self.logic.types.add("join/conform")
            side = (j.side or j.kind or "inner").lower()
            on = j.args.get("on")
            add(Step(f"{prefix}Join {self.relation(j.this)} ({side})" + (f" on {_c(self.sql(on))}." if on is not None else ".")))
        if s.args.get("pivots"):
            self.logic.types.add("pivot")
            add(Step(f"{prefix}Pivot: {_c(self.sql(s.args['pivots'][0]))}."))
        if s.args.get("where") is not None:
            for st in self.conditions(s.args["where"].this, "rows"):
                add(Step(prefix + st.text, st.raw))
        self.projection(s, prefix)
        group = s.args.get("group")
        if group is not None:
            self.logic.types.add("aggregation")
            names = [self._group_name(s, g) for g in group.expressions]
            add(Step(f"{prefix}One row per {', '.join(names)}."))
        if s.args.get("having") is not None:
            for st in self.conditions(s.args["having"].this, "groups"):
                add(Step(prefix + st.text, st.raw))
        if s.args.get("qualify") is not None:
            for st in self.conditions(s.args["qualify"].this, "rows"):
                add(Step(prefix + st.text, st.raw))
        if s.args.get("distinct") is not None:
            self.logic.types.add("deduplication")
            add(Step(f"{prefix}Remove duplicate rows (`distinct`)."))
        if s.args.get("limit") is not None:
            add(Step(f"{prefix}Keep the first {self.sql(s.args['limit'].expression)} rows."))

    def _group_name(self, s: Any, g: Any) -> str:
        exp = self.exp
        if isinstance(g, exp.Literal) and not g.is_string:
            i = int(g.name) - 1
            if 0 <= i < len(s.expressions):
                return _c(s.expressions[i].alias_or_name)
        return _c(self.sql(g))

    def projection(self, s: Any, prefix: str) -> None:
        exp = self.exp
        add = self.logic.steps.append
        kept: list[str] = []
        star = False
        for e in s.expressions:
            out = e.alias_or_name
            inner = e.this if isinstance(e, exp.Alias) else e
            if isinstance(inner, exp.Star):
                star = True
                continue
            if isinstance(inner, exp.Column) and inner.name == out:
                kept.append(out)
                continue
            if isinstance(inner, exp.Column):
                add(Step(f"{prefix}Rename {_c(self.col(inner))} to {_c(out)}."))
                continue
            if isinstance(inner, exp.Window) and isinstance(inner.this, exp.RowNumber):
                part = [self.sql(p).strip('"') for p in inner.args.get("partition_by") or []]
                order = inner.args.get("order")
                first = order.expressions[0] if order is not None and order.expressions else None
                ocol = self.sql(first.this).strip('"') if first is not None else "?"
                desc = bool(first.args.get("desc")) if first is not None else False
                self.ranks[out] = (part, ocol, desc)
                add(Step(f"{prefix}Number the rows of each {', '.join(_c(p) for p in part) or 'input'} by {_c(ocol)}, {'newest' if desc else 'oldest'} first."))
                continue
            if isinstance(inner, exp.Null) or (isinstance(inner, exp.Cast) and isinstance(inner.this, exp.Null)):
                self.logic.masked.append(out)
                self.logic.types.add("standardization")
                add(Step(f"{prefix}Set {_c(out)} to NULL."))
                continue
            words, ok = self.phrase(inner)
            if "masked by a keyed hash" in words:
                self.logic.masked.append(out)
            add(Step(f"{prefix}{_c(out)} = {words}.", raw=not ok))
        if star:
            add(Step(f"{prefix}Keep every input column."))
        if kept:
            shown = ", ".join(_c(k) for k in kept[:12]) + (f" and {len(kept) - 12} more" if len(kept) > 12 else "")
            add(Step(f"{prefix}Pass through {shown}."))


def describe(sql: str, dialect: str) -> Logic:
    """The numbered steps and types of one model's SQL (dbt Jinja already resolved)."""
    try:
        import sqlglot

        tree = sqlglot.parse_one(sql, read=dialect)
    except Exception:  # noqa: BLE001 — any parse failure is reported, never guessed around
        return Logic([Step("The SQL did not parse; it is on the model page.", raw=True)], parsed=False)
    r = _Renderer(dialect)
    with_ = _arg(tree, "with")
    if with_ is not None:
        for cte in with_.expressions:
            r.select(cte.this, cte.alias)
    r.select(tree, None if with_ is None else "result")
    if not r.logic.types - {"pass-through"}:
        r.logic.types.add("pass-through")
    return r.logic


# ── EKOS RFC 0298 R5: pattern first, then exceptions ─────────────────────────────────────────────

PATTERN_MIN = 6   # more than five steps of one shape are said once


def _shape(step: Step) -> tuple[str, str] | None:
    """A step's shape with its own column replaced, and that column: steps that differ only by the
    column they compute have one shape. `None` for a step that names no column first."""
    m = re.match(r"(\(\w+\) )?`([^`]+)` = (.*)", step.text)
    if not m or step.raw:
        return None
    col = m.group(2)
    rest = re.sub(rf'"{re.escape(col)}"|\b{re.escape(col)}\b', "{c}", m.group(3))
    return (m.group(1) or "") + "{c} = " + rest, col


_FLAG = re.compile(r"CASE \"?\{c\}\"? WHEN 'Y' THEN TRUE WHEN 'N' THEN FALSE END", re.I)


def collapse_steps(steps: list[Step]) -> list[str]:
    """Steps as list lines: a shape six or more columns share becomes one line with the count and
    the columns; the other steps stay as they are (EKOS RFC 0298 R5)."""
    shapes = [_shape(s) for s in steps]
    count: dict[str, list[str]] = {}
    for sh in shapes:
        if sh:
            count.setdefault(sh[0], []).append(sh[1])
    out: list[str] = []
    said: set[str] = set()
    for st, sh in zip(steps, shapes):
        if sh and len(count[sh[0]]) >= PATTERN_MIN:
            if sh[0] in said:
                continue
            said.add(sh[0])
            cols = count[sh[0]]
            names = ", ".join(f"`{c}`" for c in cols)
            if _FLAG.search(sh[0]):
                out.append(f"{len(cols)} Y/N flags become booleans (`Y` true, `N` false): {names}.")
            else:
                stage = (re.match(r"\((\w+)\) ", sh[0]) or [None, None])[1]
                how = re.sub(r"^\(\w+\) \{c\} = ", "", sh[0]).rstrip(".").replace("{c}", "the column")
                out.append(f"{len(cols)} columns are each {how}" + (f" ({stage})" if stage else "") + f": {names}.")
            continue
        out.append(st.text + (" _(shown as SQL: no template)_" if st.raw else ""))
    return out
