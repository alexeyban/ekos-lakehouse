#!/usr/bin/env python3
"""EKOS RFC 0282: run a Pentaho package's transformations in the Docker sandbox and bring back what
they wrote.

    run.py <package-root> <plan.json> <data-dir> <run-dir>
    run.py --catalog <package-root> <plan.json> <catalog.json>

`--catalog` only starts the throwaway databases, runs the plan's setup SQL and writes every table's
column types, for `lakehouse pentaho gen-inputs --catalog` (no transformation runs).

The package is third-party code. It runs in the PDI image (docker/verify/build.sh) on a Docker
network with no route out, read-only root, every capability dropped, memory and process limits,
and a wall-clock limit per entry. Its database connections are pointed at throwaway databases in
a staged copy of the package; the original files are never written. Everything the run creates
(containers, network) is removed at the end, on failure too.

<data-dir> holds what the plan loads: each input's `from` directory, and `tables/<schema>.<table>.csv`
(PostgreSQL CSV, e.g. from `lakehouse pentaho gen-inputs`). <run-dir> receives:

    plan.json                  the plan
    inputs/<from>/…            a copy of each input as the run read it (for `pentaho verify`)
    out/manifest.json          image, versions, settings, every replacement, exits
    out/names.json             a transformation's own name → its path in the package
    out/sources/<run>/…        every source table before the run, and catalog.json (types)
    out/dumps/<run>_final/…    every table after the run
    out/logs/<run>/…           Kettle's logs (-level=Detailed)

Every value the package does not state is a sandbox setting, written into the manifest.
"""

import html
import json
import re
import secrets
import shutil
import subprocess
import sys
import time
import zipfile
from datetime import datetime
from pathlib import Path

IMAGE_DEFAULT = "ekos-pdi:9.4.0.0-343"
PG_IMAGE = "postgres:16"
ENTRY_TIMEOUT = 1800
CONNECTION = re.compile(r"<connection>\s*<name>(.*?)</name>(.*?)</connection>", re.S)


def run(args, **kw):
    """A command, its output captured; never through a shell."""
    return subprocess.run(args, capture_output=True, text=True, **kw)


def must(args, **kw):
    r = run(args, **kw)
    if r.returncode != 0:
        raise SystemExit(f"{' '.join(args[:4])}…: {r.stderr.strip()[:400]}")
    return r


def sql_text(root: Path, item, plan_dir: Path = Path(".")) -> str:
    """A setup SQL file, from the package (a zip member when named) or, as `plan_file`, beside the
    plan; without data when asked."""
    item = item if isinstance(item, dict) else {"file": item}
    path = plan_dir / item["plan_file"] if "plan_file" in item else root / item["file"]
    if "member" in item:
        with zipfile.ZipFile(path) as z:
            text = z.read(item["member"]).decode("utf-8", "replace")
    elif "job_entry" in item:
        # The SQL of a job's SQL entry (TPC-DI's Launcher creates its tables this way).
        job = path.read_text("utf-8", "replace")
        text = ""
        for entry in re.findall(r"<entry>(.*?)</entry>", job, re.S):
            name = re.search(r"<name>(.*?)</name>", entry)
            sql = re.search(r"<sql>(.*?)</sql>", entry, re.S)
            if name and sql and html.unescape(name.group(1)) == item["job_entry"]:
                text = html.unescape(sql.group(1))
        if not text:
            raise SystemExit(f"{item['file']} has no SQL entry `{item['job_entry']}`")
    else:
        text = path.read_text("utf-8", "replace")
    if item.get("data", True):
        return text
    out, skipping = [], False
    for line in text.splitlines():
        if skipping:
            skipping = line != "\\."
            continue
        if line.startswith("COPY ") and line.rstrip().endswith("FROM stdin;"):
            skipping = True
            continue
        out.append(line)
    return "\n".join(out) + "\n"


def stage(root: Path, dest: Path, plan, sandbox):
    """A copy of the package with each named connection pointed at the sandbox."""
    shutil.copytree(root, dest, symlinks=False, ignore=shutil.ignore_patterns(".git"))
    replaced = []
    for f in sorted(dest.rglob("*")):
        if f.suffix not in (".ktr", ".kjb", ".xml") or not f.is_file():
            continue
        text = f.read_text("utf-8", "replace")

        def swap(m):
            name, body = m.group(1), m.group(2)
            conn = plan["connections"].get(name)
            if conn is None:
                return m.group(0)
            values = {
                "type": "POSTGRESQL",
                "access": "Native",
                "server": f"db-{conn['engine']}",
                "port": "5432",
                "database": conn["database"],
                "username": sandbox.user,
                "password": sandbox.password,
            }
            for tag, value in values.items():
                # A connection written empty has `<tag/>`.
                body = re.sub(rf"<{tag}>.*?</{tag}>|<{tag}/>", f"<{tag}>{value}</{tag}>", body, count=1, flags=re.S)
            # An attribute can name the port too (and wins over `<port>`).
            body = re.sub(
                r"(<code>PORT_NUMBER</code>\s*<attribute>).*?(</attribute>)",
                r"\g<1>5432\g<2>",
                body,
                flags=re.S,
            )
            replaced.append({"file": str(f.relative_to(dest)), "connection": name, "set": {k: v for k, v in values.items() if k != "password"}})
            return f"<connection><name>{name}</name>{body}</connection>"

        new = CONNECTION.sub(swap, text)
        if plan.get("unix_paths"):
            # A package written on Windows names files with backslashes, which Linux takes as part
            # of the name: the staged copy uses `/` (`unix_paths`, recorded in the manifest).
            new = re.sub(
                r"<filename>([^<]*)</filename>",
                lambda m: "<filename>" + m.group(1).replace(chr(92), "/") + "</filename>",
                new,
            )
        if new != text:
            f.write_text(new, "utf-8")
    for name in plan["connections"]:
        if not any(r["connection"] == name for r in replaced):
            raise SystemExit(f"the plan maps connection `{name}`, which no file of the package defines")
    defined = set()
    for f in dest.rglob("*"):
        if f.suffix in (".ktr", ".kjb") and f.is_file():
            defined.update(m.group(1) for m in CONNECTION.finditer(f.read_text("utf-8", "replace")))
    return replaced, sorted(defined)


def names_of(pkg: Path):
    """Each transformation's own name (what Kettle's log says) → its path in the package."""
    out = {}
    for f in sorted(pkg.rglob("*.ktr")):
        m = re.search(r"<info>\s*<name>(.*?)</name>", f.read_text("utf-8", "replace"), re.S)
        if m:
            out[m.group(1)] = str(f.relative_to(pkg))
    return out


class Sandbox:
    def __init__(self, image, run_id):
        self.image = image
        self.id = run_id
        self.net = f"ekos-pdi-{run_id}"
        self.pg = f"ekos-pdi-{run_id}-pg"
        self.user = "ekos"
        self.password = secrets.token_hex(16)

    def start(self, databases):
        must(["docker", "network", "create", "--internal", self.net])
        must([
            "docker", "run", "-d", "--name", self.pg, "--network", self.net,
            "--network-alias", "db-postgres", "-e", f"POSTGRES_USER={self.user}",
            "-e", f"POSTGRES_PASSWORD={self.password}", "-e", "POSTGRES_DB=ekos", PG_IMAGE,
        ])
        for _ in range(90):
            if run(["docker", "exec", self.pg, "pg_isready", "-U", self.user, "-d", "ekos"]).returncode == 0:
                break
            time.sleep(1)
        time.sleep(2)
        for db in sorted(set(databases)):
            must(["docker", "exec", self.pg, "createdb", "-U", self.user, db])

    def psql(self, db, sql):
        return run(
            ["docker", "exec", "-i", self.pg, "psql", "-U", self.user, "-d", db, "-q", "-v", "ON_ERROR_STOP=0"],
            input=sql,
        )

    def stop(self):
        run(["docker", "rm", "-f", self.pg])
        run(["docker", "network", "rm", self.net])


def columns_of(sb, db, schema, table):
    q = (
        "SELECT a.attname, format_type(a.atttypid, a.atttypmod) FROM pg_attribute a "
        "JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace "
        f"WHERE n.nspname = '{schema}' AND c.relname = '{table}' AND a.attnum > 0 AND NOT a.attisdropped "
        "ORDER BY a.attnum"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-At", "-F", "\t", "-c", q])
    return [tuple(line.split("\t", 1)) for line in r.stdout.splitlines() if "\t" in line]


def load_table(sb, db, csv: Path):
    """One `<schema>.<table>.csv` into its table, row by row with casts: a row the table refuses
    (a value its type cannot hold) is counted, never loaded half."""
    schema, table = csv.stem.split(".", 1)
    cols = dict(columns_of(sb, db, schema, table))
    if not cols:
        return {"table": f"{schema}.{table}", "loaded": 0, "refused": 0, "why": "no such table in the sandbox database"}
    header = next(iter(csv.read_text("utf-8").splitlines()), "")
    names = [h.strip('"') for h in header.split(",")]
    unknown = [n for n in names if n not in cols]
    if unknown:
        return {"table": f"{schema}.{table}", "loaded": 0, "refused": 0, "why": f"columns the table lacks: {unknown}"}
    inside = f"/tmp/ekos-load-{csv.name}"
    must(["docker", "cp", str(csv), f"{sb.pg}:{inside}"])
    text_cols = ", ".join(f'"{n}" text' for n in names)
    target_cols = ", ".join(f'"{n}"' for n in names)
    casts = ", ".join(f'"{n}"::{cols[n]}' for n in names)
    sql = f"""
CREATE TEMP TABLE ekos_load ({text_cols});
COPY ekos_load FROM '{inside}' WITH (FORMAT csv, HEADER true);
ALTER TABLE ekos_load ADD COLUMN ekos_n serial;
DO $$
DECLARE r record; ok int := 0; bad int := 0;
BEGIN
  FOR r IN SELECT ekos_n FROM ekos_load ORDER BY ekos_n LOOP
    BEGIN
      EXECUTE format('INSERT INTO "{schema}"."{table}" ({target_cols.replace("'", "''")}) SELECT {casts.replace("'", "''")} FROM ekos_load WHERE ekos_n = %s', r.ekos_n);
      ok := ok + 1;
    EXCEPTION WHEN others THEN bad := bad + 1;
    END;
  END LOOP;
  RAISE NOTICE 'ekos-load % %', ok, bad;
END $$;
"""
    r = sb.psql(db, sql)
    m = re.search(r"ekos-load (\d+) (\d+)", r.stderr)
    loaded, refused = (int(m.group(1)), int(m.group(2))) if m else (0, 0)
    return {"table": f"{schema}.{table}", "loaded": loaded, "refused": refused}


def drop_constraints(sb, db):
    """Every key, check and foreign key dropped, every NOT NULL and text length relaxed: a generated
    trap (a null, a duplicate key, a long value) then reaches the transformation's output instead
    of rolling its batch back.
    The constraints are the database's, not the transformation's; each one dropped is listed."""
    q = (
        "SELECT n.nspname || '.' || c.relname || ' ' || con.conname FROM pg_constraint con "
        "JOIN pg_class c ON c.oid = con.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace "
        "WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') ORDER BY con.contype DESC"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-At", "-c", q])
    dropped = []
    sql = []
    for line in r.stdout.splitlines():
        table, name = line.split(" ", 1)
        schema, rel = table.split(".", 1)
        sql.append(f'ALTER TABLE "{schema}"."{rel}" DROP CONSTRAINT IF EXISTS "{name}" CASCADE;')
        dropped.append(line)
    q = (
        "SELECT table_schema || '.' || table_name || ' ' || column_name FROM information_schema.columns "
        "WHERE is_nullable = 'NO' AND table_schema NOT IN ('pg_catalog', 'information_schema')"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-At", "-c", q])
    for line in r.stdout.splitlines():
        table, col = line.split(" ", 1)
        schema, rel = table.split(".", 1)
        sql.append(f'ALTER TABLE "{schema}"."{rel}" ALTER COLUMN "{col}" DROP NOT NULL;')
        dropped.append(f"{line} NOT NULL")
    # A length limit is the database's too (and Iceberg has no fixed-width text): widened.
    q = (
        "SELECT table_schema || '.' || table_name || ' ' || column_name FROM information_schema.columns "
        "WHERE data_type IN ('character', 'character varying') AND character_maximum_length IS NOT NULL "
        "AND table_schema NOT IN ('pg_catalog', 'information_schema')"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-At", "-c", q])
    for line in r.stdout.splitlines():
        table, col = line.split(" ", 1)
        schema, rel = table.split(".", 1)
        sql.append(f'ALTER TABLE "{schema}"."{rel}" ALTER COLUMN "{col}" TYPE text;')
        dropped.append(f"{line} length")
    sb.psql(db, "\n".join(sql) + "\n")
    return dropped


def user_tables(sb, db):
    q = (
        "SELECT table_schema || '.' || table_name FROM information_schema.tables "
        "WHERE table_type = 'BASE TABLE' AND table_schema NOT IN ('pg_catalog', 'information_schema') ORDER BY 1"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-At", "-c", q])
    return [t for t in r.stdout.splitlines() if t]


def dump(sb, db, tables, dest: Path, catalog: bool):
    """Each table as PostgreSQL CSV: every non-null value quoted, a null an unquoted empty field."""
    dest.mkdir(parents=True, exist_ok=True)
    types = {}
    for t in tables:
        schema, table = t.split(".", 1)
        sql = f'COPY (SELECT * FROM "{schema}"."{table}") TO STDOUT WITH (FORMAT csv, HEADER true, FORCE_QUOTE *)'
        r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-c", sql])
        if r.returncode == 0:
            (dest / f"{t.lower()}.csv").write_text(r.stdout, "utf-8")
            types[t.lower()] = columns_of(sb, db, schema, table)
    if catalog:
        (dest / "catalog.json").write_text(json.dumps(types, indent=2) + "\n", "utf-8")


def ran(log: str, names):
    """Per transformation the log dispatched: whether it ran to its end, and its first errors."""
    out, current = {}, None
    for line in log.splitlines():
        body = line[22:] if line[19:22] == " - " else line
        m = re.search(r" - Dispatching started for transformation \[(.*)\]$", body)
        if m:
            current = m.group(1)
            out.setdefault(current, {"exit": 0, "exception": []})
            continue
        if current is None:
            continue
        counts = re.search(r" - Finished processing \(I=\d+, O=\d+, R=\d+, W=\d+, U=\d+, E=(\d+)\)", body)
        if counts and int(counts.group(1)) > 0:
            out[current]["exit"] = 1
        if " - ERROR " in body or "Errors detected!" in body:
            out[current]["exit"] = 1
            if len(out[current]["exception"]) < 3:
                out[current]["exception"].append(body[:400])
    return [{"job": names.get(n, n), "name": n, **v} for n, v in out.items()]


def pdi_command(entry, variables):
    if "job" in entry:
        cmd, path = "./kitchen.sh", entry["job"]
    else:
        cmd, path = "./pan.sh", entry["transformation"]
    args = [cmd, f"-file=/work/pkg/{path}", "-level=Detailed"]
    args += [f"-param:{k}={v}" for k, v in sorted(variables.items())]
    return args


def run_entries(sb, image, plan, run_name, mounts, out: Path, names):
    logs = out / "logs" / run_name
    logs.mkdir(parents=True, exist_ok=True)
    entries, jobs = [], []
    for i, entry in enumerate(plan["entry"], 1):
        args = [
            "docker", "run", "--rm", "--name", f"ekos-pdi-{sb.id}-{run_name}-{i}", "--network", sb.net,
            "--hostname", "pdi", "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
            "--memory", "4g", "--pids-limit", "1024",
            "--tmpfs", "/tmp:exec", "--tmpfs", "/home/pdi:uid=10001", "--tmpfs", "/opt/data-integration/logs:uid=10001",
            "--tmpfs", "/opt/data-integration/system/karaf/caches:uid=10001",
            "--tmpfs", "/opt/data-integration/system/karaf/data:uid=10001",
        ]
        for host, inside, mode in mounts:
            args += ["-v", f"{host}:{inside}:{mode}"]
        args += [image] + pdi_command(entry, plan.get("variables", {}))
        started = time.time()
        try:
            r = run(args, timeout=ENTRY_TIMEOUT)
            code, log = r.returncode, r.stdout + r.stderr
        except subprocess.TimeoutExpired as e:
            run(["docker", "rm", "-f", f"ekos-pdi-{sb.id}-{run_name}-{i}"])
            code, log = 124, (e.stdout or "") + "\n(the entry ran past its time limit)"
            log = log if isinstance(log, str) else log.decode("utf-8", "replace")
        (logs / f"{i:02d}.log").write_text(log, "utf-8")
        entries.append({"entry": entry, "exit": code, "seconds": round(time.time() - started, 1)})
        for j in ran(log, names):
            j["run"] = run_name
            jobs.append(j)
    return entries, jobs


def image_labels(image):
    r = run(["docker", "image", "inspect", image, "--format", "{{json .Config.Labels}}"])
    labels = json.loads(r.stdout or "{}") or {}
    return {"image": image, "version": labels.get("org.ekos.pdi.version"), "sha256": labels.get("org.ekos.pdi.sha256")}


def catalog_only(root: Path, plan_path: Path, dest: Path):
    plan = json.loads(plan_path.read_text("utf-8"))
    sb = Sandbox(plan.get("image", IMAGE_DEFAULT), secrets.token_hex(4))
    types = {}
    try:
        databases = [c["database"] for c in plan["connections"].values() if c["engine"] == "postgres"]
        sb.start(databases)
        for db in sorted(set(databases)):
            for item in plan.get("sql", []):
                sb.psql(db, sql_text(root, item, plan_path.parent))
            for t in user_tables(sb, db):
                schema, table = t.split(".", 1)
                types[t.lower()] = columns_of(sb, db, schema, table)
    finally:
        sb.stop()
    dest.write_text(json.dumps(types, indent=2) + "\n", "utf-8")
    print(f"{len(types)} tables → {dest}")


def main():
    if len(sys.argv) == 5 and sys.argv[1] == "--catalog":
        catalog_only(*(Path(a).resolve() for a in sys.argv[2:5]))
        return
    if len(sys.argv) != 5:
        raise SystemExit("usage: run.py <package-root> <plan.json> <data-dir> <run-dir>")
    root, plan_path, data, rundir = (Path(a).resolve() for a in sys.argv[1:5])
    if rundir.exists():
        raise SystemExit(f"{rundir} exists: give a new directory")
    plan = json.loads(plan_path.read_text("utf-8"))
    image = plan.get("image", IMAGE_DEFAULT)
    out = rundir / "out"
    out.mkdir(parents=True)
    shutil.copy(plan_path, rundir / "plan.json")
    sb = Sandbox(image, secrets.token_hex(4))
    pkg = out / "stage" / "pkg"
    replaced, defined = stage(root, pkg, plan, sb)
    names = names_of(pkg)
    (out / "names.json").write_text(json.dumps(names, indent=2) + "\n", "utf-8")
    kettle = out / "stage" / "kettle"
    kettle.mkdir(parents=True)
    (kettle / "kettle.properties").write_text(
        "".join(f"{k}={v}\n" for k, v in sorted(plan.get("variables", {}).items())), "utf-8"
    )
    manifest = {
        "package": plan["package"],
        "started": datetime.now().astimezone().isoformat(timespec="seconds"),
        "run_day": datetime.now().strftime("%Y%m%d"),
        "pdi": image_labels(image),
        "sandbox_settings": {
            "inputs": [{"from": i["from"], "to": i["to"]} for i in plan.get("inputs", [])],
            "variables": plan.get("variables", {}),
            "connections_replaced": replaced,
            "connections_defined": defined,
            "network": "internal (no route out)",
        },
        "sql": [],
        "load": [],
        "entries": [],
        "jobs": [],
    }
    try:
        databases = [c["database"] for c in plan["connections"].values() if c["engine"] == "postgres"]
        sb.start(databases)
        for db in sorted(set(databases)):
            for item in plan.get("sql", []):
                r = sb.psql(db, sql_text(root, item, plan_path.parent))
                errors = [line for line in r.stderr.splitlines() if line.startswith("ERROR")]
                manifest["sql"].append({"file": item if isinstance(item, str) else item.get("file", item.get("plan_file")), "database": db, "errors": len(errors), "first_errors": errors[:3]})
            if plan.get("drop_constraints"):
                manifest.setdefault("constraints_dropped", {})[db] = drop_constraints(sb, db)
        for run_spec in plan.get("runs", [{"name": "r1"}]):
            name = run_spec["name"]
            inputs_dir = rundir / ("inputs" if name == "r1" else f"inputs-{name}")
            source = data if name == "r1" else Path(run_spec.get("data", data))
            shutil.copytree(source, inputs_dir, dirs_exist_ok=True)
            for spec in plan.get("load", []):
                db = plan["connections"][spec["connection"]]["database"]
                for csv in sorted((inputs_dir / spec["from"]).glob("*.csv")):
                    res = load_table(sb, db, csv)
                    res["run"] = name
                    manifest["load"].append(res)
            for db in sorted(set(databases)):
                tables = [t for t in user_tables(sb, db)]
                listed = {s.lower() for s in plan.get("sources", [])}
                dump(sb, db, [t for t in tables if not listed or t.lower() in listed], out / "sources" / name, True)
            scratch = out / "scratch" / name
            mounts = [(str(pkg), "/work/pkg", "ro"), (str(kettle), "/home/pdi/.kettle", "rw")]
            for i in plan.get("inputs", []):
                dest = scratch / i["from"]
                shutil.copytree(inputs_dir / i["from"], dest, dirs_exist_ok=True)
                mounts.append((str(dest), i["to"], "rw"))
            entries, jobs = run_entries(sb, image, plan, name, mounts, out, names)
            manifest["entries"] += [{**e, "run": name} for e in entries]
            manifest["jobs"] += jobs
            for db in sorted(set(databases)):
                dump(sb, db, user_tables(sb, db), out / "dumps" / f"{name}_final", True)
    finally:
        sb.stop()
        manifest["finished"] = datetime.now().astimezone().isoformat(timespec="seconds")
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", "utf-8")
    bad = [e for e in manifest["entries"] if e["exit"] != 0]
    print(f"{len(manifest['entries'])} entries run, {len(bad)} with a non-zero exit; results in {out}")


if __name__ == "__main__":
    main()
