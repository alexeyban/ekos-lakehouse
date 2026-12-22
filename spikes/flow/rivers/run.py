"""rivers on the iDempiere graph.

  run.py time  <dir>              one full run on embedded storage in <dir>: resolve time, run time, peak memory
  run.py crash <dir> <kills> <s>  start a run, SIGKILL its process group after <s> seconds, resume the same run id,
                                  <kills> times, then once more to the end; check the effect log
  run.py child <dir> <run id> <resume 0|1>   (internal) one materialize call
"""
import os
import resource
import signal
import subprocess
import sys
import time
import uuid
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent


def child(d: str, run_id: str, resume: bool) -> None:
    sys.path.insert(0, str(HERE))
    from rivers import Storage

    t0 = time.time()
    import idem_repo

    repo = idem_repo.repo
    repo.resolve(storage=Storage.embedded(os.path.join(d, "store")))
    t1 = time.time()
    r = repo.materialize(run_id_override=run_id, resume=resume, raise_on_error=False)
    t2 = time.time()
    peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss // 1024
    kids = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss // 1024
    print(f"RESULT {r!r} failed_assets={list(r.failed_assets)[:5]} "
          f"load+resolve={t1 - t0:.2f}s run={t2 - t1:.2f}s peak_rss={peak}MB child_peak_rss={kids}MB", flush=True)


def spawn(d: str, run_id: str, resume: bool, log) -> subprocess.Popen:
    return subprocess.Popen(
        [sys.executable, "-I", str(HERE / "run.py"), "child", d, run_id, "1" if resume else "0"],
        stdout=log, stderr=subprocess.STDOUT, start_new_session=True, env=dict(os.environ, FLOW_EFFECTS=os.path.join(d, "effects.log"), FLOW_OUTPUTS=os.path.join(d, "outputs")),
    )


def check(d: str, graph: dict) -> int:
    lines = [l.split() for l in Path(d, "effects.log").read_text().splitlines()]
    done = Counter(n for n, _, w in lines if w == "done")
    start = Counter(n for n, _, w in lines if w == "start")
    first_done = {}
    order_bad = 0
    for i, (n, _, w) in enumerate(lines):
        if w == "done" and n not in first_done:
            first_done[n] = i
    for i, (n, _, w) in enumerate(lines):
        if w == "start":
            order_bad += any(first_done.get(u, 1 << 60) > i for u in graph[n]["needs"])
    never = [n for n in graph if done[n] == 0]
    twice = [n for n in graph if done[n] > 1]
    rerun = [n for n in graph if start[n] > 1]
    print(f"CHECK assets={len(graph)} never_done={len(never)} done_twice={len(twice)} started_more_than_once={len(rerun)} "
          f"started_before_an_upstream_finished={order_bad}")
    if twice:
        print("  done twice, e.g.", twice[:5])
    if never:
        print("  never done, e.g.", never[:5])
    return len(never) + len(twice) + order_bad


def main() -> None:
    import json

    mode, d = sys.argv[1], sys.argv[2]
    if mode == "child":
        child(d, sys.argv[3], sys.argv[4] == "1")
        return
    Path(d).mkdir(parents=True, exist_ok=False)
    graph = json.loads((HERE / "idempiere-graph.json").read_text())
    run_id = str(uuid.uuid4())
    with open(os.path.join(d, "run.log"), "ab") as log:
        if mode == "time":
            p = spawn(d, run_id, False, log)
            p.wait()
        elif mode == "crash":
            kills, secs = int(sys.argv[3]), float(sys.argv[4])
            for k in range(kills + 1):
                p = spawn(d, run_id, k > 0, log)
                if k < kills:
                    try:
                        p.wait(timeout=secs)
                        print(f"attempt {k}: finished before the kill")
                        break
                    except subprocess.TimeoutExpired:
                        os.killpg(p.pid, signal.SIGKILL)
                        p.wait()
                        n = sum(1 for _ in open(os.path.join(d, "effects.log"))) if os.path.exists(os.path.join(d, "effects.log")) else 0
                        print(f"attempt {k}: killed after {secs}s, effect lines so far {n}", flush=True)
                else:
                    p.wait()
    print(Path(d, "run.log").read_text().count("RESULT"), "results;",
          *[l for l in Path(d, "run.log").read_text().splitlines() if l.startswith("RESULT") or "rror" in l][-6:], sep="\n")
    sys.exit(1 if check(d, graph) else 0)


if __name__ == "__main__":
    main()
