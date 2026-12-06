#!/usr/bin/env bash
# EKOS RFC 0278 Phase 0: fetch the translator corpus at its pinned commits.
#
#   scripts/corpus-fetch.sh <dir> [corpus.toml]
#
# Every [[project]] of tools/corpus-eval/corpus.toml is fetched into <dir>/<engine>/<name> at its
# commit (a shallow fetch of that one commit). The projects are third-party and not cleared for
# redistribution: fetched, never vendored. Prints the licence files found at each commit and the
# variable corpus-eval and the gated tests read.
set -euo pipefail

dest="${1:?usage: corpus-fetch.sh <dir> [corpus.toml]}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
list="${2:-$here/tools/corpus-eval/corpus.toml}"
mkdir -p "$dest"
dest="$(cd "$dest" && pwd)"

fetch() {
  local name="$1" repo="$2" commit="$3" engine="$4"
  local dir="$dest/$engine/$name"
  if [[ ! -d "$dir/.git" ]]; then
    git init -q "$dir"
    git -C "$dir" remote add origin "https://github.com/$repo"
  fi
  if [[ "$(git -C "$dir" rev-parse -q --verify HEAD 2>/dev/null || true)" != "$commit" ]]; then
    git -C "$dir" fetch -q --depth 1 origin "$commit"
    git -C "$dir" checkout -q --detach "$commit"
  fi
  local licences
  licences="$(cd "$dir" && ls -d [Ll][Ii][Cc][Ee][Nn][CcSs][Ee]* [Cc][Oo][Pp][Yy][Ii][Nn][Gg]* 2>/dev/null | tr '\n' ' ' || true)"
  echo "$engine/$name: $repo @ ${commit:0:8}  licence files: ${licences:-none}"
}

name="" repo="" commit="" engine=""
flush() {
  if [[ -n "$name" ]]; then
    fetch "$name" "$repo" "$commit" "$engine"
  fi
  name="" repo="" commit="" engine=""
}
while IFS= read -r line; do
  case "$line" in
    "[[project]]"*) flush ;;
    name*) name="$(sed -E 's/^[^"]*"([^"]*)".*/\1/' <<<"$line")" ;;
    repo*) repo="$(sed -E 's/^[^"]*"([^"]*)".*/\1/' <<<"$line")" ;;
    commit*) commit="$(sed -E 's/^[^"]*"([^"]*)".*/\1/' <<<"$line")" ;;
    engine*) engine="$(sed -E 's/^[^"]*"([^"]*)".*/\1/' <<<"$line")" ;;
    *) ;;
  esac
done <"$list"
flush

echo
echo "export EKOS_CORPUS_DIR=$dest"
