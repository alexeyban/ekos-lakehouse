#!/bin/sh
# Accepts Lakekeeper's terms for this sandbox (once) and makes the warehouse `lakehouse` on RustFS.
# Lakekeeper checks the storage by writing a file there, so a wrong key fails here and not later.
set -eu
L=${LAKEKEEPER:-http://ln-lakekeeper:8181}
json() { curl -s -o /tmp/answer -w '%{http_code}' -H 'Content-Type: application/json' "$@"; }

code=$(json "$L/management/v1/bootstrap" -d '{"accept-terms-of-use": true}')
case "$code" in
  2??) echo "bootstrapped" ;;
  *) grep -q -i "already" /tmp/answer || { echo "bootstrap: HTTP $code"; cat /tmp/answer; exit 1; } ;;
esac

code=$(json "$L/management/v1/warehouse" -d @- <<JSON
{
  "warehouse-name": "lakehouse",
  "storage-profile": {
    "type": "s3", "flavor": "s3-compat", "bucket": "lakehouse", "key-prefix": "warehouse",
    "endpoint": "${S3_ENDPOINT:-http://ln-rustfs:9000}", "region": "us-east-1", "path-style-access": true,
    "sts-enabled": false
  },
  "storage-credential": {
    "type": "s3", "credential-type": "access-key",
    "aws-access-key-id": "$AWS_ACCESS_KEY_ID", "aws-secret-access-key": "$AWS_SECRET_ACCESS_KEY"
  }
}
JSON
)
case "$code" in
  2??) echo "warehouse lakehouse created" ;;
  *) grep -q -i "already\|overlap" /tmp/answer || { echo "warehouse: HTTP $code"; cat /tmp/answer; exit 1; }
     echo "warehouse lakehouse exists" ;;
esac
