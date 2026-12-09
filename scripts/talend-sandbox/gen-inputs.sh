#!/usr/bin/env bash
# EKOS RFC 0281: a project root for run.sh / run.py whose input files are generated from the jobs'
# IR. RFC 0284: with `--catalog <run.py --catalog output> --create-in <db>`, also the rows of the
# database tables the jobs read, and the DDL of the relations no setup script defines.
#
#   gen-inputs.sh <project-root> <plan.json> <out-root> [gen-inputs options…]
#
# Every entry of <project-root> is linked into <out-root> except the plan's inputs, which
# `lakehouse talend gen-inputs` writes again (files a job's component reads) or copies (the rest).
# <out-root>/plan.json is the plan with run 1 only (run 2's edits name lines of the original files)
# and `"data": "generated"`, which `lakehouse talend verify` reports. Run it from the workspace that
# observes the Talend project; the binary is EKOS_LAKEHOUSE_BIN (default: ekos-lakehouse on PATH).
set -euo pipefail

root_arg="${1:-}"
plan_arg="${2:-}"
out_arg="${3:-}"
if [[ -z "$root_arg" || -z "$plan_arg" || -z "$out_arg" ]]; then
  echo "usage: gen-inputs.sh <project-root> <plan.json> <out-root> [gen-inputs options…]" >&2
  exit 2
fi
shift 3
if [[ -e "$out_arg" ]]; then
  echo "$out_arg exists: give a new directory" >&2
  exit 2
fi
root="$(cd "$root_arg" && pwd)"
plan="$(cd "$(dirname "$plan_arg")" && pwd)/$(basename "$plan_arg")"
mkdir -p "$out_arg"
out="$(cd "$out_arg" && pwd)"
bin="${EKOS_LAKEHOUSE_BIN:-ekos-lakehouse}"
like="$(mktemp -d)"
cleanup() {
  rm -r -- "$like"
}
trap cleanup EXIT

project="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["project"])' "$plan")"
python3 - "$plan" "$root" "$out" "$like" <<'PY'
import json, os, sys, pathlib
plan, root, out, like = json.load(open(sys.argv[1])), *map(pathlib.Path, sys.argv[2:5])
inputs = {pathlib.Path(i["from"]).parts[0] for i in plan.get("inputs", [])}
for entry in sorted(root.iterdir()):
    if entry.name in inputs:
        os.symlink(entry, like / entry.name)
    else:
        os.symlink(entry, out / entry.name)
one = dict(plan)
one["runs"] = plan.get("runs", [{"name": "r1"}])[:1]
one["data"] = "generated"
one["data_why"] = "inputs written by `lakehouse talend gen-inputs` from the jobs' IR (EKOS RFC 0281); run 1 only"
(out / "plan.json").write_text(json.dumps(one, indent=2) + "\n")
PY
"$bin" lakehouse talend gen-inputs "$project" --like "$like" --out "$out" "$@"
# Database sources (`--catalog`, EKOS RFC 0284): each database the generator wrote tables for
# creates the relations no script defines (create.sql) and loads the rows (`load`).
python3 - "$out" "$(dirname "$plan")" <<'PY2'
import json, shutil, sys, pathlib
out = pathlib.Path(sys.argv[1])
plan = json.loads((out / "plan.json").read_text())
tables = out / "tables"
plan_dir = pathlib.Path(sys.argv[2])
for d in plan.get("databases", []):
    # A file beside the original plan (`@plan/…`) is copied beside this one.
    for i, f in enumerate(d.get("sql", [])):
        if f.startswith("@plan/"):
            (out / "ekos-plan").mkdir(exist_ok=True)
            shutil.copy2(plan_dir / f[len("@plan/"):], out / "ekos-plan" / f[len("@plan/"):])
            d["sql"][i] = "ekos-plan/" + f[len("@plan/"):]
    here = tables / d["name"]
    if not here.is_dir():
        continue
    if (here / "create.sql").is_file():
        # Before the database's own scripts, which may seed the relations it creates.
        d["sql"] = [f"tables/{d['name']}/create.sql"] + d.get("sql", [])
    d["load"] = f"tables/{d['name']}"
(out / "plan.json").write_text(json.dumps(plan, indent=2) + "\n")
PY2
echo "project root: $out (plan: $out/plan.json); next: run.sh $out $out/plan.json <run-dir>"
