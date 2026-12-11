"""EKOS RFC 0295: solution architecture and operations documentation.

Source systems, the logical data flow, integration patterns, the data lifecycle, consumers, C4 at
three levels, deployment, security, the technology stack, NFRs, capacity, monitoring, a runbook
per pipeline, backup and recovery, CI/CD.

Every row comes from something the project states: the lock, the generated pipeline files, the
deployment files it declares (compose, Helm values, Terraform), the run history and the other
collected evidence. A container is drawn only when a declared deployment names it; a target only
a person (or ``[sla]`` / ``[nfr]``) set is shown; anything else is a manual section.
"""

from __future__ import annotations

import datetime as dt
import itertools
import math
import re
import statistics
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING, Any

import yaml

from .md import code, esc, m_id, m_label, manual, mermaid, table

if TYPE_CHECKING:
    from .pages import Site

RUNBOOKS = "operations/runbooks"
SECURITY = "architecture/security.md"
SKIP_DIRS = {".git", "target", "node_modules", "dbt_packages", "logs", "_evidence", ".dagster"}

# Image name fragment → (technology, what it does, drawn as a store).
_KNOWN: list[tuple[str, str, str, bool]] = [
    ("trino", "Trino", "query engine: moves source rows into Iceberg, runs the dbt SQL", False),
    ("polaris", "Apache Polaris", "Iceberg REST catalog", False),
    ("seaweedfs", "SeaweedFS", "S3 object storage for Iceberg data and metadata", True),
    ("minio", "MinIO", "S3 object storage for Iceberg data and metadata", True),
    ("pgvector", "PostgreSQL with pgvector", "relational database", True),
    ("postgres", "PostgreSQL", "relational database", True),
    ("oracle", "Oracle Database", "relational database", True),
    ("dagster", "Dagster", "orchestrator: schedules bronze loads, dbt builds and maintenance", False),
    ("otel", "OpenTelemetry Collector", "receives health metrics", False),
    ("opentelemetry", "OpenTelemetry Collector", "receives health metrics", False),
    ("superset", "Apache Superset", "dashboards over the gold marts", False),
    ("aws-cli", "AWS CLI", "one-shot set-up job", False),
    ("curl", "curl", "one-shot set-up job", False),
    ("ekos", "EKOS", "knowledge ledger, generator and console", False),
    ("dex", "Dex", "OIDC sign-in", False),
]
_SECRET = re.compile(r"PASSWORD|SECRET|TOKEN|_KEY$|KEY_|PRIVATE|CREDENTIAL", re.IGNORECASE)


# ══ Deployment files ═══════════════════════════════════════════════════════════════════════════


@dataclass
class Service:
    name: str
    image: str            # "repo:tag", or "" when built from a context
    build: str            # the build context, when built locally
    file: str             # the deployment file, as the page names it
    ports: list[str] = field(default_factory=list)
    depends_on: list[str] = field(default_factory=list)
    env_names: list[str] = field(default_factory=list)
    volumes: int = 0
    memory: str = ""
    network: str = ""

    @property
    def version(self) -> str:
        if not self.image:
            return "built from " + (self.build or "a local context")
        repo, _, tag = self.image.rpartition(":")
        return tag if repo and "/" not in tag else "latest (no tag)"

    @property
    def repo(self) -> str:
        repo, _, tag = self.image.rpartition(":")
        return repo if repo and "/" not in tag else self.image

    def known(self) -> tuple[str, str, bool]:
        # The image decides; the build context or the service name only when there is no image.
        for hay in (self.repo, self.build, self.name):
            for frag, tech, purpose, store in _KNOWN:
                if hay and frag in hay.lower():
                    return tech, purpose, store
        return (self.repo or self.name), "—", False


@dataclass
class Deployment:
    files: list[str] = field(default_factory=list)
    services: list[Service] = field(default_factory=list)
    volumes: list[tuple[str, str]] = field(default_factory=list)     # (file, volume)
    images: list[tuple[str, str]] = field(default_factory=list)      # Helm / Terraform: (file, image)
    unread: list[str] = field(default_factory=list)


def _names(v: Any) -> list[str]:
    if isinstance(v, dict):
        return [str(k) for k in v]
    if isinstance(v, list):
        return [str(x).split("=", 1)[0] for x in v]
    return []


def _compose(path: Path, shown: str, d: Deployment) -> None:
    doc = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    for name, svc in sorted((doc.get("services") or {}).items()):
        svc = svc or {}
        build = svc.get("build")
        if isinstance(build, dict):
            build = build.get("context", "")
        d.services.append(Service(
            str(name), str(svc.get("image") or ""), str(build or ""), shown,
            [str(p) for p in svc.get("ports") or []], _names(svc.get("depends_on")),
            sorted(_names(svc.get("environment"))), len(svc.get("volumes") or []),
            str(svc.get("mem_limit") or ((svc.get("deploy") or {}).get("resources") or {}).get("limits", {}).get("memory", "")),
            str(svc.get("network_mode") or "")))
    d.volumes += [(shown, str(v)) for v in sorted(doc.get("volumes") or {})]


def _helm_images(v: Any, out: list[str]) -> None:
    if isinstance(v, dict):
        repo, tag = v.get("repository"), v.get("tag")
        if isinstance(repo, str) and tag is not None:
            out.append(f"{repo}:{tag}")
        for x in v.values():
            _helm_images(x, out)
    elif isinstance(v, list):
        for x in v:
            _helm_images(x, out)


def _is_compose(p: Path) -> bool:
    return p.suffix in (".yml", ".yaml") and ("compose" in p.name)


def deployment(site: Site) -> Deployment:
    """The deployment files the pipeline repository holds, plus those `deployment` names."""
    root = site.p.root
    found: list[Path] = []
    # A file outside the pipeline repository is shown as `deployment` names it.
    named: dict[Path, str] = {}
    for p in sorted(root.rglob("*")):
        rel = p.relative_to(root)
        if any(part in SKIP_DIRS for part in rel.parts) or len(rel.parts) > 4 or not p.is_file():
            continue
        if _is_compose(p) or p.suffix == ".tf" or (p.name in ("values.yaml", "values.yml") and (p.parent / "Chart.yaml").exists()):
            found.append(p)
    d = Deployment()
    for extra in site.cfg.deployment:
        p = Path(extra) if Path(extra).is_absolute() else root / extra
        if p.exists():
            found.append(p.resolve())
            named.setdefault(p.resolve(), extra)
        else:
            d.unread.append(f"{extra} (not found)")
    for p in found:
        try:
            shown = str(p.relative_to(root))
        except ValueError:
            shown = named.get(p, str(Path(*p.parts[-3:])))
        if shown in d.files:
            continue
        d.files.append(shown)
        try:
            if p.suffix == ".tf":
                d.images += [(shown, m) for m in re.findall(r'image\s*=\s*"([^"$]+)"', p.read_text(encoding="utf-8"))]
            elif p.name.startswith("values."):
                imgs: list[str] = []
                _helm_images(yaml.safe_load(p.read_text(encoding="utf-8")), imgs)
                d.images += [(shown, i) for i in imgs]
            else:
                _compose(p, shown, d)
        except (OSError, yaml.YAMLError) as e:
            d.unread.append(f"{shown}: {e}")
    return d


# ══ Run history ════════════════════════════════════════════════════════════════════════════════


def _n(n: int, word: str) -> str:
    return f"{n} {word}" + ("" if n == 1 else "s")


def _pct(values: list[float], q: float) -> float:
    """Nearest-rank percentile."""
    s = sorted(values)
    return s[max(0, math.ceil(q * len(s)) - 1)]


def _secs(v: float) -> str:
    return f"{v:.1f} s" if v < 120 else f"{v / 60:.1f} min"


@dataclass
class Runs:
    """`lakehouse runs --json`: every recorded run per table and layer."""

    facts: list[dict[str, Any]]

    def by_run(self) -> dict[str, list[dict[str, Any]]]:
        out: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for f in self.facts:
            out[f.get("run_id", "")].append(f)
        return out

    def wall_times(self) -> list[float]:
        """Per run id: from the earliest start (time − duration) to the latest report, in seconds."""
        out = []
        for facts in self.by_run().values():
            timed = [f for f in facts if f.get("at") is not None]
            if not timed:
                continue
            start = min(f["at"] - (f.get("duration_ms") or 0) / 1000 for f in timed)
            out.append(max(f["at"] for f in timed) - start)
        return out

    def per_table(self, layer: str) -> dict[str, list[dict[str, Any]]]:
        out: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for f in self.facts:
            if f.get("layer") == layer:
                out[f.get("table", "")].append(f)
        for v in out.values():
            v.sort(key=lambda f: f.get("at") or 0)
        return out

    def summary(self) -> str:
        w = self.wall_times()
        if not w:
            return "no run recorded"
        return f"median {_secs(statistics.median(w))}, p95 {_secs(_pct(w, 0.95))} over {len(w)} runs"


def _runs(site: Site) -> Runs:
    return Runs(list(site.p.evidence.runs or []))


# ══ Shared facts ═══════════════════════════════════════════════════════════════════════════════


def _maintenance(site: Site) -> dict[str, str]:
    """`expire_snapshots` / `remove_orphan_files` retention, from the generated maintenance SQL."""
    out: dict[str, str] = {}
    bronze = site.p.root / "bronze"
    for f in sorted(bronze.rglob("maintenance.sql"))[:50] if bronze.exists() else []:
        text = f.read_text(encoding="utf-8")
        for op in ("expire_snapshots", "remove_orphan_files"):
            m = re.search(op + r"\(retention_threshold\s*=>\s*'([^']+)'\)", text)
            if m:
                out.setdefault(op, m.group(1))
    return out


def _retry(site: Site) -> str:
    defs = site.p.root / "dagster" / "definitions.py"
    if not defs.exists():
        return "not read: the pipeline repository has no `dagster/definitions.py`"
    text = defs.read_text(encoding="utf-8")
    m = re.search(r"RetryPolicy\(([^)]*)\)", text)
    if m:
        return f"Dagster `RetryPolicy({esc(m.group(1).strip())})`"
    return "none in the orchestrator: a failed asset is retried by the next scheduled run"


def _dbt_adapter(site: Site) -> str:
    f = site.p.root / "dbt" / "profiles.yml"
    if not f.exists():
        return ""
    m = re.search(r"^\s*type:\s*([\w-]+)", f.read_text(encoding="utf-8"), re.MULTILINE)
    return m.group(1) if m else ""


def _file_sources(site: Site) -> list[str]:
    d = site.p.root / "dbt" / "models"
    out = []
    for f in sorted(d.rglob("*.yml")) if d.exists() else []:
        try:
            doc = yaml.safe_load(f.read_text(encoding="utf-8")) or {}
        except yaml.YAMLError:
            continue
        for src in doc.get("sources") or []:
            name = str(src.get("name", ""))
            if name.endswith("_files"):
                out += [f"{name}.{t.get('name')}" for t in src.get("tables") or []]
    return out


def _consumers(site: Site) -> list[tuple[str, str, list[str]]]:
    """(name, kind, gold tables it reads) from `[[consumers]]` and the Superset dashboards."""
    out = [(c.get("name", ""), "declared consumer", [c.get("uses", "")] if c.get("uses") else []) for c in site.cfg.consumers]
    for d in (site.p.evidence.dashboards or {}).get("dashboards", []):
        reads = sorted({n["table"] for c in d.get("charts", []) for n in c.get("chain", []) if n.get("layer") == "gold"})
        out.append((d.get("title", ""), "Superset dashboard", reads))
    return out


def _system_class(site: Site) -> str:
    from .governance import Classification, _rank
    cl = Classification(site)
    return max((cl.table_class(t) for t in site.p.tables), key=_rank, default=cl.default)


# ══ Source systems, flow, patterns, lifecycle, consumers ═══════════════════════════════════════


def systems_page(site: Site) -> None:
    p, cfg, here = site.p, site.cfg, "source/systems.md"
    s = p.settings
    runs = _runs(site).per_table("bronze")
    full = [t for t in p.tables if t.mode == "full"]
    rows_full = sum((runs.get(t.qualified) or [{}])[-1].get("rows") or 0 for t in full)
    lossy = sum(1 for t in p.tables for c in t.columns if c.lossiness not in ("exact", ""))
    limits = [f"{len(p.refused)} table(s) refused (no faithful landing)" if p.refused else "",
              f"{lossy} column(s) land with a lossy type" if lossy else ""]
    areas = sorted({t.schema for t in p.tables})
    rows = [(esc(cfg.source_system), esc(s.get("source_engine") or cfg.source_system), "database",
             ", ".join(code(a) for a in areas) + f" ({len(p.tables)} tables)",
             f"JDBC through the Trino catalog {code(s.get('source_catalog'))}", f"{code(s.get('bronze_schedule'))} ({', '.join(f'{n} {m}' for m, n in sorted(Counter(t.mode for t in p.tables).items()))})",
             f"{rows_full:,} rows in {_n(len(full), 'full-load table')} (last run)" if full and runs else "—", "relational tables",
             _system_class(site), "; ".join(x for x in limits if x) or "—")]
    files = _file_sources(site)
    if files:
        rows.append(("Files", "files read by the translated ETL", "file", f"{len(files)} file source(s)", "landed as text by the ETL translation",
                     code(s.get("bronze_schedule")), "—", "delimited / fixed-width text", "—", "—"))
    body = ("Every system data comes from. Volume is counted from the recorded runs (rows only); the class is the highest "
            "class of the system's columns (data classification). Engine limits of the source are on the source pages.\n\n")
    body += table(["System", "Technology", "Type", "Data", "Connection", "Refresh", "Volume", "Format", "Class", "Known limitations"], rows)
    if cfg.source_description:
        body += f"\n{esc(cfg.source_description)}\n"
    body += "\n## Owner and availability\n\n" + manual("source-systems-owner", "_Per system: owner, contact, availability window, maintenance windows._")
    site.add(here, "Source systems", 9, body)


def flow_page(site: Site) -> None:
    p, here = site.p, "architecture/data-flow.md"
    cons = _consumers(site)
    lines = ["flowchart LR", '  S[("Source systems")]', f'  R["Raw copy<br/>{len(p.tables)} tables, every load kept"]',
             f'  C["Conformed entities<br/>{len(p.silver)} tables, latest row per key"]']
    if p.snapshots:
        lines.append(f'  H["History<br/>{len(p.snapshots)} versioned tables"]')
    lines.append(f'  M["Business marts<br/>{len(p.gold)} marts"]')
    lines += ["  S -- extract --> R", "  R -- clean, deduplicate, mask --> C", "  C -- aggregate, join --> M"]
    if p.snapshots:
        lines.append("  C -- version --> H")
    for i, (name, _, _) in enumerate(cons):
        lines += [f'  U{i}["{m_label(name)}"]', f"  M --> U{i}"]
    body = ("The data flow without product names: what each stage holds and what happens between them. The same flow "
            "with its technology is on the architecture page; table by table it is on the lineage pages.\n\n")
    body += mermaid("\n".join(lines))
    stages = [
        ("Raw copy (bronze)", "every source row as loaded, with load metadata; deletions as markers", "extraction, unchanged values"),
        ("Conformed (silver)", "one current row per business key; deleted rows removed; personal data masked as approved", "deduplication, typing, masking"),
    ]
    if p.snapshots:
        stages.append(("History", "every version of a row, with validity dates", "snapshots of conformed tables"))
    stages.append(("Business marts (gold)", "measures by the dimensions people asked for", "aggregation and joins, from written definitions"))
    body += "\n" + table(["Stage", "Holds", "Made by"], stages)
    site.add(here, "Logical data flow", 22, body)


def patterns_page(site: Site) -> None:
    p, here = site.p, "architecture/integration-patterns.md"
    full = [t.qualified for t in p.tables if t.mode == "full"]
    inc = [t.qualified for t in p.tables if t.mode == "incremental"]
    dele = [t.qualified for t in p.tables if t.keyset_deletes]
    files = _file_sources(site)

    def names(xs: list[str]) -> str:
        return ", ".join(code(x) for x in xs[:12]) + (f" and {len(xs) - 12} more" if len(xs) > 12 else "")

    rows = []
    if full:
        rows.append(("Full refresh", f"{len(full)}: {names(full)}", "exactly the source as of the run: the table is replaced in one Iceberg commit",
                     "a failed statement leaves the previous copy in place", "a rerun replaces the table again: idempotent",
                     "a row deleted in the source is gone after the next run"))
    if inc:
        rows.append(("Incremental (watermark)", f"{len(inc)}: {names(inc)}", "at least once: rows changed at or after the highest loaded watermark are appended (`>=`), so a boundary row may arrive twice; silver keeps the latest row per key",
                     "a failed insert commits nothing; the watermark does not move", "a rerun appends the same rows again; silver deduplicates them",
                     "not seen by the watermark: found by the key-set diff where enabled, else kept until a reload"))
    if dele:
        rows.append(("Delete detection (key-set diff)", f"{len(dele)}: {names(dele)}", "each key missing from the source becomes a tombstone row (`_ekos_op = 'delete'`)",
                     "a run that would delete more than the guard allows stops and waits for a person", "a rerun finds no new missing key",
                     "the tombstone removes the row from silver; bronze keeps the history"))
    if p.snapshots:
        rows.append(("History snapshot", f"{len(p.snapshots)}: {names([x.name for x in p.snapshots])}", "a new version per change seen at build time",
                     "a failed snapshot fails the build; the previous versions stay", "a rerun with no change adds nothing",
                     "the open version is closed when the row disappears from its input"))
    if files:
        rows.append(("File landing", f"{len(files)}: {names(files)}", "every file of the run, as text, with its name and line", "a file that does not parse fails the run",
                     "a rerun lands the same files again", "—"))
    body = "Only the patterns this project uses, with the tables that use each.\n\n"
    body += table(["Pattern", "Tables", "Delivery guarantee", "Error handling", "Rerun", "Hard-deleted rows"], rows)
    site.add(here, "Integration patterns", 23, body)


def lifecycle_page(site: Site) -> None:
    p, cfg, here = site.p, site.cfg, "architecture/data-lifecycle.md"
    mt = _maintenance(site)
    expiry = mt.get("expire_snapshots")
    time_travel = f"Iceberg snapshots kept {expiry} (`expire_snapshots`), orphan files removed after {mt.get('remove_orphan_files', '—')}" if expiry else "Iceberg snapshots, expired by the maintenance job (threshold not read: no generated maintenance SQL)"

    def keep(layer: str) -> str:
        return esc(cfg.retention.get(layer, "")) or "—"

    rows = [
        ("Bronze", keep("bronze"), "full-load tables: the current copy only (older copies through snapshots); incremental tables: every loaded change row", time_travel, "tombstone rows where delete detection is on"),
        ("Silver", keep("silver"), "the current row per key only", "rebuilt by every dbt run; Iceberg snapshots as for bronze", "deleted rows removed"),
    ]
    if p.snapshots:
        rows.append(("History (snapshots)", keep("history"), "every version with `dbt_valid_from` / `dbt_valid_to`", "never pruned by the pipeline", "the version is closed, not removed"))
    rows.append(("Gold", keep("gold"), "as the mart definition aggregates it", "rebuilt by every dbt run", "follows silver"))
    body = (f"How long data stays in each layer, what history is kept and how deletions travel. Retention targets come from "
            f"`[retention]` in `lakehouse-docs.toml`; Iceberg maintenance runs on {code(p.settings.get('maintenance_schedule'))}.\n\n")
    body += table(["Layer", "Retention target", "History kept", "Snapshots", "Deletion"], rows)
    body += "\n## Archiving and legal hold\n\n" + manual("lifecycle-archive", "_Archiving, legal holds and the deletion requests the product must honour._")
    site.add(here, "Data lifecycle", 24, body)


def consumers_page(site: Site) -> None:
    here = "architecture/consumers.md"
    rows = [(esc(n), kind, ", ".join(code(r) for r in reads) or "—") for n, kind, reads in _consumers(site)]
    body = "Who reads the data product: the consumers `lakehouse-docs.toml` declares and the Superset dashboards ekos-lakehouse knows, with the marts each reads.\n\n"
    body += table(["Consumer", "Kind", "Reads"], rows)
    for d in (site.p.evidence.dashboards or {}).get("dashboards", []):
        body += f"\n### {esc(d.get('title'))}\n\n" + table(["Chart", "Dataset", "State"], [
            (esc(c.get("name")), code(c.get("dataset")), site.status_badge(c.get("state"))) for c in d.get("charts", [])])
    body += "\n## Other consumers\n\n" + manual("consumers-other", "_Exports, APIs, notebooks and teams that read the marts directly._")
    site.add(here, "Consumers", 25, body)


# ══ C4 ═════════════════════════════════════════════════════════════════════════════════════════


def _q(s: str) -> str:
    """Text for a Mermaid C4 argument: no quotes, no commas (they split arguments), no backticks."""
    return m_label(s).replace(",", " ·").replace("`", "")


def context_page(site: Site) -> None:
    p, cfg, here = site.p, site.cfg, "architecture/system-context.md"
    lines = ["C4Context", f'  title System context: {_q(cfg.project)}']
    rows = []
    for i, o in enumerate(cfg.owners):
        lines.append(f'  Person(p{i}, "{_q(o.name)}", "{_q(o.role)}")')
        rows.append(("person", esc(o.name), esc(o.role)))
    lines.append(f'  System(dp, "{_q(cfg.project)}", "bronze {len(p.tables)}, silver {len(p.silver)}, gold {len(p.gold)} tables")')
    lines.append(f'  System_Ext(src, "{_q(cfg.source_system)}", "source")')
    rows += [("system", esc(cfg.project), "this data product"), ("external system", esc(cfg.source_system), "source")]
    lines.append('  System_Ext(ekos, "EKOS", "plans and generates the pipeline, records every run")')
    rows.append(("external system", "EKOS", "plans and generates the pipeline, records every run"))
    for i, x in enumerate(cfg.external_systems):
        lines.append(f'  System_Ext(x{i}, "{_q(x.get("name", ""))}", "{_q(x.get("description", ""))}")')
        rows.append(("external system", esc(x.get("name")), esc(x.get("description"))))
    for i, (name, kind, _) in enumerate(_consumers(site)):
        lines.append(f'  System_Ext(c{i}, "{_q(name)}", "{_q(kind)}")')
        rows.append(("consumer", esc(name), kind))
    lines.append('  Rel(src, dp, "rows")')
    lines.append('  Rel(ekos, dp, "generates and checks")')
    lines += [f'  Rel(dp, c{i}, "gold marts")' for i in range(len(_consumers(site)))]
    lines += [f'  Rel(p{i}, dp, "owns")' for i in range(len(cfg.owners))]
    lines += [f'  Rel(dp, x{i}, "uses")' for i in range(len(cfg.external_systems))]
    body = ("C4 level 1: the data product, the people around it and the systems it talks to. People come from `[[owners]]`, "
            "consumers from `[[consumers]]` and the dashboards, other systems from `external-systems`.\n\n")
    body += mermaid("\n".join(lines)) + "\n" + table(["Element", "Name", "Role"], rows)
    site.add(here, "System context (C4 level 1)", 26, body)


def containers_page(site: Site, d: Deployment) -> None:
    here = "architecture/containers.md"
    body = "C4 level 2: the containers of the declared deployment, each with its technology, version and purpose.\n\n"
    if not d.services and not d.images:
        svc = ((site.p.evidence.tables or {}).get("settings") or {})
        body += ("**The deployment is not declared**: no compose file, Helm values or Terraform in the pipeline repository, "
                 "and none named in `deployment` (`lakehouse-docs.toml`). No container is drawn.\n")
        if svc:
            body += "\nEndpoints `lakehouse tables` reports:\n\n" + table(["Service", "Endpoint"], [(k, code(v)) for k, v in sorted(svc.items())])
        site.add(here, "Containers (C4 level 2)", 27, body)
        return
    lines = ["C4Container", f"  title Containers: {_q(site.cfg.project)}"]
    for f in sorted({s.file for s in d.services}):
        lines.append(f'  System_Boundary({m_id("b_" + f)}, "{_q(f)}") {{')
        for s in [x for x in d.services if x.file == f]:
            tech, purpose, store = s.known()
            kind = "ContainerDb" if store else "Container"
            lines.append(f'    {kind}({m_id(f + "_" + s.name)}, "{_q(s.name)}", "{_q(tech)} {_q(s.version)}", "{_q(purpose)}")')
        lines.append("  }")
    for s in d.services:
        for dep in s.depends_on:
            if any(x.name == dep and x.file == s.file for x in d.services):
                lines.append(f'  Rel({m_id(s.file + "_" + s.name)}, {m_id(s.file + "_" + dep)}, "uses")')
    body += mermaid("\n".join(lines)) if d.services else ""
    body += "\n" + table(["Container", "File", "Technology", "Version", "Purpose", "Depends on"], [
        (code(s.name), code(s.file), s.known()[0], code(s.version), s.known()[1], ", ".join(code(x) for x in s.depends_on) or "—")
        for s in d.services])
    if d.images:
        body += "\n## Images in Helm values and Terraform\n\n" + table(["File", "Image"], [(code(f), code(i)) for f, i in d.images])
    if d.unread:
        body += "\nNot read: " + "; ".join(esc(u) for u in d.unread) + ".\n"
    site.add(here, "Containers (C4 level 2)", 27, body)


def components_page(site: Site) -> None:
    p, here = site.p, "architecture/components.md"
    root = p.root
    parts = [
        ("bronze", "Bronze SQL", "Trino SQL", f"create, load, watermark, maintenance per table ({_n(len(p.tables), 'table')})", (root / "bronze").exists() or bool(p.tables)),
        ("silver", "Silver models", "dbt", f"{_n(len(p.silver), 'model')} with their tests", bool(p.silver)),
        ("snap", "Snapshots", "dbt", _n(len(p.snapshots), "history table"), bool(p.snapshots)),
        ("gold", "Gold marts", "dbt", f"{_n(len(p.gold), 'mart')} from written definitions", bool(p.gold)),
        ("etl", "Translated ETL", "dbt", f"{_n(len(p.other_models), 'model')} translated from Pentaho / Talend", bool(p.other_models)),
        ("dag", "Orchestration", "Dagster", "assets, jobs and schedules (`dagster/definitions.py`)", (root / "dagster").exists()),
        ("marts", "Mart definitions", "Markdown", f"{_n(len(p.marts), 'written description')} (`marts/`)", bool(p.marts)),
        ("props", "Change proposals", "Markdown + git branches", "breaking source changes waiting for approval (`proposals/`)", (root / "proposals").exists()),
    ]
    tools = [
        ("plan", "plan / generate", "reads the source catalog, decides each table's load mode, writes the bronze SQL and dbt project"),
        ("sync", "sync", "compares the live catalog with the plan; commits safe changes, proposes breaking ones"),
        ("recon", "reconcile", "compares source and bronze (counts, bucket and row hashes) with a planted control"),
        ("report", "run-report / status", "records every run as a fact; computes health per table and layer"),
        ("check", "check", "lineage, test and documentation coverage, drift, lint"),
        ("martc", "marts", "drafts gold SQL from a description under an anti-invention check"),
    ]
    present = [x for x in parts if x[4]]
    lines = ["C4Component", "  title Components: the pipeline repository and the commands that act on it",
             '  Container_Boundary(repo, "Pipeline repository") {']
    lines += [f'    Component({k}, "{_q(n)}", "{_q(t)}", "{_q(w)}")' for k, n, t, w, _ in present]
    lines += ["  }", '  Container_Boundary(lh, "ekos-lakehouse (EKOS extension)") {']
    lines += [f'    Component({k}, "lakehouse {_q(n)}", "Rust", "{_q(w)}")' for k, n, w in tools]
    lines.append("  }")
    keys = {k for k, *_ in present}
    rels = [("plan", "bronze", "writes"), ("plan", "silver", "writes"), ("sync", "props", "opens"), ("martc", "gold", "drafts"),
            ("martc", "marts", "reads"), ("dag", "bronze", "runs"), ("dag", "silver", "builds"), ("dag", "gold", "builds"),
            ("dag", "report", "reports runs"), ("check", "silver", "measures")]
    lines += [f'  Rel({a}, {b}, "{w}")' for a, b, w in rels if a in keys | {k for k, *_ in tools} and b in keys | {k for k, *_ in tools}]
    body = ("C4 level 3: what the pipeline repository is made of and the ekos-lakehouse commands that write, run and check it. "
            "When the documentation also covers the source application's code, its own decomposition is under "
            "*Architecture › application*.\n\n")
    body += mermaid("\n".join(lines))
    body += "\n" + table(["Component", "Technology", "Holds / does"], [(n, t, w) for _, n, t, w, _ in present] + [(f"`lakehouse {n}`", "Rust", w) for _, n, w in tools])
    site.add(here, "Components (C4 level 3)", 28, body)


def deployment_page(site: Site, d: Deployment) -> None:
    cfg, here = site.cfg, "architecture/deployment.md"
    body = "Where the containers run, from the declared deployment files. Environment variables are listed by name only.\n\n"
    if d.files:
        body += "Files read: " + ", ".join(code(f) for f in d.files) + ".\n\n"
        body += table(["Service", "File", "Image", "Ports", "Network", "Volumes", "Memory limit", "Environment (names)"], [
            (code(s.name), code(s.file), code(s.image or f"build {s.build}"), ", ".join(code(x) for x in s.ports) or "—", s.network or "default",
             s.volumes, s.memory or "—", ", ".join(code(x) for x in s.env_names) or "—") for s in d.services])
        if d.volumes:
            body += "\n**Named volumes:** " + ", ".join(f"{code(v)} ({f})" for f, v in d.volumes) + "\n"
    else:
        body += "_No deployment file declared._\n"
    body += "\n## Environments\n\n"
    if cfg.environments:
        body += table(["Environment", "Purpose", "Notes"], [(e.get("name", ""), e.get("purpose", ""), e.get("notes", "")) for e in cfg.environments])
    body += manual("deployment-topology", "_Production topology: hosts or cloud services, network zones, scaling, who can deploy._")
    site.add(here, "Deployment", 29, body)


# ══ Security, stack, NFR, capacity ═════════════════════════════════════════════════════════════


def security_page(site: Site, d: Deployment) -> None:
    here = SECURITY
    masked = site._masked()
    secrets = sorted({(s.file, n) for s in d.services for n in s.env_names if _SECRET.search(n)})
    body = "How the data product protects its data and credentials. Values are never written here: only the names of the variables that hold them.\n\n"
    body += "## Identity and access\n\n"
    body += ("People work through the EKOS console: its sign-in (OIDC, or local sign-in on one machine) and roles (read, "
             "write, review, admin) are EKOS's. A merge of a pipeline branch is an approval, so who may merge is set in "
             "the Git host.\n\n")
    body += manual("security-access", "_Identity provider, groups per role, who can read bronze, silver and gold, how access is requested and reviewed._")
    body += "\n## Secrets\n\nConfiguration names environment variables, never values:\n\n"
    rows = [("Source password", "`source-password-env` in `[extensions.lakehouse]`"), ("Masking key", "`EKOS_LH_PII_KEY`"),
            ("Alert webhook (a URL with a token)", "`alert-webhook-env`")]
    rows += [(f"{code(n)} (deployment)", code(f)) for f, n in secrets]
    body += table(["Secret", "Where it is read"], rows)
    body += "\n" + manual("security-vault", "_Where the secrets are stored (vault, key manager) and how they are rotated._")
    body += "\n## Encryption and masking\n\n"
    body += (f"{len(masked)} column(s) are masked in silver as approved (`hmac`: a keyed hash under `EKOS_LH_PII_KEY`; "
             "`null`: kept without values). Bronze keeps source values: restrict bronze namespaces to the pipeline's service "
             f"identities. Classes per column: {site.link(here, 'governance/data-classification.md', 'data classification')}; "
             f"personal data: {site.link(here, 'governance/pii-and-security.md', 'PII and masking')}.\n\n")
    body += manual("security-encryption", "_Encryption at rest (object storage, catalog database) and in transit (TLS between services)._")
    body += "\n## Agents\n\n"
    body += ("AI agents read through EKOS's MCP tools. The review steps — merging a proposal, approving a mart, signing "
             "off — are for people: the tools that would do them are not offered to agents, and nothing an agent can call "
             "writes to production tables.\n")
    site.add(here, "Security", 30, body)


def stack_page(site: Site, d: Deployment) -> None:
    here = "architecture/technology-stack.md"
    rows = []
    for s in d.services:
        tech, purpose, _ = s.known()
        rows.append((tech, code(s.version), purpose, code(s.file)))
    rows += [(i.rsplit(":", 1)[0], code(i.rsplit(":", 1)[1] if ":" in i else "latest"), "—", code(f)) for f, i in d.images]
    adapter = _dbt_adapter(site)
    dbt_version = site.p.evidence.dbt_version
    rows.append(("dbt", code(dbt_version or "not recorded"), f"transforms (adapter `dbt-{adapter}`)" if adapter else "transforms", "`dbt/` (dbt's `manifest.json`)"))
    rows.append(("Apache Iceberg", "—", "table format of every layer (Parquet files)", "lock: `target-catalog`"))
    seen: set[tuple[str, str]] = set()
    uniq = []
    for r in rows:
        if (r[0], r[1]) not in seen:
            seen.add((r[0], r[1]))
            uniq.append(r)
    body = "Every technology the product runs on, with the version the deployment pins. A version nothing pins is said to be so.\n\n"
    body += table(["Technology", "Version", "Role", "Where the version comes from"], uniq)
    if not d.services and not d.images:
        body += "\nNo deployment is declared, so container versions are not known.\n"
    site.add(here, "Technology stack", 31, body)


def _age_minutes(site: Site, at: int | None) -> float | None:
    when = site.p.evidence.collected_at
    if not at or not when:
        return None
    try:
        ref = dt.datetime.strptime(when, "%Y-%m-%d %H:%M UTC").replace(tzinfo=dt.UTC).timestamp()
    except ValueError:
        return None
    return (ref - at) / 60


def _target(site: Site, key: str, *words: str) -> str:
    if key in site.cfg.nfr:
        return esc(site.cfg.nfr[key])
    hits = [f"{esc(v)} ({esc(k)})" for k, v in sorted(site.cfg.sla.items()) if any(w in k.lower() for w in words)]
    return "; ".join(hits) or "—"


def nfr_page(site: Site) -> None:
    p, e, here = site.p, site.p.evidence, "architecture/nfr.md"
    runs = _runs(site)
    status = e.status or []
    bronze = [h for h in status if h.get("layer") == "bronze"]
    recon = e.reconcile or []
    fails = sum(1 for f in runs.facts if not f.get("ok"))
    checks = e.check or []
    masked = site._masked()
    pii = sum(1 for t in p.tables for c in t.columns if c.pii_candidate)
    biggest = max(((f.get("rows") or 0, t) for t, fs in runs.per_table("bronze").items() for f in fs[-1:]), default=(0, ""))
    mt = _maintenance(site)
    rows = [
        ("Performance", _target(site, "performance", "run", "performance"), runs.summary() + " (wall time of a run)"),
        ("Availability", _target(site, "availability", "availability"), "not measured: no uptime probe in the evidence"),
        ("Reliability", _target(site, "reliability", "reliab", "failure"), f"{fails} failed of {len(runs.facts)} recorded loads and builds" if runs.facts else "no run recorded"),
        ("Freshness", _target(site, "freshness", "fresh"), f"{sum(1 for h in bronze if h.get('state') == 'healthy')} of {len(bronze)} bronze tables healthy at collection" if bronze else "no status collected"),
        ("Correctness", _target(site, "correctness", "correct", "reconcil"), f"{sum(1 for r in recon if r.get('verdict') == 'green')} of {len(recon)} tables reconciled green" if recon else "no reconciliation collected"),
        ("Scalability", _target(site, "scalability", "scal", "volume"), f"largest last bronze load {biggest[0]:,} rows ({code(biggest[1])}); a full load above {p.settings.get('full_refresh_max_rows', '—')} rows is flagged for a watermark (`full-refresh-max-rows`)" if biggest[1] else "—"),
        ("Security", _target(site, "security", "secur"), f"{len(masked)} column(s) masked; {pii} personal-data candidate(s) found"),
        ("Maintainability", _target(site, "maintainability", "maintain", "quality"), f"{sum(1 for x in checks if x.get('passed'))} of {len(checks)} `lakehouse check` metrics met" if checks else "no check collected"),
        ("Observability", _target(site, "observability", "monitor", "observ"), f"{len({(h.get('table'), h.get('layer')) for h in status})} table-layers with a health state" if status else "no status collected"),
        ("Cost", _target(site, "cost", "cost"), "not measured"),
        ("Recoverability", _target(site, "recoverability", "rpo", "rto", "recover"), f"time travel {mt['expire_snapshots']} (Iceberg snapshots)" if mt.get("expire_snapshots") else "Iceberg snapshots until the maintenance job expires them"),
    ]
    body = site.evidence_note()
    body += ("Quality characteristics (ISO/IEC 25010) with their target and what the evidence measures. Targets come "
             "from `[nfr]` or a matching `[sla]` entry in `lakehouse-docs.toml`; a dash means nobody set one.\n\n")
    body += table(["Characteristic", "Target", "Measured"], rows)
    body += "\n## Freshness and reconciliation per bronze table\n\n"
    late = p.settings.get("late_after_minutes")
    body += f"Age is the time from the last successful load to the evidence collection; a table is *late* after `late-after-minutes`{f' ({late})' if late else ' (default 120)'}.\n\n"
    trows = []
    for t in sorted(p.tables, key=lambda x: x.qualified):
        h = site.health(t.qualified, "bronze") or {}
        age = _age_minutes(site, h.get("last_success_at"))
        r = site.recon(t.qualified) or {}
        trows.append((site.link(here, site.source_page(t), t.qualified), f"{age:.0f} min" if age is not None else "—",
                      site.status_badge(h.get("state")), site.status_badge(r.get("verdict")),
                      {True: "detected", False: "missed", None: "—"}[r.get("control_fired")]))
    body += table(["Table", "Age at collection", "Health", "Reconciliation", "Planted control"], trows)
    body += "\n## Targets\n\n" + manual("nfr-targets", "_Targets nobody has set yet: availability window, cost ceiling, RPO / RTO._")
    site.add(here, "Non-functional requirements", 32, body)


def capacity_page(site: Site) -> None:
    p, here = site.p, "architecture/capacity.md"
    per = _runs(site).per_table("bronze")
    rows = []
    for t in sorted(p.tables, key=lambda x: x.qualified):
        fs = [f for f in per.get(t.qualified, []) if f.get("ok") and f.get("rows") is not None]
        last = fs[-1]["rows"] if fs else None
        if t.mode == "full":
            growth = [b["rows"] - a["rows"] for a, b in itertools.pairwise(fs)]
            g = f"{statistics.median(growth):+,.0f} rows per run" if growth else "—"
            rows.append((site.link(here, site.source_page(t), t.qualified), t.mode, f"{last:,}" if last is not None else "—", "table size", g, len(fs)))
        else:
            g = f"{statistics.median([f['rows'] for f in fs]):,.0f} rows appended per run" if fs else "—"
            rows.append((site.link(here, site.source_page(t), t.qualified), t.mode, f"{last:,}" if last is not None else "—", "rows appended", g, len(fs)))
    body = site.evidence_note()
    body += ("Row counts and growth from the recorded runs. A full load reports the table's size, so growth is the "
             "change between runs; an incremental load reports the rows it appended, which is the growth itself.\n\n")
    body += table(["Table", "Mode", "Last run rows", "Counted as", "Growth (median)", "Runs"], rows)
    body += "\n## Compute and storage\n\n" + manual("capacity-compute", "_Trino workers and memory, object-storage size per layer, expected growth for the next year._")
    site.add(here, "Capacity", 33, body)


# ══ Operations ═════════════════════════════════════════════════════════════════════════════════


def monitoring_page(site: Site) -> None:
    p, here = site.p, "operations/monitoring.md"
    status = p.evidence.status or []
    states = Counter(h.get("state") for h in status)
    body = site.evidence_note()
    body += "What is watched, when it counts as a problem and where it is reported.\n\n"
    body += table(["Signal", "Threshold", "Reported by"], [
        ("Load and build outcome per table and layer", "any failed run", "`lakehouse status`; the `health` asset after every run"),
        ("Freshness", "no successful load within `late-after-minutes` (default 120)", "health state `late`"),
        ("Reconciliation", "any divergence, or a planted control missed", "health state `failing` / `unverified`"),
        ("Data tests", "a failing test of severity `error`; a `warn` test is reported only", "dbt in the run; health state `failing`"),
        ("Source schema", "a breaking change", "health state `schema_pending` and a proposal branch"),
        ("Dashboards", "a chart over a table that is not healthy", "`lakehouse dashboards status`; the certification in Superset"),
    ])
    body += "\n## Where alerts go\n\n"
    body += ("A change of health state is posted to the webhook whose URL the variable named by `alert-webhook-env` holds; "
             "metrics go to the OpenTelemetry endpoint `otlp-endpoint` when it is set.\n\n")
    body += manual("monitoring-recipients", "_Who receives each alert, on which channel, and the on-call hours._")
    if states:
        body += "\n## Now\n\n" + table(["State", "Table-layers"], sorted(states.items()))
    site.add(here, "Monitoring", 83, body)


@dataclass
class Pipeline:
    slug: str
    name: str
    job: str
    schedule: str
    does: str
    idempotency: str
    runs: Runs
    reports: bool          # the job records run reports (`lakehouse run-report`)


def pipelines(site: Site) -> list[Pipeline]:
    p, runs = site.p, _runs(site)
    full = sum(1 for t in p.tables if t.mode == "full")
    inc = len(p.tables) - full
    return [
        Pipeline("bronze", "Load and build", "bronze", str(p.settings.get("bronze_schedule") or "—"),
                 f"sync source changes, load {len(p.tables)} bronze tables, reconcile, `dbt build` (silver, snapshots, gold), health",
                 "; ".join(x for x in (
                     f"{_n(full, 'full-load table')} replaced, so a rerun gives the same copy" if full else "",
                     f"{_n(inc, 'incremental table')} appended from the watermark; silver keeps the latest row per key, so a rerun changes no silver row" if inc else "",
                 ) if x),
                 runs, True),
        Pipeline("maintenance", "Iceberg maintenance", "bronze_maintenance_job", str(p.settings.get("maintenance_schedule") or "—"),
                 "compact files, expire snapshots and remove orphan files of every bronze table",
                 "every step is safe to repeat", Runs([]), False),
    ]


_RECOVERY = [
    ("late", "check Dagster for a stuck or failed run; `ekos-lakehouse lakehouse doctor`"),
    ("failing", "read the cause in `lakehouse status`; failing silver tests link to the source change or data finding"),
    ("unverified", "rerun `lakehouse reconcile --table …`; do not trust the table until green"),
    ("schema_pending", "review the branch `ekos/change/<table>/<id>`; merging is the approval"),
    ("diverged (reconciliation)", "check the watermark; `lakehouse reload --table …` if it missed updates"),
]


def runbook_pages(site: Site) -> None:
    s = site.p.settings
    retry = _retry(site)
    index = f"{RUNBOOKS}/index.md"
    rows = []
    for pl in pipelines(site):
        here = f"{RUNBOOKS}/{pl.slug}.md"
        if pl.runs.facts:
            measured = pl.runs.summary()
        elif pl.reports:
            measured = "no run recorded in the evidence (run `lakehouse_docs collect` after a run)"
        else:
            measured = "not measured: this job writes no run report"
        body = site.evidence_note()
        body += table(["", ""], [
            ("Dagster job", code(pl.job)), ("Schedule", code(pl.schedule)), ("What it does", pl.does),
            ("Expected run time", measured), ("Freshness target", _target(site, "freshness", "fresh")),
            ("Retry policy", retry), ("Idempotency", pl.idempotency)])
        if pl.slug == "bronze":
            body += "\n## Recovery, by health state\n\n" + table(["State", "First action"], _RECOVERY)
            failed = [f for f in pl.runs.facts if not f.get("ok")]
            if failed:
                body += "\n## Recorded failures\n\n" + table(["Run", "Table", "Layer", "Message"], [
                    (code(f.get("run_id")), code(f.get("table")), f.get("layer"), esc(f.get("message") or "")) for f in failed[-10:]])
        body += "\n## Alert recipients\n\n" + manual(f"runbook-{pl.slug}-recipients", "_Who is paged when this pipeline fails, and the escalation path._")
        site.add(here, f"Runbook — {pl.name}", 81, body)
        rows.append((site.link(index, here, pl.name), code(pl.job), code(pl.schedule), measured))
    body = "One runbook per pipeline. Everyday commands and what to do per health state are below.\n\n"
    body += table(["Pipeline", "Dagster job", "Schedule", "Run time"], rows)
    body += "\n## Everyday commands\n\n```bash\n" + "\n".join([
        "ekos-lakehouse lakehouse doctor            # which services answer",
        "ekos-lakehouse lakehouse status            # health per table and layer",
        "ekos-lakehouse lakehouse runs              # every recorded run",
        "ekos-lakehouse lakehouse reconcile         # V1–V3 with a planted control",
        "ekos-lakehouse lakehouse check --lint      # lineage, coverage, drift, lint",
        "ekos-lakehouse lakehouse sync              # apply safe source changes, propose the rest",
        "ekos-lakehouse lakehouse proposals         # what waits for a merge",
        "ekos-lakehouse lakehouse reload --table <schema.table>   # full reload on the next run",
    ]) + "\n```\n"
    body += f"\nSchedules: bronze {code(s.get('bronze_schedule'))}, maintenance {code(s.get('maintenance_schedule'))}.\n"
    body += "\n## Contacts and escalation\n\n" + manual("runbook-contacts", "_On-call rotation, escalation path, source-system DBA contact._")
    body += "\n## Known issues\n\n" + manual("runbook-known-issues", "_Recurring incidents and their fixes._")
    site.add(index, "Runbooks", 80, body)
    site.add("operations/runbook.md", "Runbook (moved)", 81,
             "The runbook is now one page per pipeline: see " + site.link("operations/runbook.md", index, "Runbooks") + ".\n")


def backup_page(site: Site) -> None:
    here, mt = "operations/backup-recovery.md", _maintenance(site)
    keep = mt.get("expire_snapshots")
    body = ("Every bronze, silver and gold table is an Iceberg table: each load or build is a snapshot, and earlier snapshots "
            "stay readable until the maintenance job expires them" + (f" (after {keep})" if keep else "") + ". That is the "
            "recovery mechanism the pipeline has; a copy elsewhere is not part of it. Each bronze run report records the "
            "snapshot it wrote.\n\n")
    body += "## Restore\n\n```sql\n" + "\n".join([
        "-- The snapshots of a table",
        'SELECT snapshot_id, committed_at, operation FROM iceberg.<schema>."<table>$snapshots" ORDER BY committed_at;',
        "-- Read a table as it was",
        "SELECT * FROM iceberg.<schema>.<table> FOR VERSION AS OF <snapshot_id>;",
        "SELECT * FROM iceberg.<schema>.<table> FOR TIMESTAMP AS OF TIMESTAMP '2026-01-31 00:00:00 UTC';",
        "-- Put a table back to a snapshot",
        "ALTER TABLE iceberg.<schema>.<table> EXECUTE rollback_to_snapshot(<snapshot_id>);",
    ]) + "\n```\n\n"
    body += ("Bronze can also be rebuilt from the source: `ekos-lakehouse lakehouse reload --table <schema.table>` reloads "
             "it in full on the next run, and silver and gold are rebuilt from bronze by `dbt build`. The pipeline code is "
             "in Git.\n\n")
    body += "## RTO, RPO and disaster recovery\n\n" + manual("backup-dr", "_Recovery time and point objectives, backups of the object storage and catalog database, the DR scenarios and their tests._")
    site.add(here, "Backup and recovery", 84, body)


def _workflows(root: Path) -> list[tuple[str, str, str, str]]:
    out = []
    gh = root / ".github" / "workflows"
    for f in sorted(gh.glob("*.y*ml")) if gh.exists() else []:
        try:
            doc = yaml.safe_load(f.read_text(encoding="utf-8")) or {}
        except yaml.YAMLError:
            continue
        on = doc.get("on", doc.get(True, {}))
        triggers = ", ".join(on if isinstance(on, list) else list(on) if isinstance(on, dict) else [str(on)])
        out.append(("GitHub Actions", str(f.relative_to(root)), str(doc.get("name", f.stem)), f"{triggers}; jobs: {', '.join(doc.get('jobs') or {})}"))
    for name, kind in (("azure-pipelines.yml", "Azure Pipelines"), (".gitlab-ci.yml", "GitLab CI"), ("Jenkinsfile", "Jenkins")):
        if (root / name).exists():
            out.append((kind, name, name, "—"))
    return out


def cicd_page(site: Site) -> None:
    here = "operations/ci-cd.md"
    flows = _workflows(site.p.root)
    body = ("How a change reaches production. ekos-lakehouse commits generated code to the pipeline repository: safe "
            "source changes directly, breaking ones on a branch `ekos/change/<table>/<id>` whose merge is the approval; a "
            "gold mart arrives the same way. The orchestrator runs what the main branch holds.\n\n")
    body += "## Workflows in the pipeline repository\n\n"
    body += table(["System", "File", "Name", "Triggers and jobs"], [(k, code(f), esc(n), esc(t)) for k, f, n, t in flows]) if flows else "_None found: no workflow file in the pipeline repository._\n"
    body += "\n## Promotion\n\n" + manual("cicd-promotion", "_How code moves from development to test to production, and who approves each step._")
    site.add(here, "CI/CD", 85, body)


def build(site: Site) -> None:
    d = deployment(site)
    systems_page(site)
    flow_page(site)
    patterns_page(site)
    lifecycle_page(site)
    consumers_page(site)
    context_page(site)
    containers_page(site, d)
    components_page(site)
    deployment_page(site, d)
    security_page(site, d)
    stack_page(site, d)
    nfr_page(site)
    capacity_page(site)
    monitoring_page(site)
    runbook_pages(site)
    backup_page(site)
    cicd_page(site)
