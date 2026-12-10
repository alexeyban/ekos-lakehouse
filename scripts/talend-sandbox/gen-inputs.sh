#!/usr/bin/env bash
# EKOS RFC 0281: a project root for run.sh / run.py whose input files are generated from the jobs'
# IR. RFC 0284: with `--catalog <run.py --catalog output> --create-in <db>`, also the rows of the
# database tables the jobs read, and the DDL of the relations no setup script defines.
#
#   gen-inputs.sh <project-root> <plan.json> <out-root> [gen-inputs options…]
#
# Since EKOS RFC 0290 this is `lakehouse talend gen-inputs --plan --root`, which `migrate run
# --sandbox` also calls: every entry of <project-root> is linked into <out-root> except the plan's
# inputs, which are written again (files a job's component reads) or copied (the rest);
# <out-root>/plan.json is the plan with run 1 only and `"data": "generated"`, its `@plan/` scripts
# copied beside it, each database's generated create.sql first and its `load` set. Run it from the
# workspace that observes the Talend project; the binary is EKOS_LAKEHOUSE_BIN (default:
# ekos-lakehouse on PATH).
set -euo pipefail

root_arg="${1:-}"
plan_arg="${2:-}"
out_arg="${3:-}"
if [[ -z "$root_arg" || -z "$plan_arg" || -z "$out_arg" ]]; then
  echo "usage: gen-inputs.sh <project-root> <plan.json> <out-root> [gen-inputs options…]" >&2
  exit 2
fi
shift 3
bin="${EKOS_LAKEHOUSE_BIN:-ekos-lakehouse}"
project="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["project"])' "$plan_arg")"
"$bin" lakehouse talend gen-inputs "$project" --plan "$plan_arg" --root "$root_arg" --out "$out_arg" "$@"
