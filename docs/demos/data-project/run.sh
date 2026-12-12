#!/usr/bin/env bash
# Rebuild this demo from nothing: the stack, Pagila, the project, the pipeline, two runs, the
# compiled ledger and the data-project documentation. About 10 minutes on a laptop.
#
#   docs/demos/data-project/run.sh [work dir]      # default: ~/pagila-lakehouse
#
# Needs Docker with Compose v2, `cargo build --release` of this repository, and a Python 3.11+
# with PyYAML and sqlglot on PATH as python3 (lakehouse-docs; sqlfluff too, for the lint figure).
# Leaves the stack running as compose project `ekos-dpdemo`:
#   docker compose -p ekos-dpdemo -f deploy/docker-compose.lakehouse.yml down
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd)"
demo="$repo/docs/demos/data-project"
work="${1:-$HOME/pagila-lakehouse}"
bin="$repo/target/release/ekos-lakehouse"
compose=(docker compose -p ekos-dpdemo -f "$repo/deploy/docker-compose.lakehouse.yml")
pg=ekos-dpdemo-lh-postgres-1
export EKOS_LH_SOURCE_PASSWORD=reader-local-only
git_demo=(git -c user.name=demo -c user.email=demo@example.invalid)

# 1. The stack and the source: Pagila (pinned, checked by SHA-256) and a role that can only read.
"${compose[@]}" up -d
until curl -s http://127.0.0.1:58080/v1/info | grep -q '"starting":false'; do sleep 3; done
EKOS_LH_PG_CONTAINER=$pg "$repo/deploy/fixtures/pagila.sh" --reload
docker exec -i $pg psql -U ekos -d pagila -q -v ON_ERROR_STOP=1 <<'SQL'
DO $$ BEGIN CREATE ROLE pagila_reader LOGIN PASSWORD 'reader-local-only';
  EXCEPTION WHEN duplicate_object THEN NULL; END $$;
GRANT CONNECT ON DATABASE pagila TO pagila_reader;
GRANT USAGE ON SCHEMA public TO pagila_reader;
GRANT SELECT ON ALL TABLES IN SCHEMA public TO pagila_reader;
GRANT pg_read_all_stats TO pagila_reader;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
SQL

# 2. The project: ekos.toml, what only people know (lakehouse-docs.toml), the declared deployment.
mkdir -p "$work/deploy" "$work/.dagster"
cd "$work"
cp "$demo/project/ekos.toml" "$demo/project/lakehouse-docs.toml" .
cp "$repo/deploy/docker-compose.lakehouse.yml" deploy/
"$bin" init
"$bin" lakehouse doctor

# 3. The pipeline: plan, generate, two mart descriptions committed to it.
"$bin" lakehouse plan
"$bin" lakehouse generate
mkdir -p pipeline/marts
cp "$demo"/pipeline/marts/*.md pipeline/marts/
"${git_demo[@]}" -C pipeline add marts
"${git_demo[@]}" -C pipeline commit -qm "marts: rentals and revenue per customer and month"

run_pipeline() {
  (cd "$repo" && EKOS_LH_PROJECT="$work" EKOS_LAKEHOUSE_BIN="$bin" \
    "${compose[@]}" --profile orchestrator run --rm -e EKOS_LH_SOURCE_PASSWORD lh-dagster \
    dagster job execute -f "$work/pipeline/dagster/definitions.py" -j bronze)
}

# 4. Bronze and silver; then the marts, proposed on branches, merged (the review), built.
run_pipeline
for m in rentals_by_customer_month revenue_by_customer_month; do
  "$bin" lakehouse gold draft "pipeline/marts/$m.md"
done
for b in $(git -C pipeline branch --format='%(refname:short)' | grep '^ekos/gold/'); do
  "${git_demo[@]}" -C pipeline merge -q --no-ff -m "merge $b (reviewed)" "$b"
done
run_pipeline
"$bin" lakehouse status

# 5. The ledger: the source catalog and the pipeline, compiled.
for stage in build recover resolve compile commit; do "$bin" "$stage"; done

# 6. Run evidence, then the documentation.
(cd "$repo/tools/lakehouse-docs" &&
  python3 -m lakehouse_docs collect --project "$work" --pipeline "$work/pipeline" \
    --binary "$bin" --check --reconcile)
"$bin" lakehouse docs generate
"$bin" lakehouse docs check --live
echo "documentation: $work/docs/estate/index.md"
