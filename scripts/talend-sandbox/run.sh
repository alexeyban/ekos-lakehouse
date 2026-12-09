#!/usr/bin/env bash
# EKOS RFC 0268 phase 3: run a Talend project's built jobs in the sandbox VM and bring back the tables
# they wrote. RFC 0284: run.py runs the same payload on Linux, in Docker; this VM path stays for a
# job that needs Windows. The jobs are third-party code: they go only to the VM, which has no route out, and the VM
# is reverted to its clean snapshot before and after the run.
#
#   run.sh <project-root> <plan.json> <out-dir>
#
# <project-root> holds the Talend project directory and the files the plan names (SQL scripts, inputs).
# The sandbox: EKOS_SANDBOX_SSH (user@host), EKOS_SANDBOX_DOMAIN (libvirt domain), EKOS_SANDBOX_SNAPSHOT.
set -euo pipefail

root_arg="${1:-}"
plan_arg="${2:-}"
out_arg="${3:-}"
if [[ -z "$root_arg" || -z "$plan_arg" || -z "$out_arg" ]]; then
  echo "usage: run.sh <project-root> <plan.json> <out-dir>" >&2
  exit 2
fi
root="$(cd "$root_arg" && pwd)"
plan="$(cd "$(dirname "$plan_arg")" && pwd)/$(basename "$plan_arg")"
mkdir -p "$out_arg"
out="$(cd "$out_arg" && pwd)"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ssh_to="${EKOS_SANDBOX_SSH:-admin@192.168.150.10}"
domain="${EKOS_SANDBOX_DOMAIN:-win11}"
snapshot="${EKOS_SANDBOX_SNAPSHOT:-ekos-sandbox-clean}"
ssh_opts=(-o BatchMode=yes -o ConnectTimeout=8)

stage="$(mktemp -d)"
cleanup() {
  rm -r -- "$stage"
}
trap cleanup EXIT

# The payload: each plan job's jar (built, packaged from its classes, or compiled from the Java
# the Studio generated), the libraries, the files the plan names — build.py, as the Linux runner
# (run.py) builds it. EKOS_TALEND_STUDIO: the Talend Studio for the plan's `studio_libs`.
python3 "$here/build.py" "$root" "$plan" "$stage/payload"
# A later run's inputs: run 1's, with the plan's edits made here (the fixture is never changed).
python3 - "$plan" "$stage/payload" <<'PY'
import json, shutil, sys, pathlib
plan, payload = json.load(open(sys.argv[1])), pathlib.Path(sys.argv[2])
for k, run in enumerate(plan.get("runs", [])[1:], start=2):
    dest = payload / f"project-r{k}"
    for i in plan["inputs"]:
        src, dst = payload / "project" / i["from"], dest / i["from"]
        dst.parent.mkdir(parents=True, exist_ok=True)
        (shutil.copytree if src.is_dir() else shutil.copy2)(src, dst)
    for e in run.get("edits", []):
        f = dest / e["file"]
        text = f.read_bytes().decode("utf-8")
        if "replace" in e:
            old, new = e["replace"]
            if text.count(old) != 1:
                sys.exit(f"edit {e}: `{old}` is not in {e['file']} exactly once")
            text = text.replace(old, new)
        if "append" in e:
            nl = "\r\n" if "\r\n" in text else ("\r" if "\r" in text and "\n" not in text else "\n")
            text = text + ("" if text.endswith(("\n", "\r")) else nl) + e["append"] + nl
        f.write_bytes(text.encode("utf-8"))
PY
cp "$plan" "$stage/payload/plan.json"
cp "$here/vm-run.ps1" "$here/pg.ps1" "$stage/payload/"
tar -czf "$stage/payload.tgz" -C "$stage/payload" .
echo "payload: $(find "$stage/payload/jobs" -name '*.jar' | wc -l) job jars, $(find "$stage/payload/lib" -name '*.jar' | wc -l) libraries"

wait_ssh() {
  for _ in $(seq 1 60); do
    if timeout 8 ssh "${ssh_opts[@]}" "$ssh_to" "echo up" >/dev/null 2>&1; then
      return 0
    fi
    sleep 5
  done
  echo "the sandbox does not answer on SSH" >&2
  return 1
}

stop_vm() {
  if [[ "$(virsh domstate "$domain")" == "running" ]]; then
    timeout 20 ssh "${ssh_opts[@]}" "$ssh_to" "shutdown /s /t 2" >/dev/null 2>&1 || true
    for _ in $(seq 1 40); do
      [[ "$(virsh domstate "$domain")" == "shut off" ]] && break
      sleep 5
    done
    [[ "$(virsh domstate "$domain")" == "shut off" ]] || virsh destroy "$domain" >/dev/null
  fi
}

revert() {
  stop_vm
  virsh snapshot-revert "$domain" "$snapshot" >/dev/null
  echo "sandbox reverted to $snapshot"
}

revert
trap 'revert; cleanup' EXIT
virsh start "$domain" >/dev/null
wait_ssh
scp -q "${ssh_opts[@]}" "$stage/payload.tgz" "$ssh_to:C:/ekos-sandbox/payload.tgz"
ssh "${ssh_opts[@]}" "$ssh_to" "tar -xzf C:\\ekos-sandbox\\payload.tgz -C C:\\ekos-sandbox\\run"
echo "running the jobs in the sandbox…"
ssh "${ssh_opts[@]}" "$ssh_to" "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\ekos-sandbox\\run\\vm-run.ps1" \
  > "$out/vm-run.log" 2>&1 || echo "vm-run.ps1 exited non-zero (see $out/vm-run.log)"
ssh "${ssh_opts[@]}" "$ssh_to" "tar -czf C:\\ekos-sandbox\\out.tgz -C C:\\ekos-sandbox\\run out"
scp -q "${ssh_opts[@]}" "$ssh_to:C:/ekos-sandbox/out.tgz" "$stage/out.tgz"
# The VM keeps local time in its clock, often hours off the host: no warning per file.
tar --warning=no-timestamp -xzf "$stage/out.tgz" -C "$out"
# The inputs as the jobs got them, for `lakehouse talend verify` to land the same files.
python3 - "$plan" "$root" "$out/inputs" <<'PY'
import json, shutil, sys, pathlib
plan, root, dest = json.load(open(sys.argv[1])), pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
for i in plan["inputs"]:
    src, dst = root / i["from"], dest / i["from"]
    dst.parent.mkdir(parents=True, exist_ok=True)
    (shutil.copytree if src.is_dir() else shutil.copy2)(src, dst, **({"dirs_exist_ok": True} if src.is_dir() else {}))
PY
if [[ -d "$stage/payload/project-r2" ]]; then
  for d in "$stage/payload"/project-r*; do
    cp -r "$d" "$out/inputs-$(basename "$d" | sed 's/^project-//')"
  done
fi
cp "$plan" "$out/plan.json"
echo "results: $out/out (manifest.json, dumps/, logs/), inputs in $out/inputs"
