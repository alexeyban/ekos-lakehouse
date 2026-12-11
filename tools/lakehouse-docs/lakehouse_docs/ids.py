"""EKOS RFC 0294: stable ids for transformations, business rules, requirements and constraints.

``TR-nnn``, ``BR-nnn``, ``REQ-nnn`` and ``CON-nnn`` (and, RFC 0296, ``DQ-nnn`` and ``ADR-nnn``) are assigned once and kept in
``<docs>/_ekos/ids.json``. A new subject gets the next free number; a subject that disappears keeps
its number in the file, so the number is never given to anything else. Subjects first seen in the
same run are numbered in sorted order, so a fresh run is deterministic.
"""

from __future__ import annotations

import json
from collections.abc import Iterable
from pathlib import Path

KINDS = ("TR", "BR", "REQ", "CON", "DQ", "ADR")  # DQ and ADR: EKOS RFC 0296
FILE = Path("_ekos") / "ids.json"


class Ids:
    def __init__(self, known: dict[str, dict[str, int]] | None = None) -> None:
        self.known: dict[str, dict[str, int]] = {k: dict((known or {}).get(k, {})) for k in KINDS}
        self._loaded = json.dumps(self.known, sort_keys=True)

    @classmethod
    def load(cls, path: Path | None) -> Ids:
        if path is None or not path.exists():
            return cls()
        raw = json.loads(path.read_text(encoding="utf-8"))
        return cls({k: {str(s): int(n) for s, n in (raw.get(k) or {}).items()} for k in KINDS})

    def reserve(self, kind: str, subjects: Iterable[str]) -> None:
        """Number every subject not seen before, in sorted order, after the highest number used."""
        ids = self.known[kind]
        nxt = max(ids.values(), default=0) + 1
        for s in sorted(set(subjects) - set(ids)):
            ids[s] = nxt
            nxt += 1

    def claim(self, kind: str, subject: str, number: int) -> bool:
        """Keep a number a person wrote (``REQ-007``). False when another subject holds it."""
        ids = self.known[kind]
        holder = next((s for s, n in ids.items() if n == number), None)
        if holder not in (None, subject):
            return False
        ids[subject] = number
        return True

    def get(self, kind: str, subject: str) -> str:
        if subject not in self.known[kind]:
            self.reserve(kind, [subject])
        return f"{kind}-{self.known[kind][subject]:03d}"

    def changed(self) -> bool:
        return json.dumps(self.known, sort_keys=True) != self._loaded

    def save(self, path: Path) -> bool:
        if not self.changed() and path.exists():
            return False
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(self.known, indent=1, sort_keys=True) + "\n", encoding="utf-8")
        self._loaded = json.dumps(self.known, sort_keys=True)
        return True
