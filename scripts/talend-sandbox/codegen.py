#!/usr/bin/env python3
"""EKOS RFC 0284 §5: generate a Talend project's Java with the Studio's own code generator,
headless, in Docker, with no network.

    codegen.py <talend-project-dir> <out-root> [--lib <jar> …]

Talend Open Studio 8.0.1 has no command-line builder. Its code generator runs without the
workbench, as Talend's own `CodeGenInit` application shows: `docker/verify/talend-codegen` is a
small Eclipse application (`ekos.talend.codegen.generate`) that logs on to the project and calls
`ProcessorUtilities.generateCode` for every job. This script runs it against the owner's Studio
(`EKOS_TALEND_STUDIO`, mounted read-only; its configuration and its code-generator plug-in, which
it writes to, are copies) in `eclipse-temurin:17-jdk` (the Studio's debug plug-in needs a JDK).

The generator refuses a job whose libraries the Studio's library store lacks ("Missing jars"),
and a sandbox cannot download them. `codegen-libs.json` maps each such jar to a pinned file of
`talend-libs.lock` (fetched by `fetch-libs.sh`), placed where the Studio's `MavenUriIndex.xml`
says; `--lib` adds a jar the project builds itself (oVirt's `etltermination.jar`). The generator
checks only that a library is there: no library is compiled into the Java it writes.

<out-root>/<project dir name> is a copy of the project with `poms/` as the Studio writes it (the
Maven layout `build.py` compiles); <out-root>/codegen.json lists every job, generated or not, why.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
BUNDLE_DIR = HERE.parent.parent / "docker" / "verify" / "talend-codegen"
IMAGE = "eclipse-temurin:17-jdk"
TIMEOUT = 3600


def studio_dir() -> Path:
    s = os.environ.get("EKOS_TALEND_STUDIO")
    if not s:
        raise SystemExit("set EKOS_TALEND_STUDIO to the Talend Studio install")
    return Path(s)


def launcher(studio: Path) -> str:
    found = sorted((studio / "plugins").glob("org.eclipse.equinox.launcher_*.jar"))
    if not found:
        raise SystemExit(f"no Equinox launcher under {studio}/plugins")
    return found[0].name


def codegen_plugin(studio: Path) -> str:
    found = sorted(p.name for p in (studio / "plugins").glob("org.talend.designer.codegen_*") if p.is_dir())
    if not found:
        raise SystemExit(f"no code-generator plug-in under {studio}/plugins")
    return found[0]


def technical_label(project: Path) -> str:
    m = re.search(r'technicalLabel="([^"]+)"', (project / "talend.project").read_text("utf-8", "replace"))
    if not m:
        raise SystemExit(f"{project}/talend.project names no technicalLabel")
    return m.group(1)


def lock_file(coord: str) -> Path:
    """A `talend-libs.lock` coordinate's file in the fetch cache, checked against its digest."""
    sys.path.insert(0, str(HERE))
    import build  # noqa: PLC0415

    locked = build.read_lock()
    if coord not in locked:
        raise SystemExit(f"`{coord}` is not in talend-libs.lock")
    cache = Path(os.environ.get("EKOS_TALEND_LIBS", str(Path.home() / ".cache" / "ekos-talend-libs")))
    jar = cache / locked[coord]["file"]
    if not jar.is_file() or build.sha256(jar) != locked[coord]["sha256"]:
        raise SystemExit(f"{jar}: missing or not the locked file; run fetch-libs.sh")
    return jar


def place(conf: Path, index: str, name: str, jar: Path, uri: str = None):
    """`name` at `uri` when given, else where the Studio's index maps it, else Talend's default
    (`org.talend.libraries/<name>/6.0.0`)."""
    m = re.match(r"mvn:([^/]+)/([^/]+)/([^/]+)", uri) if uri else None
    m = m or re.search(r'key="%s" value="mvn:([^/"]+)/([^/"]+)/([^/"]+)' % re.escape(name), index)
    g, a, v = m.groups() if m else ("org.talend.libraries", name[: -len(".jar")], "6.0.0")
    d = conf / ".m2" / "repository" / g.replace(".", "/") / a / v
    d.mkdir(parents=True, exist_ok=True)
    shutil.copy2(jar, d / f"{a}-{v}.jar")
    (d / f"{a}-{v}.pom").write_text(
        '<project xmlns="http://maven.apache.org/POM/4.0.0"><modelVersion>4.0.0</modelVersion>'
        f"<groupId>{g}</groupId><artifactId>{a}</artifactId><version>{v}</version></project>\n",
        "utf-8",
    )
    return f"mvn:{g}/{a}/{v}"


def build_bundle(studio: Path, dest: Path) -> Path:
    env = dict(os.environ, EKOS_TALEND_STUDIO=str(studio))
    r = subprocess.run([str(BUNDLE_DIR / "build.sh"), str(dest)], capture_output=True, text=True, env=env)
    if r.returncode != 0:
        raise SystemExit("building the code-generator bundle failed:\n" + r.stderr[-2000:])
    return Path(r.stdout.strip().splitlines()[-1])


def main():
    argv = sys.argv[1:]
    libs = []
    while "--lib" in argv:
        i = argv.index("--lib")
        libs.append(Path(argv[i + 1]).resolve())
        del argv[i:i + 2]
    if len(argv) != 2:
        raise SystemExit("usage: codegen.py <talend-project-dir> <out-root> [--lib <jar> …]")
    project, out = Path(argv[0]).resolve(), Path(argv[1]).resolve()
    if out.exists():
        raise SystemExit(f"{out} exists: give a new directory")
    studio = studio_dir()
    label = technical_label(project)
    work = Path(tempfile.mkdtemp(prefix="ekos-talend-codegen-"))
    try:
        conf, ws, home, bundle = work / "conf", work / "ws", work / "home", work / "bundle"
        for d in (conf / "org.eclipse.equinox.simpleconfigurator", ws, home, bundle):
            d.mkdir(parents=True)
        shutil.copy2(studio / "configuration" / "config.ini", conf / "config.ini")
        # The Studio's bundle list with absolute paths (its configuration is a copy, elsewhere),
        # and this one bundle more.
        info = (studio / "configuration" / "org.eclipse.equinox.simpleconfigurator" / "bundles.info").read_text("utf-8")
        info = re.sub(r",plugins/", ",file:/studio/plugins/", info)
        jar = build_bundle(studio, bundle)
        info += f"ekos.talend.codegen,0.1.0,file:/bundle/{jar.name},4,false\n"
        (conf / "org.eclipse.equinox.simpleconfigurator" / "bundles.info").write_text(info, "utf-8")
        plugin = codegen_plugin(studio)
        shutil.copytree(studio / "plugins" / plugin, work / "codegen-plugin")

        def studio_run(argument):
            args = [
                "docker", "run", "--rm", "--network", "none", "--cap-drop", "ALL",
                "--security-opt", "no-new-privileges", "--user", f"{os.getuid()}:{os.getgid()}",
                "-e", "HOME=/home", "-v", f"{studio}:/studio:ro",
                "-v", f"{work / 'codegen-plugin'}:/studio/plugins/{plugin}",
                "-v", f"{conf}:/conf", "-v", f"{ws}:/ws", "-v", f"{home}:/home", "-v", f"{bundle}:/bundle:ro",
                IMAGE, "java", "-Xmx2g", "-Dfile.encoding=UTF-8",
                "--add-opens", "java.base/java.lang=ALL-UNNAMED", "--add-opens", "java.base/java.util=ALL-UNNAMED",
                "--add-modules=ALL-SYSTEM", "-Dosgi.install.area=file:/studio/", "-Dosgi.configuration.area=file:/conf/",
                "-jar", f"/studio/plugins/{launcher(studio)}", "-application", "ekos.talend.codegen.generate",
                "-nosplash", "-data", "/ws", "-consoleLog", argument,
            ]
            return subprocess.run(args, capture_output=True, text=True, timeout=TIMEOUT)

        # A first start sets up the configuration and copies the Studio's Maven repository into
        # it, replacing what is there: the libraries are placed after it.
        prime = studio_run("--prime")
        if "primed" not in prime.stdout:
            raise SystemExit("the Studio did not start:\n" + (prime.stdout + prime.stderr)[-3000:])
        # The index the Studio keeps in its configuration (it adds to the install's at start-up).
        index_file = conf / "MavenUriIndex.xml"
        if not index_file.is_file():
            index_file = studio / "configuration" / "MavenUriIndex.xml"
        index = index_file.read_text("utf-8", "replace")
        placed = []
        mapping = json.loads((HERE / "codegen-libs.json").read_text("utf-8"))
        for name, spec in sorted(mapping["jars"].items()):
            uri = place(conf, index, name, lock_file(spec["lock"]), spec.get("as"))
            placed.append({"jar": name, "as": uri, "from": spec["lock"], "why": spec.get("why")})
        for j in libs:
            uri = place(conf, index, j.name, j)
            placed.append({"jar": j.name, "as": uri, "from": str(j), "why": "a library the project builds itself"})
        shutil.copytree(project, ws / label, ignore=shutil.ignore_patterns(".git", "poms"))
        def results(r):
            jobs = []
            for line in r.stdout.splitlines():
                m = re.match(r"^(generated|failed) (\S+) (\S+?)(?:: (.*))?$", line)
                if m:
                    jobs.append({"job": m.group(2), "version": m.group(3), "generated": m.group(1) == "generated", "why": m.group(4)})
            return jobs

        r = studio_run(label)
        jobs = results(r)
        out.mkdir(parents=True)
        (out / "codegen.log").write_text(r.stdout + r.stderr, "utf-8")
        shutil.copytree(project, out / project.name, ignore=shutil.ignore_patterns(".git", "poms"))
        if (ws / label / "poms").is_dir():
            shutil.copytree(ws / label / "poms", out / project.name / "poms")
        report = {
            "about": "EKOS RFC 0284 §5: the Studio's code generator, run headless; one entry per job",
            "studio": str(studio), "plugin": plugin, "image": IMAGE, "exit": r.returncode,
            "libraries_placed": placed, "jobs": jobs,
        }
        (out / "codegen.json").write_text(json.dumps(report, indent=1) + "\n", "utf-8")
        done = sum(j["generated"] for j in jobs)
        print(f"{done} of {len(jobs)} jobs generated → {out / project.name / 'poms'}")
        for j in jobs:
            if not j["generated"]:
                print(f"  {j['job']} {j['version']}: {j['why']}")
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
