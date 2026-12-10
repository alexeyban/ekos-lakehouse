#!/bin/bash
# EKOS RFC 0291 exit check: a translated Pentaho package built by dbt itself on Iceberg, through
# Dagster, and compared with the tables Kettle wrote in a sandbox run (RFC 0282 / 0288).
#
#   1. `pentaho repo`: the pipeline repository `pentaho verify` checks (the run's catalog applied);
#   2. `pentaho land`: the run's source tables and files into the lakehouse, each replaced;
#   3. Dagster materialises the package's models (dbt-trino `dbt build` on Iceberg);
#   4. `pentaho check-built`: the built tables against the run's dumps.
#
# Needs: the lakehouse stack up (deploy/docker-compose.lakehouse.yml: Trino on 127.0.0.1:58080),
# the Dagster image (docker build -t ekos-lakehouse/dagster:1.13.26 deploy/dagster), a release
# build, an EKOS workspace observing the package, and a sandbox run of it.
#
#   ccafs-iceberg.sh <workspace> <package> <sandbox-run> <work-dir>
set -euo pipefail
ws_arg="${1:-}"
pkg="${2:-}"
run_arg="${3:-}"
work_arg="${4:-}"
if [[ -z "$ws_arg" || -z "$pkg" || -z "$run_arg" || -z "$work_arg" ]]; then
  echo "usage: ccafs-iceberg.sh <workspace> <package> <sandbox-run> <work-dir>" >&2
  exit 2
fi
if [[ -e "$work_arg" ]]; then
  echo "$work_arg exists: give a new directory" >&2
  exit 2
fi
ws="$(cd "$ws_arg" && pwd)"
run="$(cd "$run_arg" && pwd)"
mkdir -p "$work_arg/dagster-home"
work="$(cd "$work_arg" && pwd)"
repo_root="$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd)"
bin="$repo_root/target/release/ekos-lakehouse"
image="${EKOS_DAGSTER_IMAGE:-ekos-lakehouse/dagster:1.13.26}"
trino="${EKOS_LH_TRINO_URL:-http://127.0.0.1:58080}"
: > "$work/dagster-home/dagster.yaml"

lakehouse() {
  (cd "$ws" && "$bin" lakehouse "$@")
}

trino_sql() {
  python3 -I - "$trino" "$1" <<'PY'
import json, sys, urllib.request
url, sql = sys.argv[1], sys.argv[2]
r = json.load(urllib.request.urlopen(urllib.request.Request(
    url + "/v1/statement", data=sql.encode(), headers={"X-Trino-User": "ekos"})))
while "nextUri" in r:
    r = json.load(urllib.request.urlopen(r["nextUri"]))
if "error" in r:
    sys.exit(r["error"]["message"])
PY
}

echo "== 1. the pipeline repository"
lakehouse pentaho repo "$pkg" --run "$run" --out "$work/repo"

echo "== 2. the run's inputs into Iceberg"
for s in silver_pentaho gold snapshots_pentaho pentaho_files run_sources; do
  trino_sql "DROP SCHEMA IF EXISTS iceberg.$s CASCADE"
done
lakehouse pentaho land "$pkg" --run "$run" --trino-url "$trino" > "$work/land.txt"
echo "$(grep -c 'row(s)' "$work/land.txt") sources landed ($(grep -vc 'row(s)' "$work/land.txt") not)"

echo "== 3. Dagster: dbt build of the package's models on Iceberg"
# The package's models only: the landed sources stand for the silver models (group silver).
set +e
docker run --rm --network host --user "$(id -u):$(id -g)" \
  -v "$work/repo:/repo" -v "$bin:/usr/local/bin/ekos-lakehouse:ro" -v "$ws:$ws" \
  -v "$work/dagster-home:/dh" \
  -e DAGSTER_HOME=/dh -e HOME=/tmp -e EKOS_LH_PROJECT="$ws" \
  -e EKOS_LAKEHOUSE_BIN=/usr/local/bin/ekos-lakehouse \
  -e EKOS_LH_TRINO_URL="$trino" -e EKOS_LH_TRINO_HOST=127.0.0.1 -e EKOS_LH_TRINO_PORT=58080 \
  -e DBT_SEND_ANONYMOUS_USAGE_STATS=false \
  -w /repo --entrypoint dagster "$image" \
  asset materialize -f /repo/dagster/definitions.py \
  --select 'not group:silver and not group:bronze and not group:lakehouse' \
  > "$work/dagster.log" 2>&1
status=$?
set -e
# A model that fails fails the run; what was built is still compared.
grep -oE "Done\. PASS=[0-9]+ WARN=[0-9]+ ERROR=[0-9]+ SKIP=[0-9]+" "$work/dagster.log" | tail -1 || true
grep -oE "RUN_SUCCESS|RUN_FAILURE" "$work/dagster.log" | tail -1 || echo "dagster exit $status"

echo "== 4. the tables dbt built against what Kettle wrote"
lakehouse pentaho check-built "$pkg" --run "$run" --trino-url "$trino" > "$work/check-built.txt"
tail -1 "$work/check-built.txt"
