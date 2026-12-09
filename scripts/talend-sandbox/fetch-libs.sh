#!/usr/bin/env bash
# EKOS RFC 0284: fetch every library of talend-libs.lock from Maven Central into the cache
# build.py reads (EKOS_TALEND_LIBS, default ~/.cache/ekos-talend-libs), checking each SHA-256.
# A file already there with the right digest is kept. Nothing else is downloaded, ever.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cache="${EKOS_TALEND_LIBS:-$HOME/.cache/ekos-talend-libs}"
mkdir -p "$cache"
while read -r coord digest; do
  if [[ -z "$coord" || "$coord" == \#* ]]; then
    continue
  fi
  IFS=: read -r group artifact version <<<"$coord"
  file="$cache/$artifact-$version.jar"
  if [[ -f "$file" ]] && [[ "$(sha256sum "$file" | cut -d' ' -f1)" == "$digest" ]]; then
    echo "have  $coord"
    continue
  fi
  url="https://repo1.maven.org/maven2/${group//.//}/$artifact/$version/$artifact-$version.jar"
  curl -sSf -o "$file.part" "$url"
  got="$(sha256sum "$file.part" | cut -d' ' -f1)"
  if [[ "$got" != "$digest" ]]; then
    rm -f -- "$file.part"
    echo "$coord: SHA-256 $got is not the locked $digest" >&2
    exit 1
  fi
  mv -- "$file.part" "$file"
  echo "fetched $coord"
done < "$here/talend-libs.lock"
