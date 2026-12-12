"""Write the documentation set to disk.

* Manual sections already on disk are carried into the regenerated pages.
* A generated page (front matter ``ekos_generated: true``) that is no longer produced — a dropped
  table, a removed mart — is deleted. Pages people add by hand (no such marker) are never touched.
* Files are rewritten only when their content changed, so the publishers and git see real diffs.
* The machine-readable twin (EKOS RFC 0297) goes to ``<out>/_model/``; a file the previous twin
  listed and this one does not is deleted. ``twin=False`` writes none and removes the old one.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

from . import config, lineage, project, twin
from .ids import FILE as IDS_FILE
from .ids import Ids
from .md import keep_manual, settle_manual
from .pages import Site


@dataclass
class Result:
    written: list[str]
    unchanged: list[str]
    removed: list[str]
    warnings: list[str]


def _labels(path: Path | None) -> dict[str, dict[str, dict[str, str]]]:
    """`--labels`: code labels the ledger holds (table → column → code → label, lower case)."""
    if path is None or not path.is_file():
        return {}
    raw = json.loads(path.read_text(encoding="utf-8"))
    return {str(t).lower(): {str(c).lower(): {str(k): str(v) for k, v in (vals or {}).items()}
                             for c, vals in (cols or {}).items()}
            for t, cols in (raw or {}).items()}


def generate(pipeline: Path, out: Path, evidence: Path | None, cfg_path: Path | None, with_twin: bool = True,
             labels: Path | None = None) -> Result:
    cfg = config.load(cfg_path)
    p = project.load(pipeline, evidence, _labels(labels))
    lin = lineage.build(p)
    # Stable TR/BR/REQ/CON ids live beside the pages, in a folder the composer and the
    # publishers skip (EKOS RFC 0294).
    ids_path = out / IDS_FILE
    site = Site(p, cfg, lin, ids=Ids.load(ids_path))
    pages = site.build()

    out.mkdir(parents=True, exist_ok=True)
    produced: set[Path] = set()
    res = Result([], [], [], [])
    for page in pages:
        target = out / page.path
        target.parent.mkdir(parents=True, exist_ok=True)
        text = settle_manual(keep_manual(page.render(), target))
        produced.add(target.resolve())
        if target.exists() and target.read_text(encoding="utf-8") == text:
            res.unchanged.append(page.path)
            continue
        target.write_text(text, encoding="utf-8")
        res.written.append(page.path)

    if site.ids.save(ids_path):
        res.written.append(str(IDS_FILE))
    _write_twin(out, twin.build(site) if with_twin else {}, res)
    for old in out.rglob("*.md"):
        if old.resolve() in produced or "_evidence" in old.parts:
            continue
        head = old.read_text(encoding="utf-8")[:400]
        if "ekos_generated: true" in head:
            old.unlink()
            res.removed.append(str(old.relative_to(out)))
    for d in sorted((x for x in out.rglob("*") if x.is_dir()), key=lambda x: -len(x.parts)):
        if not any(d.iterdir()):
            d.rmdir()

    res.warnings += [f"lineage: {u}" for u in lin.unresolved] + site.warnings
    if not any([p.evidence.status, p.evidence.check, p.evidence.reconcile, p.evidence.run_results]):
        res.warnings.append("no run evidence found: quality pages show definitions only (run `collect` first)")
    return res


def _write_twin(out: Path, files: dict[str, str], res: Result) -> None:
    base = out / twin.DIR
    old_manifest = base / "manifest.json"
    listed: set[str] = set()
    if old_manifest.exists():
        try:
            listed = set(json.loads(old_manifest.read_text(encoding="utf-8")).get("files", {})) | {"manifest.json"}
        except ValueError:
            listed = set()
    for rel, text in files.items():
        target = base / rel
        shown = f"{twin.DIR}/{rel}"
        if target.exists() and target.read_text(encoding="utf-8") == text:
            res.unchanged.append(shown)
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
        res.written.append(shown)
    for rel in sorted(listed - set(files)):
        stale = base / rel
        if stale.exists():
            stale.unlink()
            res.removed.append(f"{twin.DIR}/{rel}")
    for d in sorted((x for x in base.rglob("*") if x.is_dir()), key=lambda x: -len(x.parts)) if base.exists() else []:
        if not any(d.iterdir()):
            d.rmdir()
    if base.exists() and not any(base.iterdir()):
        base.rmdir()

