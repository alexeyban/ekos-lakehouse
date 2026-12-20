#!/usr/bin/env bash
# Builds ekos-lake and ekos-lakehouse for x86_64-unknown-linux-musl: single files that need nothing of the
# system they run on.
#
#   scripts/static-binaries.sh <out dir>
#
# In the Rust image of the toolchain, because most hosts have no musl-gcc; needs Docker. The build directory
# is kept in ${EKOS_PACKAGE_CACHE:-~/.cache/ekos-package} between runs. A static program cannot load Oracle's
# client library: for an Oracle source take the ordinary build.
set -euo pipefail
out="$(mkdir -p "${1:?usage: scripts/static-binaries.sh <out dir>}" && cd "$1" && pwd)"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cache="${EKOS_PACKAGE_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/ekos-package}/lakehouse-musl"
mkdir -p "$cache/target" "$cache/registry"
docker run --rm -e CARGO_BUILD_JOBS -v "$repo:/src:ro" -v "$cache/target:/target" \
  -v "$cache/registry:/usr/local/cargo/registry" rust:1.98-slim-bookworm sh -c "
    set -e
    apt-get update -qq >/dev/null && apt-get install -y -qq musl-tools git g++ >/dev/null 2>&1
    rustup target add x86_64-unknown-linux-musl >/dev/null 2>&1
    cd /src
    CC_x86_64_unknown_linux_musl=musl-gcc CARGO_TARGET_DIR=/target CARGO_INCREMENTAL=0 \
    CARGO_NET_GIT_FETCH_WITH_CLI=true \
      cargo build --release --locked -p ekos-lake -p ekos-lakehouse --target x86_64-unknown-linux-musl
    cd /target/x86_64-unknown-linux-musl/release && strip ekos-lake ekos-lakehouse
    chown -R $(id -u):$(id -g) /target /usr/local/cargo/registry"
for b in ekos-lake ekos-lakehouse; do
  install -m 755 "$cache/target/x86_64-unknown-linux-musl/release/$b" "$out/$b"
done
ls -l "$out/ekos-lake" "$out/ekos-lakehouse"
