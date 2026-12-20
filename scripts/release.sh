#!/usr/bin/env bash
# Builds a release of EKOS Lakehouse into dist/ (RFC 0199): the full package for Linux x86_64 —
# ekos-lakehouse, ekos-lake, a pinned Python and the EKOS web console —, the two programs as static
# binaries, SHA256SUMS and install.sh.
#
#   scripts/release.sh [--no-static] <version> [<EKOS checkout>]
#
# The static ones are built in Docker (scripts/static-binaries.sh). The image of a native project is built
# apart: docker build -f deploy/image/Dockerfile -t ghcr.io/alexeyban/ekos-lakehouse-native:<version> .
#
# The package is assembled by EKOS's own scripts/package-full.sh, from an EKOS checkout (default
# ../EKOS) whose console matches the EKOS crates this binary is built with: check out the commit
# Cargo.lock pins first. Nothing is uploaded; `gh release create` does that, separately.
set -euo pipefail

static=1
if [ "${1:-}" = --no-static ]; then
  static=0
  shift
fi
version="${1:?usage: scripts/release.sh <version> [<EKOS checkout>]}"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ekos="$(cd "${2:-$repo/../EKOS}" && pwd)"
target="x86_64-unknown-linux-gnu"
out="${EKOS_LH_RELEASE_OUT:-$repo/dist}"

pinned="$(sed -n 's/^source = "git+https:\/\/github.com\/alexeyban\/EKOS?branch=main#\([0-9a-f]*\)"/\1/p' \
  "$repo/Cargo.lock" | head -n 1)"
have="$(git -C "$ekos" rev-parse HEAD)"
if [ -n "$pinned" ] && [ "$pinned" != "$have" ]; then
  echo "EKOS checkout is at ${have:0:9}, Cargo.lock pins ${pinned:0:9}: the console would not" >&2
  echo "match the binary. git -C $ekos checkout $pinned (or update Cargo.lock), then rerun." >&2
  exit 2
fi

cargo build --release --manifest-path "$repo/Cargo.toml" -p ekos-lakehouse -p ekos-lake \
  --features ekos-lakehouse/oracle
built="${CARGO_TARGET_DIR:-$repo/target}/release"
bin="$built/ekos-lakehouse"
"$bin" --version

mkdir -p "$out"
EKOS_PACKAGE_PROGRAM=ekos-lakehouse \
EKOS_PACKAGE_INSTALL_MD="$repo/docs/INSTALL-package.md" \
  "$ekos/scripts/package-full.sh" "$target" "$bin" "$out" "$version"

# EKOS packages one program; the second goes beside it, and the archive is made again.
name="ekos-lakehouse-${version}-${target}-full"
install -m 755 "$built/ekos-lake" "$out/$name/bin/ekos-lake"
strip "$out/$name/bin/ekos-lake"
tar -C "$out" -czf "$out/$name.tar.gz" "$name"
archives=("$name.tar.gz")

if [ "$static" = 1 ]; then
  s="ekos-lakehouse-${version}-x86_64-unknown-linux-musl"
  "$repo/scripts/static-binaries.sh" "$out/$s"
  cp "$repo/LICENSE" "$out/$s/"
  tar -C "$out" -czf "$out/$s.tar.gz" "$s"
  archives+=("$s.tar.gz")
fi

cp "$repo/install.sh" "$out/install.sh"
(cd "$out" && sha256sum "${archives[@]}" install.sh > SHA256SUMS)
echo
echo "dist/: ${archives[*]} SHA256SUMS install.sh"
echo "Publish (after checking): gh release create v${version} ${archives[*]/#/dist/} dist/SHA256SUMS dist/install.sh"
