#!/usr/bin/env python3
"""Runs a command and measures it: wall time, the summed memory of named containers and of the command's own
processes, sampled every half second, and their CPU time. Standard library only; Linux with cgroup v2.

    sample.py --containers ekos-x-lh-trino-1,ekos-x-lh-polaris-1 --out run.json -- <command…>

A container's memory is what `docker stats` shows: memory.current less inactive_file. A container that does
not exist yet (Dagster's, started by the command) is picked up when it appears. `--idle 60` measures for 60 s
with no command."""
import argparse, json, os, subprocess, sys, threading, time

def cgroup(name):
    try:
        cid = subprocess.run(["docker", "inspect", "-f", "{{.Id}}", name], capture_output=True, text=True, check=True).stdout.strip()
    except subprocess.CalledProcessError:
        return None
    path = f"/sys/fs/cgroup/system.slice/docker-{cid}.scope"
    return path if os.path.isdir(path) else None

def container_mem(path):
    try:
        cur = int(open(f"{path}/memory.current").read())
        stat = dict(l.split() for l in open(f"{path}/memory.stat"))
        return cur - int(stat.get("inactive_file", 0))
    except (OSError, ValueError):
        return 0

def container_cpu(path):
    try:
        return int(dict(l.split() for l in open(f"{path}/cpu.stat"))["usage_usec"]) / 1e6
    except (OSError, KeyError):
        return 0.0

def tree(root):
    """The pids under root, root included."""
    kids = {}
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                ppid = int(open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[1])
                kids.setdefault(ppid, []).append(int(p))
            except (OSError, IndexError):
                pass
    out, todo = [], [root]
    while todo:
        p = todo.pop(); out.append(p); todo.extend(kids.get(p, []))
    return out

def proc_rss_cpu(pids):
    rss, cpu, tick = 0, 0.0, os.sysconf("SC_CLK_TCK")
    page = os.sysconf("SC_PAGE_SIZE")
    for p in pids:
        try:
            rss += int(open(f"/proc/{p}/statm").read().split()[1]) * page
            f = open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()
            cpu += (int(f[11]) + int(f[12])) / tick
        except (OSError, IndexError):
            pass
    return rss, cpu

def main():
    a = argparse.ArgumentParser()
    a.add_argument("--containers", default="")
    a.add_argument("--out")
    a.add_argument("--idle", type=float)
    a.add_argument("--every", type=float, default=0.5)
    a.add_argument("cmd", nargs="*")
    o = a.parse_args()
    names = [n for n in o.containers.split(",") if n]
    paths, cpu0, cpu_last = {}, {}, {}
    def refresh():
        for n in names:
            if n not in paths:
                p = cgroup(n)
                if p:
                    paths[n] = p; cpu0[n] = container_cpu(p)
    refresh()
    start = time.time()
    proc = None if o.idle else subprocess.Popen(o.cmd)
    samples, peak_by = [], {}
    proc_cpu = 0.0
    stop = threading.Event()
    def loop():
        nonlocal proc_cpu
        while not stop.is_set():
            refresh()
            total = 0
            for n, p in paths.items():
                m = container_mem(p); total += m
                peak_by[n] = max(peak_by.get(n, 0), m)
                cpu_last[n] = max(cpu_last.get(n, 0.0), container_cpu(p))
            if proc:
                rss, c = proc_rss_cpu(tree(proc.pid)); total += rss
                peak_by["(command)"] = max(peak_by.get("(command)", 0), rss)
                proc_cpu = max(proc_cpu, c)
            samples.append(total)
            stop.wait(o.every)
    t = threading.Thread(target=loop); t.start()
    if proc:
        code = proc.wait()
    else:
        time.sleep(o.idle); code = 0
    stop.set(); t.join()
    wall = time.time() - start
    s = sorted(samples) or [0]
    r = {"seconds": round(wall, 1), "exit": code, "samples": len(samples),
         "peak_mib": round(s[-1] / 2**20), "median_mib": round(s[len(s) // 2] / 2**20),
         "peak_by_mib": {k: round(v / 2**20) for k, v in sorted(peak_by.items())},
         "cpu_seconds": round(sum(cpu_last[n] - cpu0[n] for n in cpu_last) + proc_cpu, 1),
         "containers_seen": sorted(paths)}
    text = json.dumps(r)
    print(text, file=sys.stderr)
    if o.out:
        open(o.out, "w").write(text + "\n")
    sys.exit(code)

main()
