"""EKOS RFC 0284: the Talend Linux runner's own tests.

    python3 -I -m unittest discover -s scripts/talend-sandbox -p 'test_*.py'

The payload, placement and comparison tests need nothing; the compile and sandbox tests need
Docker and the images `eclipse-temurin:17-jdk` and `postgres:16`, and are skipped, saying so,
without them.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build  # noqa: E402
import compare_runs  # noqa: E402
import run  # noqa: E402


def jar(path: Path, entries):
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w") as z:
        for name in entries:
            z.writestr(name, b"x")


def has_images():
    if not shutil.which("docker"):
        return False
    for image in (build.JDK_IMAGE, run.PG_IMAGE):
        if subprocess.run(["docker", "image", "inspect", image], capture_output=True).returncode != 0:
            return False
    return True


class Payload(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp())
        self.proj = self.root / "P"
        # A Studio 8 build: a job's jar beside the classpath jar Maven also writes.
        jar(self.proj / "poms/jobs/process/a/jone_0.1/target/jone_0_1.jar", ["p/jone_0_1/JOne.class"])
        jar(self.proj / "poms/jobs/process/a/jone_0.1/target/classpath.jar", ["META-INF/MANIFEST.MF"])
        # A job the build compiled but did not package.
        cls = self.proj / "poms/jobs/process/a/jtwo_0.2/target/classes/p/jtwo_0_2/JTwo.class"
        cls.parent.mkdir(parents=True)
        cls.write_bytes(b"x")
        # A «Build Job» export.
        jar(self.proj / "export/JThree/jthree_1_0.jar", ["p/jthree_1_0/JThree.class"])
        (self.proj / "export/JThree/JThree_run.sh").write_text("#!/bin/sh\n", "utf-8")
        jar(self.proj / "export/lib/talendcsv.jar", ["a"])
        jar(self.proj / "temp/lib/postgresql.jar", ["b"])
        self.plan = {"project": "P", "package": "p", "jobs": ["jOne", "jTwo", "JThree", "jFour"]}

    def tearDown(self):
        shutil.rmtree(self.root)

    def test_each_job_comes_from_the_first_input_that_has_it(self):
        out = self.root / "payload"
        report = build.build(self.root, self.plan, out)
        kinds = {r["job"]: r["kind"] for r in report}
        self.assertEqual(kinds, {"jOne": "built jar", "jTwo": "compiled classes", "JThree": "built jar", "jFour": "not built"})
        self.assertEqual(sorted(p.name for p in (out / "jobs").iterdir()), ["jone_0_1.jar", "jthree_1_0.jar", "jtwo_0_2.jar"])
        self.assertEqual(sorted(p.name for p in (out / "lib").iterdir()), ["postgresql.jar", "talendcsv.jar"])
        with zipfile.ZipFile(out / "jobs" / "jtwo_0_2.jar") as z:
            self.assertEqual(z.namelist(), ["p/jtwo_0_2/JTwo.class"])
        four = next(r for r in report if r["job"] == "jFour")
        self.assertIn("code generator", four["why"])
        origins = json.loads((out / "origins.json").read_text("utf-8"))
        self.assertTrue(all("from" in o and "why" in o for o in origins))

    def test_a_library_from_the_lock_must_be_in_the_cache_with_its_digest(self):
        plan = dict(self.plan, libs=["org.example:nothing:1.0"])
        with self.assertRaises(SystemExit) as e:
            build.build(self.root, plan, self.root / "payload")
        self.assertIn("talend-libs.lock", str(e.exception))

    def test_a_version_suffix_is_cut_in_either_form(self):
        self.assertEqual(build.lower_ver("jodscategorie_0.1"), ("jodscategorie", "0_1"))
        self.assertEqual(build.lower_ver("historyetl_4_5"), ("historyetl", "4_5"))
        self.assertIsNone(build.lower_ver("routines"))


class Placement(unittest.TestCase):
    def test_a_windows_path_is_placed_under_the_working_directory(self):
        work, mounts = Path("/w"), []
        host, seen = run.place("C:/PROJET/IN/{run_day}", "20261209", work, mounts)
        self.assertEqual(host, Path("/w/C:/PROJET/IN/20261209"))
        self.assertEqual(seen, "/work/C:/PROJET/IN/20261209")
        self.assertEqual(mounts, [])

    def test_a_linux_path_is_mounted_where_the_job_looks(self):
        work, mounts = Path("/w"), []
        host, seen = run.place("/data/in", "20261209", work, mounts)
        self.assertEqual(seen, "/data/in")
        self.assertEqual(mounts, [(str(host), "/data/in")])

    def test_a_later_runs_inputs_carry_the_plans_edits(self):
        root, rd = Path(tempfile.mkdtemp()), Path(tempfile.mkdtemp())
        try:
            (root / "in").mkdir()
            (root / "in" / "a.csv").write_bytes(b"K|V\r\n1|x\r\n")
            plan = {"inputs": [{"from": "in", "to": "C:/in"}], "runs": [{"name": "r1"}, {"name": "r2", "edits": [
                {"file": "in/a.csv", "replace": ["1|x", "1|y"]}, {"file": "in/a.csv", "append": "2|z"}]}]}
            dirs = run.run_inputs(root, plan, rd / "run")
            self.assertEqual((dirs[0] / "in" / "a.csv").read_bytes(), b"K|V\r\n1|x\r\n")
            self.assertEqual((dirs[1] / "in" / "a.csv").read_bytes(), b"K|V\r\n1|y\r\n2|z\r\n")
        finally:
            shutil.rmtree(root)
            shutil.rmtree(rd)


class Comparison(unittest.TestCase):
    def test_paths_and_the_run_day_are_compared_in_one_form(self):
        linux = compare_runs.normal("/work/C:/PROJET/IN/20261209/a.csv", "20261209")
        vm = compare_runs.normal("C:\\PROJET\\IN\\20261122\\a.csv", "20261122")
        self.assertEqual(linux, vm)
        self.assertEqual(vm, "C:\\PROJET\\IN\\{run_day}\\a.csv")

    def test_a_difference_names_its_column_and_an_ignored_one_is_left_out(self):
        tmp = Path(tempfile.mkdtemp())
        try:
            (tmp / "a.csv").write_text("K,V,T\n1,x,10:00\n2,y,10:00\n", "utf-8")
            (tmp / "b.csv").write_text("K,V,T\n2,y,11:00\n1,z,11:00\n", "utf-8")
            r = compare_runs.compare_table(tmp / "a.csv", tmp / "b.csv", {"t"})
            self.assertEqual((r["status"], r["columns"]), ("differs", ["V"]))
            (tmp / "b.csv").write_text("K,V,T\n2,y,11:00\n1,x,11:00\n", "utf-8")
            self.assertEqual(compare_runs.compare_table(tmp / "a.csv", tmp / "b.csv", {"t"})["status"], "equal")
        finally:
            shutil.rmtree(tmp)


PROBE = """package p.jprobe_0_1;
public class JProbe {
    static void w(String f) throws Exception { java.nio.file.Files.write(java.nio.file.Paths.get(f), "ok".getBytes("UTF-8")); }
    public static void main(String[] args) throws Exception {
        System.out.println("routine " + routines.Probe.twice(21));
        try (java.net.Socket s = new java.net.Socket()) {
            s.connect(new java.net.InetSocketAddress("1.1.1.1", 443), 3000);
            System.out.println("network reached");
        } catch (Exception e) { System.out.println("network refused"); }
        try { w("/payload/x"); System.out.println("payload written"); }
        catch (Exception e) { System.out.println("payload refused"); }
        try { w("/etc/x"); System.out.println("root written"); }
        catch (Exception e) { System.out.println("root refused"); }
        w("C:/out/ok.txt");
        try (java.sql.Connection c = java.sql.DriverManager.getConnection("jdbc:postgresql://localhost:5432/postgres", "postgres", "")) {
            System.out.println("database reached");
        } catch (Exception e) { System.out.println("database " + e.getClass().getSimpleName()); }
    }
}
"""


@unittest.skipUnless(has_images(), "skipped: needs Docker with eclipse-temurin:17-jdk and postgres:16")
class Sandbox(unittest.TestCase):
    def test_a_job_compiled_from_generated_java_runs_with_no_route_out(self):
        tmp = Path(tempfile.mkdtemp())
        sb = run.Sandbox("test" + os.urandom(2).hex())
        try:
            src = tmp / "root/P/poms/jobs/process/jprobe_0.1/src/main/java"
            (src / "p/jprobe_0_1").mkdir(parents=True)
            (src / "p/jprobe_0_1/JProbe.java").write_text(PROBE, "utf-8")
            routines = tmp / "root/P/poms/code/routines/src/main/java/routines"
            routines.mkdir(parents=True)
            (routines / "Probe.java").write_text("package routines; public class Probe { public static int twice(int x) { return 2 * x; } }\n", "utf-8")
            plan = {"project": "P", "package": "p", "jobs": ["JProbe"]}
            payload = tmp / "payload"
            report = build.build(tmp / "root", plan, payload)
            self.assertEqual(report[0]["kind"], "generated Java", (payload / "javac.log").read_text("utf-8"))
            work, logs = tmp / "work", tmp / "logs"
            (work / "C:/out").mkdir(parents=True)
            logs.mkdir()
            sb.start()
            res = run.run_job(sb, plan, payload, work, [], payload / "jobs" / "jprobe_0_1.jar", "JProbe", logs, "r1_01_JProbe", "UTC")
            out = (logs / "r1_01_JProbe.out").read_text("utf-8")
            self.assertEqual(res["exit"], 0, (logs / "r1_01_JProbe.err").read_text("utf-8"))
            for line in ("routine 42", "network refused", "payload refused", "root refused"):
                self.assertIn(line, out)
            # No driver in this payload: the job still reaches the database's port, only by name.
            self.assertIn("database", out)
            self.assertEqual((work / "C:/out/ok.txt").read_text("utf-8"), "ok")
        finally:
            sb.stop()
            shutil.rmtree(tmp)


if __name__ == "__main__":
    unittest.main()
