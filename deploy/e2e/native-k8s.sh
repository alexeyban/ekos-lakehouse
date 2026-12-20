#!/usr/bin/env bash
# The Helm chart on a Kubernetes of its own (k3s in a container): the sandbox's storage and catalog, the
# project generated from a PostgreSQL, its job run by Dagster, and silver read through the SQL endpoint with
# TLS and a password. Removes what it made.
#
#   deploy/e2e/native-k8s.sh <image>      # docker build -f deploy/image/Dockerfile -t <image> .
set -euo pipefail
image="${1:?usage: deploy/e2e/native-k8s.sh <image>}"
repo="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
net=ekos-e2e-k8s; k3s=ekos-e2e-k3s; pg=ekos-e2e-pg
cleanup() {
  docker rm -f "$k3s" "$pg" >/dev/null 2>&1 || true
  docker network rm "$net" >/dev/null 2>&1 || true
  rm -r "$work"
}
[ "${KEEP:-}" = 1 ] || trap cleanup EXIT
k() { docker exec -i "$k3s" kubectl "$@"; }

docker network create "$net" >/dev/null
docker run -d --name "$pg" --network "$net" -e POSTGRES_PASSWORD=source-pw postgres:16-alpine >/dev/null
docker run -d --name "$k3s" --network "$net" --privileged --tmpfs /run --tmpfs /var/run \
  rancher/k3s:v1.34.1-k3s1 server --disable traefik --disable metrics-server >/dev/null
until k get nodes 2>/dev/null | grep -q ' Ready'; do sleep 2; done
echo "== kubernetes is up"
for i in "$image" rustfs/rustfs:1.1.0 quay.io/lakekeeper/catalog:v0.15.3 postgres:16-alpine alpine/curl:8.22.0; do
  docker image inspect "$i" >/dev/null 2>&1 || docker pull -q "$i" >/dev/null
  docker save "$i" | docker exec -i "$k3s" ctr -n k8s.io images import - >/dev/null
done
echo "== images are in"

docker exec -i "$pg" psql -q -U postgres <<'SQL'
CREATE TABLE customers (id int PRIMARY KEY, name text NOT NULL, email text);
CREATE TABLE orders (id int PRIMARY KEY, customer_id int REFERENCES customers (id), amount numeric(12,2));
INSERT INTO customers SELECT i, 'Customer ' || i, 'c' || i || '@example.com' FROM generate_series(1, 200) i;
INSERT INTO orders SELECT i, 1 + i % 200, i * 1.25 FROM generate_series(1, 5000) i;
SQL

openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=lh-sql -addext subjectAltName=DNS:lh-ekos-lakehouse-sql \
  -keyout "$work/tls.key" -out "$work/tls.crt" 2>/dev/null
for f in tls.key tls.crt; do docker cp -q "$work/$f" "$k3s:/tmp/$f"; done
k create secret tls lh-tls --cert=/tmp/tls.crt --key=/tmp/tls.key >/dev/null
k create secret generic lh-secrets --from-literal=SOURCE_PASSWORD=source-pw --from-literal=EKOS_LH_PII_KEY=k \
  --from-literal=ANALYST_PASSWORD=analyst-pw >/dev/null
pg_ip="$(docker inspect -f "{{(index .NetworkSettings.Networks \"$net\").IPAddress}}" "$pg")"
cat > "$work/values.yaml" <<Y
image: {repository: "${image%:*}", tag: "${image##*:}", pullPolicy: Never}
secretEnvFrom: [lh-secrets]
sandbox: {enabled: true}
endpoint: {enabled: true, tlsSecret: lh-tls}
project:
  persistence: {size: 2Gi}
  ekosToml: |
    [observe]
    paths = ["pipeline"]
    [extensions.lakehouse]
    engine = "native"
    source = "$pg_ip:5432"
    source-database = "postgres"
    source-user = "postgres"
    source-password-env = "SOURCE_PASSWORD"
    dagster-url = "http://127.0.0.1:3000"
  lakeToml: |
    [catalog]
    kind = "rest"
    name = "lakekeeper"
    uri = "http://lh-ekos-lakehouse-sandbox-lakekeeper:8181/catalog"
    warehouse = "lakehouse"
    [storage]
    endpoint = "http://lh-ekos-lakehouse-sandbox-rustfs:9000"
    region = "us-east-1"
    path-style = true
    access-key-env = "AWS_ACCESS_KEY_ID"
    secret-key-env = "AWS_SECRET_ACCESS_KEY"
    [endpoint]
    listen = "0.0.0.0:5433"
    tls-cert = "/tls/tls.crt"
    tls-key = "/tls/tls.key"
    refresh-secs = 5
    [endpoint.roles.analyst]
    schemas = ["silver_*"]
    [[endpoint.users]]
    name = "ana"
    role = "analyst"
    password-env = "ANALYST_PASSWORD"
Y
docker run --rm -v "$repo/deploy/helm/ekos-lakehouse:/chart:ro" -v "$work:/w:ro" alpine/helm:3.19.0 \
  template lh /chart -f /w/values.yaml | k apply -f - >/dev/null
echo "== applied"
k wait --for=condition=complete job -l app.kubernetes.io/instance=lh --timeout=300s
k rollout status deployment/lh-ekos-lakehouse --timeout=300s | tail -1
k rollout status deployment/lh-ekos-lakehouse-sql --timeout=300s | tail -1

echo "== the job, through Dagster's server"
k exec deploy/lh-ekos-lakehouse -c steps -- ekos-lakehouse lakehouse run --wait | tail -2
status="$(k exec deploy/lh-ekos-lakehouse -c steps -- ekos-lakehouse lakehouse status)"
echo "$status" | grep -q '^4 healthy, 0 late, 0 unverified, 0 failing' || { echo "$status"; exit 1; }
echo "== 4 healthy"

sql() { # password, query
  k run "q$RANDOM" --rm -i -q --restart=Never --image=postgres:16-alpine --image-pull-policy=Never \
    --env="PGPASSWORD=$1" --env=PGSSLMODE=require -- \
    psql -h lh-ekos-lakehouse-sql -p 5432 -U ana -d iceberg -Atc "$2" 2>&1 </dev/null || true
}
sleep 6
got="$(sql analyst-pw 'select count(*), sum(amount) from silver_public.orders')"
[ "$got" = "5000|15628125.00" ] || { echo "the endpoint answered: $got"; exit 1; }
if sql wrong 'select 1' | grep -qx 1; then echo "a wrong password got in"; exit 1; fi
if sql analyst-pw 'select count(*) from bronze_public.orders' | grep -qx 5000; then
  echo "the role reads bronze"; exit 1
fi
echo "== the endpoint answers the one it should"

# A new pod goes on with the volume's project.
k delete pod -l app.kubernetes.io/component=dagster --wait=true >/dev/null
k rollout status deployment/lh-ekos-lakehouse --timeout=300s >/dev/null
k exec deploy/lh-ekos-lakehouse -c steps -- ekos-lakehouse lakehouse status | grep -q '^4 healthy'
echo "native on kubernetes: ok"
