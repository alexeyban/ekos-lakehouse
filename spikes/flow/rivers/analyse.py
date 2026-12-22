"""analyse.py <dir>: per attempt of a crash run, steps started and finished, finished steps started again, and the
completed count rivers' resume reported. Attempts are told apart by the `attempt N: killed` lines run.py printed,
which give the effect-log length at each kill."""
import re
import sys
from pathlib import Path

d = Path(sys.argv[1])
lines = [l.split() for l in (d / "effects.log").read_text().splitlines()]
cuts = [0] + [int(x) for x in re.findall(r"effect lines so far (\d+)", (d / "out.txt").read_text())] + [len(lines)]
log = re.sub(r"\x1b\[[0-9;]*m", "", (d / "run.log").read_text())
resumed = [int(x) for x in re.findall(r"skipping completed steps.*?completed=(\d+)", log)]
prev: set[str] = set()
for a in range(len(cuts) - 1):
    seg = lines[cuts[a]:cuts[a + 1]]
    done = {n for n, _, w in seg if w == "done"}
    st = {n for n, _, w in seg if w == "start"}
    known = f"resume said {resumed[a - 1]} completed of {len(prev)} finished; " if a else ""
    print(f"attempt {a}: {known}started {len(st)}, finished {len(done)}, finished before and started again {len(st & prev)}")
    prev |= done
