#!/usr/bin/env bash
# EKOS RFC 0282: build the PDI image from a PDI CE zip on this machine.
#
#   build.sh <pdi-ce-…zip> [sha256]
#
# The zip's SHA-256 is computed and, when given, checked; both go into the image's labels and
# every run's manifest. The image is tagged ekos-pdi:<version from the file name>.
set -euo pipefail

zip_arg="${1:-}"
want_arg="${2:-}"
if [[ -z "$zip_arg" || ! -f "$zip_arg" ]]; then
  echo "usage: build.sh <pdi-ce-…zip> [sha256]" >&2
  exit 2
fi
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
sum="$(sha256sum "$zip_arg" | cut -d' ' -f1)"
if [[ -n "$want_arg" && "$sum" != "$want_arg" ]]; then
  echo "SHA-256 is $sum, not $want_arg" >&2
  exit 1
fi
name="$(basename "$zip_arg" .zip)"
version="${name#pdi-ce-}"
context="$(mktemp -d)"
cleanup() {
  rm -r -- "$context"
}
trap cleanup EXIT
ln "$zip_arg" "$context/pdi.zip" 2>/dev/null || cp "$zip_arg" "$context/pdi.zip"
cp "$here/pdi.Dockerfile" "$context/Dockerfile"
docker build -q -t "ekos-pdi:$version" \
  --build-arg PDI_VERSION="$version" --build-arg PDI_SHA256="$sum" "$context"
echo "ekos-pdi:$version sha256=$sum"
