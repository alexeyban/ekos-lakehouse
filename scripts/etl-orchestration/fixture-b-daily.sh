#!/bin/bash
# EKOS RFC 0285 exit check: fixture B's ODS jobs as a daily-partitioned Dagster asset in the
# lakehouse, compared with what the project's own jobs wrote in a Linux sandbox run (RFC 0284).
#
# The sandbox ran its run 1 and run 2 on one day; here run 1's files are the folder of
# 2026-12-08 and run 2's of 2026-12-09, so each run is one partition of one Dagster asset. Every
# model is built by dbt itself (dbt-trino on Iceberg), not by `talend verify`'s harness.
#
# Needs: the lakehouse stack up (deploy/docker-compose.lakehouse.yml: Trino on 127.0.0.1:58080,
# network <compose project>_default), a Dagster image with dagster-dbt and dbt-trino, a release
# build (ekos-lakehouse, corpus-eval), an EKOS workspace observing fixture B, and the run.
#
#   fixture-b-daily.sh <workspace> <fixture-B-dir> <sandbox-run> <work-dir>
set -euo pipefail
WS=$1
FIXTURE=$2
RUN=$3
WORK=$4
REPO_ROOT=$(cd "$(dirname "$0")/../.." && pwd)
BIN=$REPO_ROOT/target/release/ekos-lakehouse
NETWORK=${EKOS_LH_NETWORK:-ekos-s9_default}
IMAGE=${EKOS_DAGSTER_IMAGE:-ekos-lakehouse/dagster:1.13.26}
TRINO=${EKOS_LH_TRINO_URL:-http://127.0.0.1:58080}
PKG=ALIMENTATION_DATA_WAREHOUSE
PART=ALIMENTATION_DATA_WAREHOUSE__RUN_DAY
# The folder the sandbox's jobs read (their `ekos_file`), from the run's manifest.
SEEN=$(python3 -I -c 'import json,sys; m=json.load(open(sys.argv[1], encoding="utf-8-sig")); print([i["to"] for i in m["sandbox_settings"]["inputs"] if i["from"] == "csvFiles"][0])' "$RUN/out/manifest.json")
DOWNLOADS=$(python3 -I -c 'import json,sys; m=json.load(open(sys.argv[1], encoding="utf-8-sig")); print([i["to"] for i in m["sandbox_settings"]["inputs"] if i["from"] == "joursFeries.xlsx"][0])' "$RUN/out/manifest.json")

mkdir -p "$WORK/files/20261208" "$WORK/files/20261209" "$WORK/files/downloads" "$WORK/dagster-home"
cp -r "$RUN/inputs/csvFiles/." "$WORK/files/20261208/"
cp -r "$RUN/inputs-r2/csvFiles/." "$WORK/files/20261209/"
cp "$RUN/inputs/joursFeries.xlsx" "$WORK/files/downloads/"
: > "$WORK/dagster-home/dagster.yaml"

# The pipeline repository a run deploys, translated as `talend verify` translates the project.
"$REPO_ROOT/target/release/corpus-eval" talend "$FIXTURE" --out "$WORK/repo" --locale fr_FR --no-dbt > /dev/null
REPO=$WORK/repo/$PKG

trino() {
  python3 -I - "$TRINO" "$1" <<'PY'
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
for s in silver_talend gold_talend snapshots_talend talend_files; do
  trino "DROP SCHEMA IF EXISTS iceberg.$s CASCADE"
done

dagster() {
  docker run --rm --network "$NETWORK" --user "$(id -u):$(id -g)" \
    -v "$REPO:/repo" -v "$BIN:/usr/local/bin/ekos-lakehouse:ro" \
    -v "$WS:$WS" -v "$FIXTURE:$FIXTURE:ro" -v "$WORK/files:/files:ro" -v "$WORK/dagster-home:/dh" \
    -e DAGSTER_HOME=/dh -e HOME=/tmp -e EKOS_LH_PROJECT="$WS" \
    -e EKOS_LH_TRINO_URL=http://lh-trino:8080 -e EKOS_LH_TRINO_HOST=lh-trino -e EKOS_LH_TRINO_PORT=8080 \
    -e "EKOS_ETL_FOLDER__$PART=/files/{YYYYMMDD}" -e "EKOS_ETL_AS__$PART=$SEEN" \
    -e EKOS_ETL_START_DATE=2026-12-01 -e DBT_SEND_ANONYMOUS_USAGE_STATS=false \
    -w /repo --entrypoint dagster "$IMAGE" "$@"
}
lakehouse() {
  (cd "$WS" && "$BIN" lakehouse "$@" --locale fr_FR)
}

echo "== the calendar workbook (read from a fixed path: not partitioned)"
lakehouse talend land "$PKG" --folder "$WORK/files/downloads" --as "$DOWNLOADS" --trino-url "$TRINO"
CAL=silver_talend/talend__alimentation_data_warehouse__jgeneratecalendar
dagster asset materialize -f /repo/dagster/definitions.py \
  --select "${CAL}__tfileinputexcel_1,${CAL}__trowgenerator_1,gold_talend/talend__alimentation_data_warehouse__jgeneratecalendar__tdboutput_1" \
  > "$WORK/calendar.log" 2>&1
grep -q RUN_SUCCESS "$WORK/calendar.log"

for p in "2026-12-08 r1" "2026-12-09 r2"; do
  set -- $p
  echo "== partition $1 (the sandbox's $2)"
  dagster asset materialize -f /repo/dagster/definitions.py \
    --select 'group:etl_landing or group:etl' --partition "$1" > "$WORK/partition-$1.log" 2>&1
  grep -E "PASS=|RUN_SUCCESS|RUN_FAILURE" "$WORK/partition-$1.log" | sed 's/.* - //' | cut -c1-120
  lakehouse talend check-built "$PKG" --run "$RUN" --legacy-run "$2" --trino-url "$TRINO" --json \
    > "$WORK/check-$2.json"
  python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["summary"])' "$WORK/check-$2.json"
done
