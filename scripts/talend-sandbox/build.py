#!/usr/bin/env python3
"""EKOS RFC 0284: a Talend project's jobs as a run payload, built without the Studio.

    build.py <project-root> <plan.json> <payload-dir> [--rebuild]

The payload is what both runners read (`run.py` on Linux, `vm-run.ps1` in the VM):

    jobs/<job>_<version>.jar   one per plan job (classes + its context .properties)
    lib/*.jar                  every library the jobs need
    project/…                  the files the plan names (SQL scripts, inputs)
    origins.json               where each jar came from, and why
    build.json                 per job: the input kind used, or why none was

Each job comes from the first of:

1. **a built jar** the project ships: `poms/jobs/**/target/<job>_<v>.jar` (Studio 7–8), or a
   Studio «Build Job» export (`<Job>/<job>_<v>.jar` beside `<Job>_run.sh`);
2. **compiled classes** the build left unpackaged (`target/classes`), zipped;
3. **the Java the Studio generated**, compiled here with `javac` in `eclipse-temurin:17-jdk`
   with no network: `poms/jobs/**/<job>_<v>/src/main/java` or the plan's `sources` root (with
   its `resources` root, default `../resources`). The plan's `library_sources` (Java the project
   builds into its own libraries) are compiled with the jobs into `project-libraries-ekos.jar`;
   `java_release` is javac's `--release` (default 8, as Studio 8 compiles).

`--rebuild` compiles from the generated Java even when a jar ships (the two are compared by
`test_build.py` and the RFC's tests). A job with none of the three is `not built`, with the reason.

Libraries come, by file name, from the project (`temp/lib`, `lib/`, a «Build Job» export's
`lib/`, its own `routines`/`beans` jars), the Talend Studio the owner supplies
(`EKOS_TALEND_STUDIO`, the plan's `studio_libs`), or the lock file `talend-libs.lock` beside
this script (the plan's `libs`; fetched once by `fetch-libs.sh` into `EKOS_TALEND_LIBS`).
Nothing is downloaded here.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

JDK_IMAGE = "eclipse-temurin:17-jdk"
HERE = Path(__file__).resolve().parent


def lower_ver(job_dir_name: str):
    """`jodscategorie_0.1` → (`jodscategorie`, `0_1`)."""
    # A Talend version is major.minor (`0.1` in a directory, `0_1` in a jar or package).
    m = re.match(r"^(.*)_(\d+)[._](\d+)$", job_dir_name)
    if not m:
        return None
    return m.group(1), f"{m.group(2)}_{m.group(3)}"


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 16), b""):
            h.update(block)
    return h.hexdigest()


def project_dir(root: Path, plan) -> Path:
    """The Talend project directory: `<root>/<project>` when it exists, else the root."""
    p = root / plan["project"]
    return p if p.is_dir() else root


def shipped_jar(proj: Path, job: str):
    """A jar the Studio built for `job`, and where it came from."""
    low = job.lower()
    for jar in sorted(proj.glob("poms/jobs/**/target/*.jar")):
        if jar.name == "classpath.jar":
            continue
        lv = lower_ver(jar.parent.parent.name)
        if lv and lv[0] == low and jar.stem == f"{lv[0]}_{lv[1]}":
            return jar, f"built by the Studio: {jar.relative_to(proj)}"
    for run_sh in sorted(proj.rglob(f"{job}_run.sh")):
        for jar in sorted(run_sh.parent.glob(f"{low}_*.jar")):
            return jar, f"a «Build Job» export: {jar.relative_to(proj)}"
    return None


def unpackaged_classes(proj: Path, job: str):
    low = job.lower()
    for classes in sorted(proj.glob("poms/jobs/**/target/classes")):
        lv = lower_ver(classes.parent.parent.name)
        if lv and lv[0] == low:
            return classes, lv
    return None


def generated_sources(proj: Path, root: Path, plan, job: str):
    """The job's generated Java: (source root, package path, resource roots). A Studio job jar
    holds its `resources` under the package and its `ext-resources` (log4j2.xml, xmlMappings) at
    the top."""
    low = job.lower()
    for src in sorted(proj.glob("poms/jobs/**/src/main/java")):
        lv = lower_ver(src.parent.parent.parent.name)
        if not lv or lv[0] != low:
            continue
        for java in sorted(src.rglob(f"{job}.java")):
            pkg = java.parent.relative_to(src)
            return src, pkg, [(src.parent / "resources", str(pkg)), (src.parent / "ext-resources", "")]
    if plan.get("sources"):
        src = root / plan["sources"]
        res = root / plan.get("resources", str(Path(plan["sources"]).parent / "resources"))
        for java in sorted(src.rglob(f"{job}.java")):
            lv = lower_ver(java.parent.name)
            if lv and lv[0] == low:
                pkg = java.parent.relative_to(src)
                return src, pkg, [(res, str(pkg))]
    return None


def all_generated(proj: Path, root: Path, plan):
    """Every job whose generated Java the project ships: (job, source root, package, resources)."""
    out = []
    roots = [p for p in sorted(proj.glob("poms/jobs/**/src/main/java")) if p.is_dir()]
    if plan.get("sources"):
        roots.append(root / plan["sources"])
    for src in roots:
        for java in sorted(src.rglob("*.java")):
            lv = lower_ver(java.parent.name)
            if lv and java.stem.lower() == lv[0]:
                found = generated_sources(proj, root, plan, java.stem)
                if found:
                    out.append((java.stem, *found))
    return out


def routine_sources(proj: Path, root: Path, plan):
    """The `routines` (and `beans`) packages' Java, when the project ships it."""
    roots = [p for p in sorted(proj.glob("poms/code/*/src/main/java")) if p.is_dir()]
    if plan.get("sources"):
        roots.append(root / plan["sources"])
    out = []
    for r in roots:
        for pkg in ("routines", "beans"):
            if (r / pkg).is_dir():
                out.append((r, pkg))
    return out


def find_studio_lib(studio: Path, pattern: str):
    found = sorted(studio.glob("plugins/*/lib/" + pattern)) + sorted(
        studio.glob("configuration/.m2/repository/**/" + pattern)
    )
    return found[0] if found else None


def collect_libs(root: Path, proj: Path, plan, lib: Path, origins, rebuilt_routines: bool):
    """Every library jar into `lib/`, by file name; the first place that has it wins."""
    seen = {}

    def add(jar: Path, origin: str, why: str):
        if jar.name in seen:
            return
        shutil.copy2(jar, lib / jar.name)
        seen[jar.name] = jar
        origins.append({"jar": jar.name, "sha256": sha256(jar), "from": origin, "why": why})

    for jar in sorted(proj.glob("temp/lib/*.jar")):
        add(jar, f"the project: {jar.relative_to(proj)}", "the project's own library folder")
    if not rebuilt_routines:
        for jar in sorted(proj.glob("poms/code/*/target/*.jar")):
            add(jar, f"the project: {jar.relative_to(proj)}", "the project's routines or beans, built by the Studio")
    for run_sh in sorted(proj.rglob("*_run.sh")):
        for jar in sorted((run_sh.parent.parent / "lib").glob("*.jar")):
            add(jar, f"a «Build Job» export: {jar.relative_to(proj)}", "a library the export ships")
    if plan.get("project_libs"):
        for jar in sorted(root.glob(plan["project_libs"] + "/*.jar")):
            add(jar, f"the project: {jar.relative_to(root)}", "a library folder the plan names")
    wanted = plan.get("studio_libs", [])
    studio = os.environ.get("EKOS_TALEND_STUDIO", "")
    if wanted and not studio:
        raise SystemExit("the plan names Studio libraries: set EKOS_TALEND_STUDIO to the Talend Studio install")
    for pattern in wanted:
        found = find_studio_lib(Path(studio), pattern)
        if not found:
            raise SystemExit(f"no {pattern} under {studio}")
        add(found, "Talend Studio: " + str(found.relative_to(studio)), "a library the job's pom names that the project does not hold")
    locked = read_lock()
    cache = Path(os.environ.get("EKOS_TALEND_LIBS", str(Path.home() / ".cache" / "ekos-talend-libs")))
    for coord in plan.get("libs", []):
        if coord not in locked:
            raise SystemExit(f"`{coord}` is not in talend-libs.lock")
        entry = locked[coord]
        jar = cache / entry["file"]
        if not jar.is_file() or sha256(jar) != entry["sha256"]:
            raise SystemExit(f"{jar}: missing or not the locked file; run fetch-libs.sh")
        add(jar, f"Maven Central: {coord}", "a library the project takes from its system (talend-libs.lock)")
    return seen


def read_lock():
    """`talend-libs.lock`: `group:artifact:version sha256` per line."""
    out = {}
    lock = HERE / "talend-libs.lock"
    if not lock.is_file():
        return out
    for line in lock.read_text("utf-8").splitlines():
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        coord, digest = line.split()
        _group, artifact, version = coord.split(":")
        out[coord] = {"sha256": digest, "file": f"{artifact}-{version}.jar"}
    return out


def zip_dir(dest: Path, trees):
    """A jar of each (directory, prefix) given, files sorted, no timestamps from the disk."""
    written = set()
    with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED) as z:
        for base, prefix in trees:
            top = base / prefix if prefix else base
            if not top.exists():
                continue
            for f in sorted(top.rglob("*")):
                if f.is_file() and f.relative_to(base).as_posix() not in written:
                    written.add(f.relative_to(base).as_posix())
                    info = zipfile.ZipInfo(f.relative_to(base).as_posix(), (1980, 1, 1, 0, 0, 0))
                    info.compress_type = zipfile.ZIP_DEFLATED
                    z.writestr(info, f.read_bytes())


def library_jar(classes: Path, taken, dest: Path):
    """Every compiled class outside the jobs' and the routines' packages, as one jar."""
    with zipfile.ZipFile(dest, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(classes.rglob("*")):
            rel = f.relative_to(classes).as_posix()
            if f.is_file() and not any(rel == t or rel.startswith(t + "/") for t in taken):
                info = zipfile.ZipInfo(rel, (1980, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                z.writestr(info, f.read_bytes())


def javac(work: Path, release: str):
    """Every `.java` under `work/src` compiled into `work/classes`, offline, as the caller's user."""
    sources = sorted(p.relative_to(work).as_posix() for p in (work / "src").rglob("*.java"))
    (work / "sources.txt").write_text("\n".join(sources) + "\n", "utf-8")
    (work / "classes").mkdir(exist_ok=True)
    args = [
        "docker", "run", "--rm", "--network", "none", "--cap-drop", "ALL",
        "--security-opt", "no-new-privileges", "--user", f"{os.getuid()}:{os.getgid()}",
        "-v", f"{work}:/work", "-w", "/work", "-e", "HOME=/tmp", JDK_IMAGE,
        "javac", "-nowarn", "-proc:none", "-encoding", "UTF-8", "--release", release,
        "-cp", "lib/*", "-d", "classes", "@sources.txt",
    ]
    r = subprocess.run(args, capture_output=True, text=True)
    (work / "javac.log").write_text(r.stdout + r.stderr, "utf-8")
    errors = [line for line in (r.stdout + r.stderr).splitlines() if ": error:" in line]
    return r.returncode, errors


def build(root: Path, plan, payload: Path, rebuild: bool = False):
    proj = project_dir(root, plan)
    jobs_dir, lib = payload / "jobs", payload / "lib"
    jobs_dir.mkdir(parents=True, exist_ok=True)
    lib.mkdir(parents=True, exist_ok=True)
    origins, report = [], []
    to_compile = []
    for job in plan["jobs"]:
        jar = None if rebuild else shipped_jar(proj, job)
        if jar:
            path, origin = jar
            shutil.copy2(path, jobs_dir / path.name)
            origins.append({"jar": path.name, "sha256": sha256(path), "from": origin, "why": "the job's own jar"})
            report.append({"job": job, "kind": "built jar", "jar": path.name})
            continue
        classes = None if rebuild else unpackaged_classes(proj, job)
        if classes:
            path, (low, ver) = classes
            name = f"{low}_{ver}.jar"
            zip_dir(jobs_dir / name, [(path, "")])
            origins.append({"jar": name, "from": f"target/classes of {path.parent.parent.name}", "why": "the build compiled the job but did not package it"})
            report.append({"job": job, "kind": "compiled classes", "jar": name})
            continue
        src = generated_sources(proj, root, plan, job)
        if src:
            to_compile.append((job, *src))
            report.append({"job": job, "kind": "generated Java"})
            continue
        report.append({"job": job, "kind": "not built", "why": "only .item files: needs the Studio's code generator"})
    # A job's generated Java names the classes of the jobs it calls (tRunJob runs them in the same
    # JVM): every job of the project is compiled with it, and packaged.
    if to_compile:
        named = {j for j, *_ in to_compile}
        for other in all_generated(proj, root, plan):
            if other[0] not in named:
                to_compile.append(other)
                named.add(other[0])
    routines = routine_sources(proj, root, plan) if to_compile else []
    rebuilt_routines = bool(to_compile) and bool(routines) and (rebuild or not list(proj.glob("poms/code/routines/target/*.jar")))
    collect_libs(root, proj, plan, lib, origins, rebuilt_routines)
    if to_compile:
        with tempfile.TemporaryDirectory(prefix="ekos-talend-build-") as tmp:
            work = Path(tmp)
            (work / "src").mkdir()
            shutil.copytree(lib, work / "lib")
            if rebuilt_routines:
                for base, pkg in routines:
                    shutil.copytree(base / pkg, work / "src" / pkg, dirs_exist_ok=True)
            for _job, base, pkg, _res in to_compile:
                shutil.copytree(base / pkg, work / "src" / pkg, dirs_exist_ok=True)
            # Java the project builds into its own libraries (oVirt: its copy of Talend's lookup
            # library and its termination class), compiled with the jobs.
            for rel in plan.get("library_sources", []):
                shutil.copytree(root / rel, work / "src", dirs_exist_ok=True)
            code, errors = javac(work, str(plan.get("java_release", "8")))
            shutil.copy2(work / "javac.log", payload / "javac.log")
            if code != 0:
                for r in report:
                    if r["kind"] == "generated Java":
                        r.update({"kind": "not built", "why": "javac failed", "errors": errors[:5]})
            else:
                if plan.get("library_sources"):
                    taken = {str(pkg) for _j, _b, pkg, _r in to_compile} | {pkg for _b, pkg in routines}
                    library_jar(work / "classes", taken, lib / "project-libraries-ekos.jar")
                    origins.append({"jar": "project-libraries-ekos.jar", "from": "compiled here from " + ", ".join(plan["library_sources"]), "why": "Java the project builds into its own libraries"})
                if rebuilt_routines:
                    pkgs = sorted({pkg for _b, pkg in routines})
                    zip_dir(lib / "routines-ekos.jar", [(work / "classes", p) for p in pkgs])
                    origins.append({"jar": "routines-ekos.jar", "from": "compiled here from the project's routines sources", "why": "the project ships the routines' Java"})
                for job, _base, pkg, res in to_compile:
                    low, ver = lower_ver(pkg.name)
                    name = f"{low}_{ver}.jar"
                    zip_dir(jobs_dir / name, [(work / "classes", str(pkg)), *res])
                    origins.append({"jar": name, "from": f"compiled here from {pkg}", "why": "the Java the Studio generated, compiled with javac"})
                    for r in report:
                        if r["job"] == job:
                            r["jar"] = name
    (payload / "origins.json").write_text(json.dumps(origins, indent=1) + "\n", "utf-8")
    (payload / "build.json").write_text(json.dumps({"rebuild": rebuild, "jobs": report}, indent=1) + "\n", "utf-8")
    return report


def sql_source(root: Path, plan_dir: Path, rel: str) -> Path:
    """A plan's SQL file: `@plan/<file>` beside the plan (a sandbox setting, such as oVirt's engine
    seed), anything else in the project."""
    return plan_dir / rel[len("@plan/"):] if rel.startswith("@plan/") else root / rel


def copy_project_files(root: Path, plan, dest: Path, plan_dir: Path = Path(".")):
    sql = plan.get("sql", []) + [f for d in plan.get("databases", []) for f in d.get("sql", [])]
    for rel in sql + [i["from"] for i in plan.get("inputs", [])]:
        src, dst = sql_source(root, plan_dir, rel), dest / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        (shutil.copytree if src.is_dir() else shutil.copy2)(src, dst)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if len(args) != 3:
        raise SystemExit("usage: build.py <project-root> <plan.json> <payload-dir> [--rebuild]")
    root, plan_path, payload = (Path(a).resolve() for a in args)
    if payload.exists():
        raise SystemExit(f"{payload} exists: give a new directory")
    plan = json.loads(plan_path.read_text("utf-8"))
    report = build(root, plan, payload, "--rebuild" in sys.argv)
    copy_project_files(root, plan, payload / "project", plan_path.parent)
    shutil.copy2(plan_path, payload / "plan.json")
    for r in report:
        print(f"{r['job']:28} {r['kind']}" + (f": {r['why']}" if "why" in r else ""))


if __name__ == "__main__":
    main()
