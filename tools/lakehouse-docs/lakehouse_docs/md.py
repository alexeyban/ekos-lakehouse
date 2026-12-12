"""Markdown helpers: tables, escaping, front matter, manual sections and Mermaid diagrams."""

from __future__ import annotations

import re
from collections.abc import Iterable, Sequence
from pathlib import Path

MANUAL_RE = re.compile(
    r"<!-- ekos:manual id=\"(?P<id>[\w.-]+)\" -->\n(?P<body>.*?)\n?<!-- /ekos:manual -->", re.S
)


def esc(v: object) -> str:
    """Escape a value for a Markdown table cell."""
    if v is None:
        return ""
    s = str(v).replace("\r", "")
    s = s.replace("|", "\\|").replace("\n", "<br>")
    return s


def code(v: object) -> str:
    if v is None or v == "":
        return ""
    s = str(v).replace("`", "'")
    return f"`{esc(s)}`"


# EKOS RFC 0298 R9/R13: a column empty in at least this share of rows is said in a sentence; a
# column with one value in more than BANNER_ROWS rows becomes one line above the table.
EMPTY_PCT = 90
BANNER_ROWS = 5
_MIN_ROWS = 3


def _blank(cell: str) -> bool:
    return cell.strip() in ("", "—", "-", "–")


def _cell(c: object) -> str:
    return esc(c) if not str(c).startswith("`") else str(c)


def _fates(headers: Sequence[str], rows: list[list[str]]) -> list[tuple[str, object]]:
    """Per column: ("keep", None), ("sparse", [(row label, value)]) or ("banner", value)."""
    n = len(rows)
    two = len({r[0] if r else "" for r in rows}) < n
    out: list[tuple[str, object]] = [("keep", None)]
    for c in range(1, len(headers)):
        at = [r[c].strip() if c < len(r) else "" for r in rows]
        filled = [
            ((f"{r[0]} {r[1]}" if two and c > 1 and len(r) > 1 else (r[0] if r else "")), v)
            for r, v in zip(rows, at)
            if not _blank(v)
        ]
        if n >= _MIN_ROWS and (n - len(filled)) * 100 >= n * EMPTY_PCT:
            out.append(("sparse", filled))
        elif n > BANNER_ROWS and len(filled) == n and len({v for _, v in filled}) == 1:
            out.append(("banner", filled[0][1]))
        else:
            out.append(("keep", None))
    return out


def table(headers: Sequence[str], rows: Iterable[Sequence[object]], none: str = "_None._") -> str:
    """A Markdown table for people: mostly empty columns become a sentence after it, a column with
    one value in every row a line above it (EKOS RFC 0298 R9/R13). The first column stays."""
    cells = [[_cell(c) for c in r] for r in rows]
    if not cells:
        return none + "\n"
    n = len(cells)
    fates = _fates(headers, cells)
    before: list[str] = []
    after: list[str] = []
    for h, (fate, data) in zip(headers, fates):
        name = h.strip() or "value"
        if fate == "banner":
            before.append(f"{name}: {data} (all {n} rows).\n")
        elif fate == "sparse" and data:
            listed = "; ".join(f"{label} ({v})" for label, v in data)  # type: ignore[union-attr]
            after.append(f"{name} is given for {len(data)} of {n} rows only: {listed}.")  # type: ignore[arg-type]
    kept = [i for i, (fate, _) in enumerate(fates) if fate == "keep"]
    out = [*before]
    out.append("| " + " | ".join(headers[i] for i in kept) + " |")
    out.append("|" + "|".join("---" for _ in kept) + "|")
    for r in cells:
        out.append("| " + " | ".join(r[i] if i < len(r) else "" for i in kept) + " |")
    text = "\n".join(out) + "\n"
    if after:
        text += "\n" + "\n\n".join(after) + "\n"
    return text


def front_matter(title: str, order: int, **extra: object) -> str:
    lines = ["---", f"title: {_yaml_str(title)}", f"order: {order}", "ekos_generated: true"]
    for k, v in extra.items():
        if v is not None:
            lines.append(f"{k}: {_yaml_str(str(v))}")
    lines.append("---\n")
    return "\n".join(lines)


def _yaml_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def manual(id: str, default: str) -> str:
    """A section people edit. Regeneration keeps whatever is between the markers."""
    return f'<!-- ekos:manual id="{id}" -->\n{default.strip()}\n<!-- /ekos:manual -->\n'


def keep_manual(new: str, old_path: Path) -> str:
    """Carry each manual section's body from the page already on disk into the new page."""
    if not old_path.exists():
        return new
    old = {m.group("id"): m.group("body") for m in MANUAL_RE.finditer(old_path.read_text(encoding="utf-8"))}
    if not old:
        return new

    def repl(m: re.Match[str]) -> str:
        body = old.get(m.group("id"), m.group("body"))
        return f'<!-- ekos:manual id="{m.group("id")}" -->\n{body}\n<!-- /ekos:manual -->'

    return MANUAL_RE.sub(repl, new)


def slug(s: str) -> str:
    return re.sub(r"[^A-Za-z0-9._-]+", "-", s).strip("-").lower()


def rel_link(from_page: str, to_page: str) -> str:
    """A relative link between two pages given as paths under the docs root."""
    a = Path(from_page).parent
    b = Path(to_page)
    try:
        return str(Path(*([".."] * len(a.parts)), b)) if a.parts else str(b)
    except TypeError:
        return str(b)


# ── Mermaid ────────────────────────────────────────────────────────────────────────────────────


def mermaid(body: str) -> str:
    return f"```mermaid\n{body.rstrip()}\n```\n"


def m_id(s: str) -> str:
    """An identifier Mermaid accepts for an entity or node."""
    return re.sub(r"[^A-Za-z0-9_]", "_", s)


def m_type(t: str) -> str:
    """An erDiagram attribute type: one word, no punctuation."""
    t = re.sub(r"\(.*?\)", "", t or "unknown").strip()
    t = re.sub(r"[^A-Za-z0-9_]+", "_", t).strip("_")
    return t or "unknown"


def m_label(s: str) -> str:
    return s.replace('"', "'").replace("\n", " ")[:80]


# ── EKOS RFC 0298 §4.5: an unfilled manual section renders nothing ─────────────────────────────

TO_FILL = ("<!-- Sections for people to fill in: write between a pair of markers below; "
           "the next generation moves the text to its place on the page. -->")
_BLOCK_RE = re.compile(r"<!-- ekos:manual id=\"(?P<id>[\w.-]+)\" -->(?P<body>.*?)<!-- /ekos:manual -->", re.S)


def unfilled(body: str) -> bool:
    """Blank, the generator's italic prompt, or the prompt kept as a comment."""
    for line in (x.strip() for x in body.splitlines()):
        if line and not (len(line) >= 2 and line.startswith("_") and line.endswith("_")) \
                and not (line.startswith("<!--") and line.endswith("-->")):
            return False
    return True


def _prompt(body: str) -> str:
    parts = []
    for line in (x.strip() for x in body.splitlines()):
        if line:
            parts.append(line.removeprefix("<!--").removesuffix("-->").strip().strip("_").replace("--", "–"))
    return " ".join(parts)


def _drop_empty_headings(text: str) -> str:
    lines = text.split("\n")

    def level(line: str) -> int:
        t = line.lstrip()
        n = len(t) - len(t.lstrip("#"))
        return n if n and t[n:].startswith(" ") else 0

    keep = [True] * len(lines)
    in_code = False
    for i, line in enumerate(lines):
        if line.lstrip().startswith("```"):
            in_code = not in_code
        n = level(line)
        if in_code or n < 2:
            continue
        nxt = next((j for j in range(i + 1, len(lines)) if lines[j].strip()), None)
        if nxt is None or 0 < level(lines[nxt]) <= n:
            keep[i] = False
    out: list[str] = []
    for line, k in zip(lines, keep):
        if k and not (not line.strip() and out and not out[-1].strip()):
            out.append(line)
    return "\n".join(out)


def settle_manual(text: str) -> str:
    """EKOS RFC 0298 §4.5: a manual section nobody filled moves to the end of the page with its
    prompt as a comment (a heading left empty goes); a filled one stays in place. Idempotent."""
    blocks = list(_BLOCK_RE.finditer(text))
    if all(not unfilled(m.group("body")) for m in blocks):
        return text
    kept, tail, last = [], [], 0
    for m in blocks:
        if not unfilled(m.group("body")):
            continue
        kept.append(text[last:m.start()])
        last = m.end()
        tail.append(f'<!-- ekos:manual id="{m.group("id")}" -->\n<!-- {_prompt(m.group("body"))} -->\n<!-- /ekos:manual -->')
    kept.append(text[last:])
    body = "".join(kept).replace(TO_FILL + "\n", "")
    return _drop_empty_headings(body).rstrip() + "\n\n" + TO_FILL + "\n" + "\n".join(tail) + "\n"
