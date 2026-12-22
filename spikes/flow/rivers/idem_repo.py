"""The iDempiere graph (idempiere-graph.json) as a rivers CodeRepository. Each asset appends `start` and `done` lines
with its pid to the effect log ($FLOW_EFFECTS) and sleeps $FLOW_STEP_MS between them, so a kill can land inside a
step. $FLOW_WORKERS > 0 selects rivers' parallel executor with that many worker processes, 0 the in-process one.
"""
import json
import os
import time
from pathlib import Path

from obstore.store import LocalStore
from rivers import Asset, AssetDef, CodeRepository, Executor
from rivers.io_handlers.pickle import PickleIOHandler

GRAPH = json.loads(Path(os.environ.get("FLOW_GRAPH", Path(__file__).with_name("idempiere-graph.json"))).read_text())
STEP_MS = int(os.environ.get("FLOW_STEP_MS", "0"))
WORKERS = int(os.environ.get("FLOW_WORKERS", "8"))
# The parallel executor refuses rivers' default in-memory output handler, even for steps that return nothing.
_OUT = Path(os.environ.get("FLOW_OUTPUTS", "/tmp/flow-rivers-outputs"))
_OUT.mkdir(parents=True, exist_ok=True)
IO = PickleIOHandler(store=LocalStore(str(_OUT)))


def _effect(name: str, what: str) -> None:
    path = os.environ.get("FLOW_EFFECTS")
    if path:
        fd = os.open(path, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o644)
        try:
            os.write(fd, f"{name} {os.getpid()} {what}\n".encode())
        finally:
            os.close(fd)


def _make(name: str, needs: list[str]):
    def step():
        _effect(name, "start")
        if STEP_MS:
            time.sleep(STEP_MS / 1000)
        _effect(name, "done")

    return Asset(name=name, deps=[AssetDef.dep(n) for n in needs], io_handler=IO)(step)


assets = [_make(n, v["needs"]) for n, v in GRAPH.items()]
repo = CodeRepository(
    assets=assets,
    default_executor=Executor.parallel(max_workers=WORKERS) if WORKERS else Executor.in_process(),
)
