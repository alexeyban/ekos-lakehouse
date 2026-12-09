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
(PostgreSQL CSV, e.g. from `lakehouse pentaho gen-inputs`); with `gen-inputs --create`,
`tables/<database>/` and its `create.sql`, which the plan runs as `{"data_file": …, "database": …}`.

EKOS RFC 0288: a connection's `engine` is `postgres` or `mysql`. A MySQL one runs against a throwaway
MySQL (settings in the manifest) with Connector/J fetched once, checked by SHA-256 and mounted
read-only into PDI. <run-dir> receives:

    plan.json                  the plan
    inputs/<from>/…            a copy of each input as the run read it (for `pentaho verify`)
    out/manifest.json          image, versions, settings, every replacement, exits
    out/names.json             a transformation's own name → its path in the package
    out/sources/<run>/…        every source table before the run, and catalog.json (types)
    out/dumps/<run>_final/…    every table after the run (probes in the schema `probes`)
    out/logs/<run>/…           Kettle's logs (-level=Detailed)
    out/probes/<run>/…         each probe's file as Kettle wrote it

A plan's `probes` (EKOS RFC 0286, from `lakehouse pentaho plan-verify --probe`) name steps whose
output rows the run captures: in the staged copy only, a Text file output is added after each,
fed by a new hop (the step is set to copy its rows to every output; a step that distributes rows
over several outputs, or sends them to chosen targets, is not probed). What it writes is loaded
into `probes.<name>` and dumped with the other tables. Each addition is in the manifest.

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
# EKOS RFC 0288 Part B: a MySQL connection runs against a throwaway MySQL. Its settings are the
# sandbox's, written into the manifest: a lenient SQL mode (no ONLY_FULL_GROUP_BY, no strict
# tables, as MySQL 5 ran by default), table names folded to lower case, utf8mb4.
MY_IMAGE = "mysql:8.4"
MY_SQL_MODE = "NO_ENGINE_SUBSTITUTION"
# PDI ships no MySQL driver; Connector/J from Maven Central, pinned by SHA-256 (its SHA-1 is the
# one Maven Central publishes), cached on the host and mounted read-only into PDI's lib.
MY_JDBC = (
    "mysql-connector-j-8.4.0.jar",
    "https://repo1.maven.org/maven2/com/mysql/mysql-connector-j/8.4.0/mysql-connector-j-8.4.0.jar",
    "d77962877d010777cff997015da90ee689f0f4bb76848340e1488f2b83332af5",
)
ENGINES = {
    "postgres": {"type": "POSTGRESQL", "server": "db-postgres", "port": "5432"},
    "mysql": {"type": "MYSQL", "server": "db-mysql", "port": "3306"},
}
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


def sql_text(root: Path, item, plan_dir: Path = Path("."), data_dir=None) -> str:
    """A setup SQL file, from the package (a zip member when named), as `plan_file` beside the
    plan, or as `data_file` in the data directory (`gen-inputs --create`'s create.sql); without
    data when asked."""
    item = item if isinstance(item, dict) else {"file": item}
    if "data_file" in item:
        if data_dir is None:
            return ""
        path = Path(data_dir) / item["data_file"]
    else:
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
            eng = ENGINES.get(conn["engine"])
            if eng is None:
                raise SystemExit(f"connection `{name}`: engine `{conn['engine']}` is not one the sandbox runs ({', '.join(ENGINES)})")
            values = {
                "type": eng["type"],
                "access": "Native",
                "server": eng["server"],
                "port": eng["port"],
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
                rf"\g<1>{eng['port']}\g<2>",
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


PROBE_FORMATS = {
    "Date": "yyyy-MM-dd HH:mm:ss.SSS",
    "Timestamp": "yyyy-MM-dd HH:mm:ss.SSS",
    "Integer": "0",
    "Number": "0.#################",
    "BigNumber": "0.##############################",
}
PROBE_PG_TYPES = {
    "String": "text",
    "Integer": "bigint",
    "Number": "double precision",
    "BigNumber": "numeric",
    "Date": "timestamp",
    "Timestamp": "timestamp",
    "Boolean": "boolean",
    "Binary": "text",
}
STEP = re.compile(r"<step>.*?</step>", re.S)


def probe_step(probe):
    """The Text file output a probe adds: every field as text in a form PostgreSQL reads back."""
    fields = "".join(
        "<field><name>{}</name><type>{}</type><format>{}</format><currency/><decimal>.</decimal>"
        "<group/><nullif/><trim_type>none</trim_type><length>-1</length><precision>-1</precision></field>".format(
            html.escape(f["name"]), f["type"], html.escape(PROBE_FORMATS.get(f["type"], ""))
        )
        for f in probe["fields"]
    )
    return (
        f"<step><name>ekos_probe_{probe['name']}</name><type>TextFileOutput</type><distribute>Y</distribute>"
        "<copies>1</copies><separator>;</separator><enclosure>&#x22;</enclosure><enclosure_forced>Y</enclosure_forced>"
        "<enclosure_fix_disabled>N</enclosure_fix_disabled><header>Y</header><footer>N</footer><format>UNIX</format>"
        "<compression>None</compression><encoding>UTF-8</encoding><endedLine/><fileNameInField>N</fileNameInField>"
        "<fileNameField/><create_parent_folder>Y</create_parent_folder><file>"
        f"<name>/work/probes/{probe['name']}</name><is_command>N</is_command><servlet_output>N</servlet_output>"
        "<do_not_open_new_file_init>N</do_not_open_new_file_init><extention>csv</extention><append>N</append>"
        "<split>N</split><haspartno>N</haspartno><add_date>N</add_date><add_time>N</add_time>"
        "<SpecifyFormat>N</SpecifyFormat><date_time_format/><add_to_result_filenames>N</add_to_result_filenames>"
        "<pad>N</pad><fast_dump>N</fast_dump><splitevery>0</splitevery></file>"
        f"<fields>{fields}</fields><cluster_schema/><remotesteps><input></input><output></output></remotesteps>"
        "<GUI><xloc>0</xloc><yloc>0</yloc><draw>Y</draw></GUI></step>"
    )


def add_probe(text: str, probe):
    """`text` (a .ktr) with the probe's output step and hop added, or why it cannot be."""
    step = probe["step"]
    blocks = [b for b in STEP.findall(text) if html.unescape((re.search(r"<name>(.*?)</name>", b) or [None, ""])[1]) == step]
    if len(blocks) != 1:
        return text, f"no single step `{step}`"
    block = blocks[0]
    if re.search(r"<send_true_to>[^<]|<send_false_to>[^<]|<type>SwitchCase</type>", block):
        return text, "the step sends rows to chosen targets"
    # An error hop carries only the rows the step rejects: not an output rows are distributed over.
    error_targets = {
        html.unescape((re.search(r"<target_step>(.*?)</target_step>", e) or [None, ""])[1])
        for e in re.findall(r"<error>(.*?)</error>", text, re.S)
        if html.unescape((re.search(r"<source_step>(.*?)</source_step>", e) or [None, ""])[1]) == step
    }
    outputs = [
        h for h in re.findall(r"<hop>(.*?)</hop>", text, re.S)
        if html.unescape((re.search(r"<from>(.*?)</from>", h) or [None, ""])[1]) == step
        and "<enabled>N</enabled>" not in h
        and html.unescape((re.search(r"<to>(.*?)</to>", h) or [None, ""])[1]) not in error_targets
    ]
    distributes = "<distribute>N</distribute>" not in block
    if distributes and len(outputs) > 1:
        return text, "the step distributes its rows over several outputs"
    copied = re.sub(r"<distribute>Y</distribute>", "<distribute>N</distribute>", block, count=1)
    text = text.replace(block, copied, 1)
    hop = f"<hop><from>{html.escape(step)}</from><to>ekos_probe_{probe['name']}</to><enabled>Y</enabled></hop>"
    if "<order>" in text:
        text = text.replace("<order>", "<order>" + hop, 1)
    else:
        text = text.replace("</transformation>", f"<order>{hop}</order></transformation>", 1)
    text = text.replace("</transformation>", probe_step(probe) + "</transformation>", 1)
    return text, None


def add_probes(dest: Path, plan):
    """Every probe of the plan added to its transformation in the staged copy."""
    added = []
    for probe in plan.get("probes", []):
        f = dest / probe["transformation"]
        if not f.is_file():
            added.append({**probe, "added": False, "why": "no such transformation"})
            continue
        text, why = add_probe(f.read_text("utf-8", "replace"), probe)
        if why is None:
            f.write_text(text, "utf-8")
        added.append({"transformation": probe["transformation"], "step": probe["step"], "name": probe["name"], "added": why is None, **({"why": why} if why else {})})
    return added


def load_probes(sb, db, plan, folder: Path, run_name, out: Path):
    """Each probe's file into `probes.<name>`, typed as the plan says; a copy kept in out/probes."""
    loaded = []
    sb.psql(db, "CREATE SCHEMA IF NOT EXISTS probes;\n")
    keep = out / "probes" / run_name
    keep.mkdir(parents=True, exist_ok=True)
    for probe in plan.get("probes", []):
        name = probe["name"]
        csv = folder / f"{name}.csv"
        cols = ", ".join(f'"{f["name"]}" {PROBE_PG_TYPES.get(f["type"], "text")}' for f in probe["fields"])
        sb.psql(db, f'DROP TABLE IF EXISTS probes."{name}"; CREATE TABLE probes."{name}" ({cols});\n')
        if not csv.is_file():
            loaded.append({"probe": name, "run": run_name, "loaded": False, "why": "the run wrote no file"})
            continue
        shutil.copy(csv, keep / csv.name)
        inside = f"/tmp/ekos-probe-{name}.csv"
        must(["docker", "cp", str(csv), f"{sb.pg}:{inside}"])
        r = sb.psql(db, f"COPY probes.\"{name}\" FROM '{inside}' WITH (FORMAT csv, HEADER true, DELIMITER ';', QUOTE '\"');\n")
        errors = [line for line in r.stderr.splitlines() if line.startswith("ERROR")]
        loaded.append({"probe": name, "run": run_name, "loaded": not errors, **({"why": errors[0][:300]} if errors else {})})
    return loaded


def names_of(pkg: Path):
    """Each transformation's own name (what Kettle's log says) → its path in the package."""
    out = {}
    for f in sorted(pkg.rglob("*.ktr")):
        m = re.search(r"<info>\s*<name>(.*?)</name>", f.read_text("utf-8", "replace"), re.S)
        if m:
            out[m.group(1)] = str(f.relative_to(pkg))
    return out


class Sandbox:
    """The throwaway databases of one run: PostgreSQL always (it holds probes), MySQL when a
    connection of the plan is MySQL. `engines` maps each database to its engine."""

    def __init__(self, image, run_id):
        self.image = image
        self.id = run_id
        self.net = f"ekos-pdi-{run_id}"
        self.pg = f"ekos-pdi-{run_id}-pg"
        self.my = f"ekos-pdi-{run_id}-my"
        self.user = "ekos"
        self.password = secrets.token_hex(16)
        self.engines = {}
        self.has_mysql = False

    def start(self, databases, engines=None):
        """`databases` are PostgreSQL's unless `engines` names another engine for one."""
        self.engines = {db: (engines or {}).get(db, "postgres") for db in databases}
        must(["docker", "network", "create", "--internal", self.net])
        must([
            "docker", "run", "-d", "--name", self.pg, "--network", self.net,
            "--network-alias", "db-postgres", "-e", f"POSTGRES_USER={self.user}",
            "-e", f"POSTGRES_PASSWORD={self.password}", "-e", "POSTGRES_DB=ekos", PG_IMAGE,
        ])
        mysql_dbs = sorted({d for d, e in self.engines.items() if e == "mysql"})
        if mysql_dbs:
            self.has_mysql = True
            must([
                "docker", "run", "-d", "--name", self.my, "--network", self.net,
                "--network-alias", "db-mysql", "-e", f"MYSQL_ROOT_PASSWORD={self.password}", MY_IMAGE,
                f"--sql-mode={MY_SQL_MODE}", "--lower-case-table-names=1",
                "--character-set-server=utf8mb4", "--collation-server=utf8mb4_0900_ai_ci",
                "--mysql-native-password=ON",
            ])
        for _ in range(90):
            if run(["docker", "exec", self.pg, "pg_isready", "-U", self.user, "-d", "ekos"]).returncode == 0:
                break
            time.sleep(1)
        time.sleep(2)
        for db in sorted(d for d, e in self.engines.items() if e == "postgres" and d != "ekos"):
            must(["docker", "exec", self.pg, "createdb", "-U", self.user, db])
        if mysql_dbs:
            # The image's init runs a server without networking first: ready means TCP answers.
            for _ in range(180):
                if self._mysql_root("SELECT 1").returncode == 0:
                    break
                time.sleep(1)
            else:
                raise SystemExit("the sandbox MySQL did not start")
            sql = [
                f"CREATE USER '{self.user}'@'%' IDENTIFIED WITH mysql_native_password BY '{self.password}';",
                f"GRANT ALL ON *.* TO '{self.user}'@'%';",
            ]
            sql += [f"CREATE DATABASE `{db}`;" for db in mysql_dbs]
            r = self._mysql_root("\n".join(sql))
            if r.returncode != 0:
                raise SystemExit(f"the sandbox MySQL refused its setup: {r.stderr.strip()[:300]}")

    def _mysql_root(self, sql, db=None, extra=()):
        args = ["docker", "exec", "-i", "-e", f"MYSQL_PWD={self.password}", self.my, "mysql",
                "-h127.0.0.1", "-uroot", "--default-character-set=utf8mb4", *extra]
        if db:
            args.append(db)
        return run(args, input=sql)

    def engine(self, db):
        return self.engines.get(db, "postgres")

    def psql(self, db, sql):
        """Setup SQL in `db`'s own engine (the name is kept from when it was PostgreSQL only)."""
        if self.engine(db) == "mysql":
            r = self._mysql_root(sql, db, ("--force",))
            # psql's convention, which the manifest counts: errors start with ERROR.
            return r
        return run(
            ["docker", "exec", "-i", self.pg, "psql", "-U", self.user, "-d", db, "-q", "-v", "ON_ERROR_STOP=0"],
            input=sql,
        )

    def my_rows(self, db, sql):
        """A query's rows as tab-separated text lines, raw (no escaping), no header."""
        r = self._mysql_root(sql, db, ("-N", "-B", "--raw"))
        return [line for line in r.stdout.splitlines()]

    def stop(self):
        run(["docker", "rm", "-f", self.pg])
        if self.has_mysql:
            run(["docker", "rm", "-f", self.my])
        run(["docker", "network", "rm", self.net])


def my_jdbc_jar():
    """Connector/J from the host's cache, fetched once and checked against its SHA-256."""
    import hashlib
    import os
    import urllib.request

    name, url, want = MY_JDBC
    cache = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "ekos" / "jdbc"
    cache.mkdir(parents=True, exist_ok=True)
    jar = cache / name
    if not jar.is_file():
        tmp = jar.with_suffix(".part")
        with urllib.request.urlopen(url, timeout=120) as r:  # noqa: S310 — a pinned https URL
            tmp.write_bytes(r.read())
        tmp.rename(jar)
    got = hashlib.sha256(jar.read_bytes()).hexdigest()
    if got != want:
        raise SystemExit(f"{jar}: SHA-256 {got}, not {want}; remove it to fetch again")
    return jar


def columns_of(sb, db, schema, table):
    if sb.engine(db) == "mysql":
        q = (
            "SELECT column_name, column_type FROM information_schema.columns "
            f"WHERE table_schema = '{db}' AND table_name = '{table}' ORDER BY ordinal_position"
        )
        return [tuple(line.split("\t", 1)) for line in sb.my_rows(db, q) if "\t" in line]
    return pg_columns_of(sb, db, schema, table)


def parse_pg_csv(text):
    """PostgreSQL CSV as `write_pg_csv` writes it: a quoted field is a value (`""` escapes a
    quote), an empty unquoted field is null. Returns (header, rows)."""
    rows, row, i, n = [], [], 0, len(text)
    field, quoted, started = [], False, False
    while i < n:
        c = text[i]
        if quoted:
            if c == '"':
                if i + 1 < n and text[i + 1] == '"':
                    field.append('"')
                    i += 1
                else:
                    quoted = False
            else:
                field.append(c)
        elif c == '"':
            quoted, started = True, True
        elif c == ",":
            row.append("".join(field) if started or field else None)
            field, started = [], False
        elif c == "\n":
            row.append("".join(field) if started or field else None)
            rows.append(row)
            row, field, started = [], [], False
        elif c != "\r":
            field.append(c)
        i += 1
    if field or started or row:
        row.append("".join(field) if started or field else None)
        rows.append(row)
    if not rows:
        return [], []
    return [h or "" for h in rows[0]], rows[1:]


def my_literal(v):
    if v is None:
        return "NULL"
    return "'" + v.replace("\\", "\\\\").replace("'", "\\'") + "'"


def my_load_table(sb, db, csv: Path):
    """One CSV into a MySQL table, one INSERT per row: a row MySQL refuses is counted."""
    schema, table = csv.stem.split(".", 1)
    cols = dict(columns_of(sb, db, db, table))
    name = f"{db}.{table}"
    if not cols:
        return {"table": name, "loaded": 0, "refused": 0, "why": "no such table in the sandbox database"}
    header, rows = parse_pg_csv(csv.read_text("utf-8"))
    lower = {c.lower() for c in cols}
    unknown = [h for h in header if h.lower() not in lower]
    if unknown:
        return {"table": name, "loaded": 0, "refused": 0, "why": f"columns the table lacks: {unknown}"}
    target = ", ".join(f"`{h}`" for h in header)
    stmts = [f"INSERT INTO `{table}` ({target}) VALUES ({', '.join(my_literal(v) for v in r)});" for r in rows]
    r = sb._mysql_root("\n".join(stmts) + "\n", db, ("--force",))
    refused = sum(1 for line in r.stderr.splitlines() if line.startswith("ERROR"))
    return {"table": name, "loaded": len(rows) - refused, "refused": refused}


def load_table(sb, db, csv: Path):
    if sb.engine(db) == "mysql":
        return my_load_table(sb, db, csv)
    return pg_load_table(sb, db, csv)


def pg_columns_of(sb, db, schema, table):
    q = (
        "SELECT a.attname, format_type(a.atttypid, a.atttypmod) FROM pg_attribute a "
        "JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace "
        f"WHERE n.nspname = '{schema}' AND c.relname = '{table}' AND a.attnum > 0 AND NOT a.attisdropped "
        "ORDER BY a.attnum"
    )
    r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-At", "-F", "\t", "-c", q])
    return [tuple(line.split("\t", 1)) for line in r.stdout.splitlines() if "\t" in line]


def pg_load_table(sb, db, csv: Path):
    """One `<schema>.<table>.csv` into its table, row by row with casts: a row the table refuses
    (a value its type cannot hold) is counted, never loaded half."""
    schema, table = csv.stem.split(".", 1)
    cols = dict(pg_columns_of(sb, db, schema, table))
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
    if sb.engine(db) == "mysql":
        return my_drop_constraints(sb, db)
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


def my_drop_constraints(sb, db):
    """MySQL: foreign keys and unique keys dropped, NOT NULL relaxed (primary keys stay: MySQL
    cannot drop one under an auto-increment column). Each change listed."""
    dropped, sql = [], []
    q = (
        "SELECT table_name, constraint_name, constraint_type FROM information_schema.table_constraints "
        f"WHERE table_schema = '{db}' AND constraint_type IN ('FOREIGN KEY', 'UNIQUE') ORDER BY constraint_type DESC"
    )
    for line in sb.my_rows(db, q):
        table, name, kind = line.split("\t")
        verb = "FOREIGN KEY" if kind == "FOREIGN KEY" else "INDEX"
        sql.append(f"ALTER TABLE `{table}` DROP {verb} `{name}`;")
        dropped.append(f"{db}.{table} {name}")
    q = (
        "SELECT c.table_name, c.column_name, c.column_type FROM information_schema.columns c "
        f"WHERE c.table_schema = '{db}' AND c.is_nullable = 'NO' AND c.column_key <> 'PRI'"
    )
    for line in sb.my_rows(db, q):
        table, col, ctype = line.split("\t")
        sql.append(f"ALTER TABLE `{table}` MODIFY `{col}` {ctype} NULL;")
        dropped.append(f"{db}.{table} {col} NOT NULL")
    if sql:
        sb.psql(db, "\n".join(sql) + "\n")
    return dropped


def user_tables(sb, db):
    if sb.engine(db) == "mysql":
        q = (
            "SELECT CONCAT(table_schema, '.', table_name) FROM information_schema.tables "
            f"WHERE table_schema = '{db}' AND table_type = 'BASE TABLE' ORDER BY 1"
        )
        return [t for t in sb.my_rows(db, q) if t]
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
    if sb.engine(db) == "mysql":
        for t in tables:
            schema, table = t.split(".", 1)
            cols = columns_of(sb, db, schema, table)
            if not cols:
                continue
            # Every value as MySQL prints it as text, in JSON so that a null stays a null.
            sel = ", ".join(f"CAST(`{c}` AS CHAR)" for c, _ in cols)
            lines = sb.my_rows(db, f"SELECT JSON_ARRAY({sel}) FROM `{table}`")
            out = [",".join('"' + c.replace('"', '""') + '"' for c, _ in cols)]
            for line in lines:
                vals = json.loads(line)
                out.append(",".join("" if v is None else '"' + str(v).replace('"', '""') + '"' for v in vals))
            (dest / f"{t.lower()}.csv").write_text("\n".join(out) + "\n", "utf-8")
            types[t.lower()] = cols
        if catalog:
            prior = json.loads((dest / "catalog.json").read_text("utf-8")) if (dest / "catalog.json").is_file() else {}
            prior.update(types)
            (dest / "catalog.json").write_text(json.dumps(prior, indent=2) + "\n", "utf-8")
        return
    for t in tables:
        schema, table = t.split(".", 1)
        sql = f'COPY (SELECT * FROM "{schema}"."{table}") TO STDOUT WITH (FORMAT csv, HEADER true, FORCE_QUOTE *)'
        r = run(["docker", "exec", sb.pg, "psql", "-U", sb.user, "-d", db, "-c", sql])
        if r.returncode == 0:
            (dest / f"{t.lower()}.csv").write_text(r.stdout, "utf-8")
            types[t.lower()] = columns_of(sb, db, schema, table)
    if catalog:
        prior = json.loads((dest / "catalog.json").read_text("utf-8")) if (dest / "catalog.json").is_file() else {}
        prior.update(types)
        (dest / "catalog.json").write_text(json.dumps(prior, indent=2) + "\n", "utf-8")


def error_handled(pkg: Path):
    """Per transformation name, the steps with an enabled error hop: rows they reject are counted
    as their errors (E=) and routed on, which is not a failed run (EKOS RFC 0286)."""
    out = {}
    for f in sorted(pkg.rglob("*.ktr")):
        text = f.read_text("utf-8", "replace")
        m = re.search(r"<info>\s*<name>(.*?)</name>", text, re.S)
        if not m:
            continue
        steps = set()
        for e in re.findall(r"<error>(.*?)</error>", text, re.S):
            src = re.search(r"<source_step>(.*?)</source_step>", e)
            if src and "<is_enabled>N</is_enabled>" not in e:
                steps.add(html.unescape(src.group(1)))
        out[html.unescape(m.group(1))] = steps
    return out


def ran(log: str, names, handled=None):
    """Per transformation the log dispatched: whether it ran to its end, and its first errors. A
    step's error count does not fail the run when the step routes its errors (`handled`)."""
    handled = handled or {}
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
        counts = re.search(r"^(.*?)\.\d+ - Finished processing \(I=\d+, O=\d+, R=\d+, W=\d+, U=\d+, E=(\d+)\)", body)
        if counts and int(counts.group(2)) > 0 and counts.group(1) not in handled.get(current, set()):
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


def run_entries(sb, image, plan, run_name, mounts, out: Path, names, handled=None):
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
        for j in ran(log, names, handled):
            j["run"] = run_name
            jobs.append(j)
    return entries, jobs


def image_labels(image):
    r = run(["docker", "image", "inspect", image, "--format", "{{json .Config.Labels}}"])
    labels = json.loads(r.stdout or "{}") or {}
    return {"image": image, "version": labels.get("org.ekos.pdi.version"), "sha256": labels.get("org.ekos.pdi.sha256")}


def plan_databases(plan):
    """Every database the plan's connections name → its engine (PostgreSQL or MySQL)."""
    out = {}
    for name, c in plan["connections"].items():
        if c["engine"] not in ENGINES:
            raise SystemExit(f"connection `{name}`: engine `{c['engine']}` is not one the sandbox runs ({', '.join(ENGINES)})")
        if out.get(c["database"], c["engine"]) != c["engine"]:
            raise SystemExit(f"database `{c['database']}` is named by connections of two engines")
        out[c["database"]] = c["engine"]
    return out


def sql_targets(item, databases):
    """The databases a setup SQL item runs in: its `database`, or every one of the plan's."""
    if isinstance(item, dict) and "database" in item:
        if item["database"] not in databases:
            raise SystemExit(f"setup SQL names database `{item['database']}`, which no connection of the plan uses")
        return [item["database"]]
    return sorted(databases)


def catalog_only(root: Path, plan_path: Path, dest: Path):
    plan = json.loads(plan_path.read_text("utf-8"))
    sb = Sandbox(plan.get("image", IMAGE_DEFAULT), secrets.token_hex(4))
    types = {}
    try:
        engines = plan_databases(plan)
        sb.start(list(engines), engines)
        for item in plan.get("sql", []):
            for db in sql_targets(item, engines):
                sb.psql(db, sql_text(root, item, plan_path.parent))
        for db in sorted(engines):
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
    probes_added = add_probes(pkg, plan)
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
    if probes_added:
        manifest["probes_added"] = probes_added
        manifest["probes_loaded"] = []
    try:
        engines = plan_databases(plan)
        pg_dbs = sorted(d for d, e in engines.items() if e == "postgres")
        # Probes are loaded into a PostgreSQL database (the sandbox's own when the plan names none).
        probe_db = pg_dbs[0] if pg_dbs else "ekos"
        if plan.get("probes") and not pg_dbs:
            engines["ekos"] = "postgres"
        databases = sorted(engines)
        sb.start(databases, engines)
        if sb.has_mysql:
            jar = my_jdbc_jar()
            manifest["sandbox_settings"]["mysql"] = {
                "image": MY_IMAGE, "sql_mode": MY_SQL_MODE, "lower_case_table_names": 1,
                "charset": "utf8mb4", "jdbc": {"jar": MY_JDBC[0], "sha256": MY_JDBC[2]},
            }
        for item in plan.get("sql", []):
            for db in sql_targets(item, engines):
                r = sb.psql(db, sql_text(root, item, plan_path.parent, data))
                errors = [line for line in r.stderr.splitlines() if line.startswith("ERROR")]
                manifest["sql"].append({"file": item if isinstance(item, str) else item.get("file", item.get("plan_file", item.get("data_file"))), "database": db, "errors": len(errors), "first_errors": errors[:3]})
        for db in databases:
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
            if sb.has_mysql:
                mounts.append((str(jar), f"/opt/data-integration/lib/{MY_JDBC[0]}", "ro"))
            probe_dir = scratch / "ekos-probes"
            if plan.get("probes"):
                probe_dir.mkdir(parents=True, exist_ok=True)
                probe_dir.chmod(0o777)
                mounts.append((str(probe_dir), "/work/probes", "rw"))
            for i in plan.get("inputs", []):
                dest = scratch / i["from"]
                shutil.copytree(inputs_dir / i["from"], dest, dirs_exist_ok=True)
                mounts.append((str(dest), i["to"], "rw"))
            entries, jobs = run_entries(sb, image, plan, name, mounts, out, names, error_handled(pkg))
            manifest["entries"] += [{**e, "run": name} for e in entries]
            manifest["jobs"] += jobs
            if plan.get("probes"):
                manifest["probes_loaded"] += load_probes(sb, probe_db, plan, probe_dir, name, out)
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
