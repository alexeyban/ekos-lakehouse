#!/usr/bin/env python3
"""EKOS RFC 0284: run a Talend project's jobs on Linux, in Docker, and bring back the tables they
wrote. The VM runner (`run.sh` + `vm-run.ps1`) stays for a job that needs Windows.

    run.py <project-root> <plan.json> <run-dir> [--rebuild] [--payload <dir>]
    run.py --catalog <project-root> <plan.json> <catalog.json>

`--catalog` only sets up the databases from the plan's SQL and writes every relation's columns,
for `lakehouse talend gen-inputs --catalog`; no job runs.

The jobs are built by `build.py` (or taken from `--payload`). They are third-party code: each job
runs in `eclipse-temurin:17-jdk` inside the network namespace of a throwaway `postgres:16`
container, on a Docker network with no route out. So the job's `localhost:5432` is that database,
and nothing else is reachable. Each job container has a read-only root, every capability dropped,
memory, process and time limits; the payload is mounted read-only and one work directory
read-write. Everything the run creates is removed at the end, on failure too.

<run-dir> receives the layout `talend verify` reads (the same as a VM run):

    plan.json                 the plan
    payload/                  the jobs and libraries that ran (build.py)
    inputs/…, inputs-r2/…     each input as run 1 (and run 2) read it
    out/manifest.json         settings, images, every job's exit and errors
    out/origins.json          where each jar came from
    out/dumps/<step>/<schema>.<table>.csv   every table after each step
    out/logs/…                each job's output, each SQL script's errors

Every value the project does not state is a sandbox setting, written into the manifest. A path
the jobs name in Windows form (`C:/PROJET/…`) is relative on Linux: its input is placed at that
text under the job's working directory, and the manifest records the path the job saw.
"""

import json
import os
import secrets
import signal
import shutil
import subprocess
import tempfile
import sys
import time
from datetime import datetime
from pathlib import Path
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build as builder  # noqa: E402

PG_IMAGE = "postgres:16"
JOB_TIMEOUT = 900
WORK = "/work"


def run(args, **kw):
    """A command, its output captured; never through a shell."""
    return subprocess.run(args, capture_output=True, text=True, **kw)


def must(args, **kw):
    r = run(args, **kw)
    if r.returncode != 0:
        raise SystemExit(f"{' '.join(args[:4])}…: {r.stderr.strip()[:400]}")
    return r


def databases_of(plan):
    """`databases` (several), or the one `database` with the plan's `sql` and `schemas`."""
    if plan.get("databases"):
        return plan["databases"]
    if "database" not in plan:
        # Jobs that read and write files only (EKOS RFC 0286: Packt's Chapter 5).
        return []
    return [{"name": plan["database"], "sql": plan.get("sql", []), "schemas": plan.get("schemas", []), "dump": True}]


class Sandbox:
    def __init__(self, run_id):
        self.id = run_id
        self.net = f"ekos-talend-{run_id}"
        self.pg = f"ekos-talend-{run_id}-pg"

    def start(self):
        must(["docker", "network", "create", "--internal", self.net])
        # Trust authentication: the network has no route out and the jobs bring their own
        # passwords (a context row, a context file), which the sandbox does not need to know.
        must([
            "docker", "run", "-d", "--name", self.pg, "--network", self.net,
            "-e", "POSTGRES_USER=postgres", "-e", "POSTGRES_HOST_AUTH_METHOD=trust",
            "--tmpfs", "/var/lib/postgresql/data", PG_IMAGE,
        ])
        for _ in range(90):
            if run(["docker", "exec", self.pg, "pg_isready", "-U", "postgres"]).returncode == 0:
                break
            time.sleep(1)
        time.sleep(2)

    def psql(self, db, sql):
        return run(["docker", "exec", "-i", self.pg, "psql", "-U", "postgres", "-d", db, "-X", "-q"], input=sql)

    def stop(self):
        run(["docker", "rm", "-f", self.pg])
        run(["docker", "network", "rm", self.net])


def dump(sb, db, schemas, dest: Path):
    """Every table and view of the plan's schemas as PostgreSQL CSV with a header (as the VM's
    `\\copy`): a view the jobs read is a source the translation reads too."""
    dest.mkdir(parents=True, exist_ok=True)
    listed = ", ".join("'" + s.replace("'", "''") + "'" for s in schemas)
    q = (
        "select table_schema || '|' || table_name from information_schema.tables "
        f"where table_schema in ({listed}) and table_type in ('BASE TABLE', 'VIEW') order by 1"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", "postgres", "-d", db, "-X", "-At", "-c", q])
    for line in r.stdout.splitlines():
        if "|" not in line:
            continue
        s, t = line.split("|", 1)
        sql = f'COPY (SELECT * FROM "{s}"."{t}") TO STDOUT WITH (FORMAT csv, HEADER true)'
        out = run(["docker", "exec", sb.pg, "psql", "-U", "postgres", "-d", db, "-X", "-c", sql])
        if out.returncode == 0:
            (dest / f"{s}.{t}.csv").write_text(out.stdout, "utf-8")


def place(to: str, run_day: str, work: Path, mounts: list):
    """Where an input goes on the host, and the path the job sees. A Windows path (`C:/x`) is
    relative on Linux: it is placed at that text under the working directory."""
    to = to.replace("{run_day}", run_day).replace("\\", "/")
    if to.startswith("/"):
        host = work / "abs" / to.lstrip("/")
        mounts.append((str(host), to))
        return host, to
    return work / to, f"{WORK}/{to}"


def copy_input(src: Path, dest: Path, replace: bool):
    dest.mkdir(parents=True, exist_ok=True)
    if src.is_dir():
        if replace:
            for f in dest.iterdir():
                if f.is_file():
                    f.unlink()
        shutil.copytree(src, dest, dirs_exist_ok=True)
    else:
        shutil.copy2(src, dest / src.name)


def run_inputs(root: Path, plan, rundir: Path):
    """Run 1's inputs as the project has them; each later run's with the plan's edits (as run.sh)."""
    first = rundir / "inputs"
    for i in plan.get("inputs", []):
        src, dst = root / i["from"], first / i["from"]
        dst.parent.mkdir(parents=True, exist_ok=True)
        (shutil.copytree if src.is_dir() else shutil.copy2)(src, dst)
    dirs = [first]
    for k, spec in enumerate(plan.get("runs", [])[1:], start=2):
        dest = rundir / f"inputs-r{k}"
        shutil.copytree(first, dest)
        for e in spec.get("edits", []):
            f = dest / e["file"]
            text = f.read_bytes().decode("utf-8")
            if "replace" in e:
                old, new = e["replace"]
                if text.count(old) != 1:
                    raise SystemExit(f"edit {e}: `{old}` is not in {e['file']} exactly once")
                text = text.replace(old, new)
            if "append" in e:
                nl = "\r\n" if "\r\n" in text else ("\r" if "\r" in text and "\n" not in text else "\n")
                text = text + ("" if text.endswith(("\n", "\r")) else nl) + e["append"] + nl
            f.write_bytes(text.encode("utf-8"))
        dirs.append(dest)
    return dirs


def job_class(plan, jar: Path, job: str) -> str:
    return f"{plan['package']}.{jar.stem}.{job}"


def run_job(sb, plan, payload: Path, work: Path, mounts, jar: Path, job: str, logs: Path, step: str, tz: str):
    jvm = ["-Xms256m", "-Xmx1024m", "-Dfile.encoding=UTF-8", f"-Duser.timezone={tz}"]
    if plan.get("jvm_locale"):
        lang, country = plan["jvm_locale"].split("_")
        jvm += [f"-Duser.language={lang}", f"-Duser.country={country}"]
    params = []
    for k, v in sorted(plan.get("context_params", {}).items()):
        params += ["--context_param", f"{k}={v}"]
    name = f"{sb.pg}-{step}".replace("_", "-").lower()[:60] + secrets.token_hex(2)
    args = [
        "docker", "run", "--rm", "--name", name, "--network", f"container:{sb.pg}",
        "--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges",
        "--memory", "2g", "--pids-limit", "512", "--tmpfs", "/tmp:exec",
        "--user", f"{os.getuid()}:{os.getgid()}", "-e", "HOME=/tmp", "-e", f"TZ={tz}",
        "-v", f"{payload}:/payload:ro", "-v", f"{work}:{WORK}", "-w", WORK,
    ]
    for host, inside in mounts:
        args += ["-v", f"{host}:{inside}"]
    # The job first, then its libraries, then the jobs it may call (tRunJob runs them in this JVM).
    args += [builder.JDK_IMAGE, "java", *jvm, "-cp", f"/payload/jobs/{jar.name}:/payload/lib/*:/payload/jobs/*",
             job_class(plan, jar, job), f"--context={plan.get('context', 'Default')}", *params]
    started = time.time()
    closing = plan.get("closing_sleep", {}).get(job)
    ended = None
    with tempfile.TemporaryFile("w+") as fo, tempfile.TemporaryFile("w+") as fe:
        p = subprocess.Popen(args, stdout=fo, stderr=fe, text=True)
        limit = plan.get("job_timeout", JOB_TIMEOUT)
        try:
            if closing:
                try:
                    p.wait(timeout=closing["after_seconds"])
                except subprocess.TimeoutExpired:
                    ended = in_closing_sleep(name, closing["component"])
                    if ended:
                        run(["docker", "rm", "-f", name])
                        p.wait()
            if ended is None:
                p.wait(timeout=max(1, limit - (time.time() - started)))
            code, timed_out = (0 if ended else p.returncode), False
        except subprocess.TimeoutExpired:
            run(["docker", "rm", "-f", name])
            p.wait()
            code, timed_out = None, True
        fo.seek(0)
        fe.seek(0)
        out, err = fo.read(), fe.read()
    (logs / f"{step}.out").write_text(out, "utf-8")
    (logs / f"{step}.err").write_text(err, "utf-8")
    # As vm-run.ps1's `-match 'Exception|Error'`, which ignores case.
    exception = [line for line in err.splitlines() if "exception" in line.lower() or "error" in line.lower()][:3]
    return {
        "class": job_class(plan, jar, job), "exit": code, "timed_out": timed_out,
        **({"ended": ended} if ended else {}),
        "seconds": round(time.time() - started, 1), "exception": exception,
    }


def in_closing_sleep(container: str, component: str):
    """Whether the job's main thread sleeps inside `component` (its post-job pacing a daemon's
    loop, `closing_sleep` in the plan): read from the JVM's own thread dump, never assumed."""
    r = run(["docker", "exec", "--user", f"{os.getuid()}:{os.getgid()}", container, "jcmd", "1", "Thread.print"])
    main = r.stdout.split('"main"', 1)[1].split("\n\n", 1)[0] if '"main"' in r.stdout else ""
    frames = [line.strip() for line in main.splitlines() if line.strip().startswith("at ")]
    if len(frames) >= 2 and frames[0].startswith("at java.lang.Thread.sleep") and f".{component}Process(" in frames[1]:
        return f"stopped in its closing sleep: the main thread sleeps in {component} ({frames[1][3:]})"
    return None


def children(plan, parent: str, res, out: str, run_name: str):
    """The jobs `parent` runs in its own JVM (tRunJob; the plan's `calls`, as `talend plan-verify`
    proposes them), each with its parent's result, or failed when the parent's log has a Talend
    `Java Exception` line whose job field names it (`date|pid|root|father|PROJECT|JOB|…`)."""
    out_lines = out.splitlines()
    rows = []
    for child in plan.get("calls", {}).get(parent, []):
        errors = [line for line in out_lines if "|Java Exception|" in line and line.split("|")[5:6] == [child]]
        ok = res.get("exit") == 0 and not errors
        rows.append({
            "run": run_name, "job": child, "ran": True, "within": parent,
            "exit": 0 if ok else 1, "exception": errors[:3],
        })
    return rows


PROBE_PG_TYPES = {
    "String": "text",
    "Integer": "bigint",
    "Number": "double precision",
    "BigNumber": "numeric",
    "Date": "timestamp",
    "Timestamp": "timestamp",
    "Boolean": "boolean",
}


def load_probes(sb, db, plan, job, run_day, work: Path):
    """EKOS RFC 0286: each probe of `job` — the delimited file a component of it wrote — into
    `probes.<name>` of `db`, typed as the plan says (Talend writes a null as an empty field)."""
    loaded = []
    for probe in [p for p in plan.get("probes", []) if p["job"] == job]:
        name = probe["name"]
        cols = ", ".join(f'"{f["name"]}" {PROBE_PG_TYPES.get(f["type"], "text")}' for f in probe["fields"])
        sb.psql(db, f'CREATE SCHEMA IF NOT EXISTS probes; DROP TABLE IF EXISTS probes."{name}"; CREATE TABLE probes."{name}" ({cols});')
        host, _seen = place(probe["file"], run_day, work, [])
        if not host.is_file():
            loaded.append({"probe": name, "loaded": False, "why": f"the job wrote no file {probe['file']}"})
            continue
        if len(probe["separator"]) != 1:
            loaded.append({"probe": name, "loaded": False, "why": "a separator of more than one character"})
            continue
        inside = f"/tmp/ekos-probe-{name}.csv"
        must(["docker", "cp", str(host), f"{sb.pg}:{inside}"])
        sep = probe["separator"].replace("'", "''")
        header = "true" if probe.get("header") else "false"
        r = sb.psql(db, f"COPY probes.\"{name}\" FROM '{inside}' WITH (FORMAT csv, DELIMITER '{sep}', HEADER {header}, QUOTE E'\\x01');")
        errors = [line for line in r.stderr.splitlines() if "ERROR" in line]
        loaded.append({"probe": name, "loaded": not errors, **({"why": errors[0][:300]} if errors else {})})
    return loaded


def image_id(image):
    r = run(["docker", "image", "inspect", image, "--format", "{{.Id}}"])
    return r.stdout.strip()


def setup_databases(sb, plan, sql_root: Path, manifest):
    """Each database created, its setup SQL run in order, every error kept."""
    for d in databases_of(plan):
        must(["docker", "exec", sb.pg, "createdb", "-U", "postgres", d["name"]])
        for f in d.get("sql", []):
            r = sb.psql(d["name"], (sql_root / f).read_text("utf-8", "replace"))
            errors = [line for line in r.stderr.splitlines() if "ERROR" in line]
            manifest["sql"].append({"database": d["name"], "file": f, "exit": r.returncode, "errors": errors[:5]})


def drop_constraints(sb, db):
    """Every key, check and foreign key dropped and every NOT NULL relaxed (RFC 0282's plan option,
    for Talend in RFC 0284): a generated trap (a null, a duplicate key) then reaches the job's
    output instead of rolling its batch back. Each one dropped is listed in the manifest."""
    q = (
        "SELECT n.nspname || '.' || c.relname || ' ' || con.conname FROM pg_constraint con "
        "JOIN pg_class c ON c.oid = con.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace "
        "WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') ORDER BY con.contype DESC"
    )
    dropped, sql = [], []
    r = run(["docker", "exec", sb.pg, "psql", "-U", "postgres", "-d", db, "-X", "-At", "-c", q])
    for line in r.stdout.splitlines():
        table, name = line.split(" ", 1)
        schema, rel = table.split(".", 1)
        sql.append(f'ALTER TABLE "{schema}"."{rel}" DROP CONSTRAINT IF EXISTS "{name}" CASCADE;')
        dropped.append(line)
    q = (
        "SELECT c.table_schema || '.' || c.table_name || ' ' || c.column_name FROM information_schema.columns c "
        "JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name "
        "WHERE c.is_nullable = 'NO' AND t.table_type = 'BASE TABLE' "
        "AND c.table_schema NOT IN ('pg_catalog', 'information_schema')"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", "postgres", "-d", db, "-X", "-At", "-c", q])
    for line in r.stdout.splitlines():
        table, col = line.split(" ", 1)
        schema, rel = table.split(".", 1)
        sql.append(f'ALTER TABLE "{schema}"."{rel}" ALTER COLUMN "{col}" DROP NOT NULL;')
        dropped.append(f"{line} NOT NULL")
    sb.psql(db, "\n".join(sql) + "\n")
    return dropped


def load_tables(sb, plan, root: Path, manifest):
    """Each database's `load` directory: `<schema>.<table>.csv` (PostgreSQL CSV with a header)
    copied into its table; a file the table refuses is recorded with the error."""
    for d in databases_of(plan):
        if not d.get("load"):
            continue
        for csv in sorted((root / d["load"]).glob("*.csv")):
            schema, table = csv.stem.split(".", 1)
            header = csv.read_text("utf-8").split("\n", 1)[0]
            cols = ", ".join('"' + c.strip('"').replace('"', '""') + '"' for c in header.split(","))
            sql = f'\\copy "{schema}"."{table}" ({cols}) FROM pstdin WITH (FORMAT csv, HEADER true)'
            r = run(["docker", "exec", "-i", sb.pg, "psql", "-U", "postgres", "-d", d["name"], "-X", "-q", "-c", sql],
                    input=csv.read_text("utf-8"))
            rows = max(0, csv.read_text("utf-8").count("\n") - 1)
            manifest.setdefault("load", []).append({
                "database": d["name"], "table": f"{schema}.{table}", "rows": rows if r.returncode == 0 else 0,
                "error": r.stderr.strip()[:300] or None,
            })


def relations(sb, db, schemas):
    """Every table and view of the schemas with its columns' types, `<schema>.<name>` lower case."""
    listed = ", ".join("'" + s.replace("'", "''") + "'" for s in schemas)
    q = (
        "select lower(table_schema || '.' || table_name) || '|' || column_name || '|' || "
        "format_type(a.atttypid, a.atttypmod) from information_schema.columns c "
        "join pg_attribute a on a.attrelid = (quote_ident(c.table_schema) || '.' || quote_ident(c.table_name))::regclass "
        "and a.attname = c.column_name "
        f"where c.table_schema in ({listed}) order by c.table_schema, c.table_name, c.ordinal_position"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", "postgres", "-d", db, "-X", "-At", "-c", q])
    out = {}
    for line in r.stdout.splitlines():
        parts = line.split("|")
        if len(parts) == 3:
            out.setdefault(parts[0], []).append([parts[1], parts[2]])
    return out


def catalog_only(root: Path, plan_path: Path, dest: Path):
    """`--catalog`: the databases set up from the plan's SQL, every relation's columns written for
    `lakehouse talend gen-inputs --catalog`; no job runs."""
    plan = json.loads(plan_path.read_text("utf-8"))
    sb = Sandbox(secrets.token_hex(4))
    manifest = {"sql": []}
    out = {}
    try:
        sb.start()
        builder.copy_project_files(root, plan, rundir_tmp := Path(tempfile.mkdtemp()), plan_path.parent)
        try:
            setup_databases(sb, plan, rundir_tmp, manifest)
        finally:
            shutil.rmtree(rundir_tmp)
        for d in databases_of(plan):
            out[d["name"]] = relations(sb, d["name"], d.get("schemas", ["public"]))
    finally:
        sb.stop()
    dest.write_text(json.dumps({"databases": out, "sql": manifest["sql"]}, indent=1) + "\n", "utf-8")
    bad = [s for s in manifest["sql"] if s["errors"]]
    print(f"{sum(len(v) for v in out.values())} relations → {dest}; {len(bad)} SQL files with errors")
    for b in bad:
        print(f"  {b['database']} {b['file']}: {b['errors'][0][:200]}")


def stop_on_term(_signum, _frame):
    """A stopped runner still removes its containers: SIGTERM ends main through its `finally`."""
    raise SystemExit("stopped")


def main():
    signal.signal(signal.SIGTERM, stop_on_term)
    argv = sys.argv[1:]
    if len(argv) == 4 and argv[0] == "--catalog":
        catalog_only(*(Path(a).resolve() for a in argv[1:4]))
        return
    payload_arg = None
    if "--payload" in argv:
        i = argv.index("--payload")
        payload_arg = Path(argv[i + 1]).resolve()
        del argv[i:i + 2]
    rebuild = "--rebuild" in argv
    args = [a for a in argv if not a.startswith("--")]
    if len(args) != 3:
        raise SystemExit("usage: run.py <project-root> <plan.json> <run-dir> [--rebuild] [--payload <dir>]")
    root, plan_path, rundir = (Path(a).resolve() for a in args)
    if rundir.exists():
        raise SystemExit(f"{rundir} exists: give a new directory")
    plan = json.loads(plan_path.read_text("utf-8"))
    out = rundir / "out"
    logs, dumps = out / "logs", out / "dumps"
    logs.mkdir(parents=True)
    dumps.mkdir()
    shutil.copy2(plan_path, rundir / "plan.json")
    payload = rundir / "payload"
    if payload_arg:
        shutil.copytree(payload_arg, payload)
    else:
        builder.build(root, plan, payload, rebuild)
        builder.copy_project_files(root, plan, payload / "project", plan_path.parent)
    shutil.copy2(payload / "origins.json", out / "origins.json")
    build_report = json.loads((payload / "build.json").read_text("utf-8"))
    input_dirs = run_inputs(root, plan, rundir)
    tz = plan.get("timezone", "UTC")
    now = datetime.now(ZoneInfo(tz))
    run_day = now.strftime("%Y%m%d")
    work = rundir / "work"
    work.mkdir()
    manifest = {
        "project": plan["project"],
        "started": now.isoformat(timespec="seconds"),
        "run_day": run_day,
        "runner": "linux-docker",
        "path_style": "posix",
        "java": {"image": builder.JDK_IMAGE, "id": image_id(builder.JDK_IMAGE)},
        "postgres": {"image": PG_IMAGE, "id": image_id(PG_IMAGE)},
        "build": build_report,
        "sandbox_settings": {
            "context_rows": plan.get("context_rows"),
            "context_params": plan.get("context_params"),
            "jvm_locale": plan.get("jvm_locale"),
            "timezone": tz,
            "network": "internal (no route out); each job shares the database container's network namespace",
            "inputs": [],
            "jars": "origins.json",
        },
        "sql": [],
        "jobs": [],
        "runs": [],
    }
    sb = Sandbox(secrets.token_hex(4))
    dbs = databases_of(plan)
    dumped = [d for d in dbs if d.get("dump", True)]

    def dump_all(step):
        for d in dumped:
            dump(sb, d["name"], d.get("schemas", ["public"]), dumps / step)
        if step == "r1_00_setup":
            # The column types of what the jobs start from, for `talend verify`'s landing.
            types = {}
            for d in dumped:
                types.update(relations(sb, d["name"], d.get("schemas", ["public"])))
            (dumps / step).mkdir(parents=True, exist_ok=True)
            (dumps / step / "catalog.json").write_text(json.dumps(types, indent=1) + "\n", "utf-8")

    try:
        sb.start()
        setup_databases(sb, plan, payload / "project", manifest)
        for d in dbs:
            if d.get("drop_constraints"):
                manifest.setdefault("constraints_dropped", {})[d["name"]] = drop_constraints(sb, d["name"])
        load_tables(sb, plan, root, manifest)
        rows = plan.get("context_rows")
        if rows:
            for k, v in rows["set"].items():
                sql = f"update {rows['table']} set \"value\" = '{v}' where \"key\" = '{k}';"
                r = sb.psql(dbs[0]["name"], sql)
                if r.returncode != 0 or "ERROR" in r.stderr:
                    raise SystemExit(f"context row {k}: {r.stderr.strip()[:300]}")
        mounts = []
        placed = []
        for i in plan.get("inputs", []):
            host, seen = place(i["to"], run_day, work, mounts)
            placed.append(host)
            manifest["sandbox_settings"]["inputs"].append({"from": i["from"], "to": seen, "why": i.get("why")})
        # A directory mounted from the work tree must exist before Docker binds it.
        for host, _inside in mounts:
            Path(host).mkdir(parents=True, exist_ok=True)
        dump_all("r1_00_setup")
        runs = plan.get("runs") or [{"name": "r1"}]
        for k, spec in enumerate(runs, start=1):
            for i, host in zip(plan.get("inputs", []), placed):
                copy_input(input_dirs[k - 1] / i["from"], host, replace=k > 1)
            manifest["runs"].append({"name": f"r{k}", "edits": spec.get("edits")})
            for n, job in enumerate(plan["jobs"], start=1):
                step = f"r{k}_{n:02d}_{job}"
                jar = next(iter(sorted((payload / "jobs").glob(f"{job.lower()}_*.jar"))), None)
                if jar is None:
                    why = next((b.get("why") for b in build_report["jobs"] if b["job"] == job), "no built jar")
                    manifest["jobs"].append({"run": f"r{k}", "job": job, "ran": False, "reason": why})
                    continue
                res = run_job(sb, plan, payload, work, mounts, jar, job, logs, step, tz)
                manifest["jobs"].append({"run": f"r{k}", "job": job, "ran": True, **res})
                manifest["jobs"] += children(plan, job, res, (logs / f"{step}.out").read_text("utf-8"), f"r{k}")
                print(f"{step}: exit {res['exit']} in {res['seconds']}s")
                if plan.get("probes"):
                    # Every step's dump holds every probe loaded so far: `verify` reads a run's last.
                    probe_db = dbs[0]["name"] if dbs else "postgres"
                    for res_p in load_probes(sb, probe_db, plan, job, run_day, work):
                        manifest.setdefault("probes_loaded", []).append({"run": f"r{k}", **res_p})
                    dump(sb, probe_db, ["probes"], dumps / step)
                dump_all(step)
    finally:
        sb.stop()
        manifest["finished"] = datetime.now(ZoneInfo(tz)).isoformat(timespec="seconds")
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", "utf-8")
    bad = [j for j in manifest["jobs"] if j.get("ran") and j.get("exit") != 0]
    print(f"{len(manifest['jobs'])} job runs, {len(bad)} with a non-zero exit; results in {out}")


if __name__ == "__main__":
    main()
