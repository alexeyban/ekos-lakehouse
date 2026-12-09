#!/usr/bin/env bash
# EKOS RFC 0284 spike: build the code-generator bundle against the owner's Talend Studio
# (EKOS_TALEND_STUDIO), offline, in eclipse-temurin:17-jdk. Writes <out>/ekos.talend.codegen_0.1.0.jar.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
out_arg="${1:?usage: build.sh <out-dir>}"
studio="${EKOS_TALEND_STUDIO:?set EKOS_TALEND_STUDIO to the Talend Studio install}"
mkdir -p "$out_arg"
out="$(cd "$out_arg" && pwd)"
work="$(mktemp -d)"
cleanup() {
  rm -r -- "$work"
}
trap cleanup EXIT
docker run --rm --network none --user "$(id -u):$(id -g)" -v "$studio/plugins:/p:ro" -v "$here:/src:ro" \
  -v "$work:/out" eclipse-temurin:17-jdk sh -c '
    CP=$(ls -d /p/*.jar /p/*/ | tr "\n" ":")
    for d in /p/*/; do for j in "$d"*.jar "$d"lib/*.jar; do if [ -f "$j" ]; then CP="$CP:$j"; fi; done; done
    javac -nowarn --release 11 -cp "$CP" -d /out/classes /src/src/ekos/talend/codegen/Generate.java'
cp "$here/plugin.xml" "$work/classes/"
mkdir -p "$work/classes/META-INF"
cp "$here/META-INF/MANIFEST.MF" "$work/classes/META-INF/"
(cd "$work/classes" && zip -q -r "$out/ekos.talend.codegen_0.1.0.jar" META-INF plugin.xml ekos)
echo "$out/ekos.talend.codegen_0.1.0.jar"
