"""EKOS RFC 0282: the Pentaho sandbox runner's own tests.

    python3 -I -m unittest discover -s scripts/pentaho-sandbox -p 'test_*.py'

The staging tests need nothing; the network test needs Docker and is skipped, saying so, without it.
"""

import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run  # noqa: E402

KTR = """<transformation><info><name>t one</name></info>
<connection><name>dw</name><server>${host}</server><type>H2</type><access>Native</access>
<database>x</database><port>1</port><username/><password>Encrypted 2be98afc86aa7f2e4cb79ce10df90acde</password>
<attributes><attribute><code>PORT_NUMBER</code><attribute>1521</attribute></attribute></attributes></connection>
<connection><name>other</name><server>h</server><type>MYSQL</type><database>y</database><port>3306</port><username>u</username><password>p</password></connection>
<step><name>in</name><type>CsvInput</type><filename>${Internal.Transformation.Filename.Directory}\\files\\a.txt</filename></step>
</transformation>
"""


class Sb:
    user = "ekos"
    password = "secret"


def digest(root: Path):
    return {str(p.relative_to(root)): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(root.rglob("*")) if p.is_file()}


class Staging(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.pkg = self.tmp / "pkg"
        self.pkg.mkdir()
        (self.pkg / "t.ktr").write_text(KTR, "utf-8")

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def test_a_mapped_connection_points_at_the_sandbox_in_the_copy_only(self):
        before = digest(self.pkg)
        plan = {"connections": {"dw": {"engine": "postgres", "database": "dw"}}, "unix_paths": True}
        replaced, defined = run.stage(self.pkg, self.tmp / "stage", plan, Sb())
        self.assertEqual(digest(self.pkg), before)
        text = (self.tmp / "stage" / "t.ktr").read_text("utf-8")
        dw = text[text.index("<name>dw</name>"):text.index("</connection>")]
        for want in ("<server>db-postgres</server>", "<type>POSTGRESQL</type>", "<port>5432</port>",
                     "<database>dw</database>", "<username>ekos</username>", "<password>secret</password>"):
            self.assertIn(want, dw)
        self.assertIn("<attribute>5432</attribute>", dw)
        self.assertIn("<server>h</server>", text)  # an unmapped connection is left as it was
        self.assertIn("/files/a.txt</filename>", text)
        self.assertEqual([r["connection"] for r in replaced], ["dw"])
        self.assertNotIn("password", json.dumps(replaced))
        self.assertEqual(defined, ["dw", "other"])

    def test_a_connection_the_package_does_not_define_refuses_the_run(self):
        plan = {"connections": {"missing": {"engine": "postgres", "database": "m"}}}
        with self.assertRaises(SystemExit) as e:
            run.stage(self.pkg, self.tmp / "stage", plan, Sb())
        self.assertIn("missing", str(e.exception))

    def test_names_map_a_transformation_to_its_path(self):
        self.assertEqual(run.names_of(self.pkg), {"t one": "t.ktr"})

    def test_kettle_log_counts_decide_whether_a_transformation_ran(self):
        log = (
            "2026/12/08 15:00:27 - a - Dispatching started for transformation [a]\n"
            "2026/12/08 15:00:28 - s.0 - Finished processing (I=0, O=0, R=1, W=1, U=0, E=0)\n"
            "2026/12/08 15:00:29 - b - Dispatching started for transformation [b]\n"
            "2026/12/08 15:00:30 - s.0 - Finished processing (I=0, O=0, R=1, W=0, U=0, E=1)\n"
        )
        got = {j["name"]: j["exit"] for j in run.ran(log, {"a": "x/a.ktr"})}
        self.assertEqual(got, {"a": 0, "b": 1})

    def test_a_setup_dump_without_data_keeps_the_schema(self):
        dump = "CREATE TABLE t (a int);\nCOPY t (a) FROM stdin;\n1\n2\n\\.\nCREATE INDEX i ON t (a);\n"
        (self.pkg / "d.sql").write_text(dump, "utf-8")
        text = run.sql_text(self.pkg, {"file": "d.sql", "data": False})
        self.assertEqual(text, "CREATE TABLE t (a int);\nCREATE INDEX i ON t (a);\n")


@unittest.skipUnless(shutil.which("docker"), "skipped: Docker is not installed")
class Network(unittest.TestCase):
    def test_the_sandbox_network_has_no_route_out(self):
        name = "ekos-pdi-test-net"
        subprocess.run(["docker", "network", "rm", name], capture_output=True)
        subprocess.run(["docker", "network", "create", "--internal", name], check=True, capture_output=True)
        try:
            r = subprocess.run(
                ["docker", "run", "--rm", "--network", name, "--cap-drop", "ALL", run.PG_IMAGE,
                 "bash", "-c", "timeout 5 bash -c 'echo > /dev/tcp/1.1.1.1/443' && echo reached || echo refused"],
                capture_output=True, text=True, timeout=120,
            )
            self.assertIn("refused", r.stdout)
        finally:
            subprocess.run(["docker", "network", "rm", name], capture_output=True)


if __name__ == "__main__":
    unittest.main()


class Probes(unittest.TestCase):
    """EKOS RFC 0286: a probe adds a Text file output after one step, in the staged copy."""

    KTR = (
        "<transformation><info><name>p</name></info><order>"
        "<hop><from>a&#x3f;</from><to>b</to><enabled>Y</enabled></hop></order>"
        "<step><name>a&#x3f;</name><type>Dummy</type><distribute>Y</distribute></step>"
        "<step><name>b</name><type>Dummy</type><distribute>Y</distribute></step>"
        "</transformation>"
    )
    PROBE = {"transformation": "t.ktr", "step": "a?", "name": "p1_a",
             "fields": [{"name": "x", "type": "Date"}, {"name": "y", "type": "String"}]}

    def test_a_probe_adds_a_copying_hop_and_an_output(self):
        text, why = run.add_probe(self.KTR, self.PROBE)
        self.assertIsNone(why)
        self.assertIn("<hop><from>a?</from><to>ekos_probe_p1_a</to>", text)
        self.assertIn("<name>/work/probes/p1_a</name>", text)
        self.assertIn("<format>yyyy-MM-dd HH:mm:ss.SSS</format>", text)
        # The probed step now copies its rows to both outputs; the other step is unchanged.
        a = run.STEP.findall(text)[0]
        self.assertIn("<distribute>N</distribute>", a)
        self.assertIn("<step><name>b</name><type>Dummy</type><distribute>Y</distribute>", text)

    def test_a_step_that_distributes_over_several_outputs_is_not_probed(self):
        ktr = self.KTR.replace("</order>", "<hop><from>a&#x3f;</from><to>c</to><enabled>Y</enabled></hop></order>")
        text, why = run.add_probe(ktr, self.PROBE)
        self.assertEqual(text, ktr)
        self.assertIn("distributes", why)
        _, why = run.add_probe(self.KTR, {**self.PROBE, "step": "nope"})
        self.assertIn("no single step", why)

    def test_an_error_hop_is_not_an_output_rows_are_distributed_over(self):
        ktr = self.KTR.replace("</order>", "<hop><from>a&#x3f;</from><to>bad</to><enabled>Y</enabled></hop></order>").replace(
            "</transformation>",
            "<step_error_handling><error><source_step>a&#x3f;</source_step><target_step>bad</target_step>"
            "<is_enabled>Y</is_enabled></error></step_error_handling></transformation>",
        )
        _, why = run.add_probe(ktr, self.PROBE)
        self.assertIsNone(why)

    def test_a_step_that_routes_its_errors_does_not_fail_the_run(self):
        log = (
            "2026/12/09 13:26:06 - t - Dispatching started for transformation [t]\n"
            "2026/12/09 13:26:06 - Check?.0 - Finished processing (I=0, O=0, R=3, W=2, U=0, E=1)\n"
        )
        self.assertEqual(run.ran(log, {})[0]["exit"], 1)
        self.assertEqual(run.ran(log, {}, {"t": {"Check?"}})[0]["exit"], 0)


class MySqlTest(unittest.TestCase):
    """EKOS RFC 0288 Part B: what the MySQL side reads and writes, without a database."""

    def test_pg_csv_keeps_null_apart_from_empty_text(self):
        header, rows = run.parse_pg_csv('"a","b","c"\n"x",,""\n"say ""hi""","1\n2",\n')
        self.assertEqual(header, ["a", "b", "c"])
        self.assertEqual(rows, [["x", None, ""], ['say "hi"', "1\n2", None]])

    def test_a_literal_escapes_what_mysql_reads(self):
        self.assertEqual(run.my_literal(None), "NULL")
        self.assertEqual(run.my_literal("it's a\\b"), "'it\\'s a\\\\b'")

    def test_plan_databases_names_each_engine_once(self):
        plan = {"connections": {
            "ORI_DB": {"engine": "mysql", "database": "marlo"},
            "DES_DB": {"engine": "mysql", "database": "marlo_bi"},
            "PG": {"engine": "postgres", "database": "dw"},
        }}
        self.assertEqual(run.plan_databases(plan), {"marlo": "mysql", "marlo_bi": "mysql", "dw": "postgres"})
        with self.assertRaises(SystemExit):
            run.plan_databases({"connections": {"X": {"engine": "oracle", "database": "o"}}})
        with self.assertRaises(SystemExit):
            run.plan_databases({"connections": {
                "A": {"engine": "mysql", "database": "d"}, "B": {"engine": "postgres", "database": "d"}}})

    def test_setup_sql_runs_where_it_says(self):
        dbs = {"marlo": "mysql", "marlo_bi": "mysql"}
        self.assertEqual(run.sql_targets("create.sql", dbs), ["marlo", "marlo_bi"])
        self.assertEqual(run.sql_targets({"plan_file": "c.sql", "database": "marlo"}, dbs), ["marlo"])
        with self.assertRaises(SystemExit):
            run.sql_targets({"plan_file": "c.sql", "database": "nope"}, dbs)

    def test_a_mysql_connection_is_pointed_at_the_sandbox_mysql(self):
        ktr = (
            "<transformation><info><name>t</name></info><connection><name>ORI_DB</name>"
            "<server>${ORI_HOST}</server><type>MYSQL</type><access>Native</access>"
            "<database>${ORI_DBNAME}</database><port>${ORI_PORT}</port><username>${ORI_USR}</username>"
            "<password>${ORI_PSW}</password><attributes><attribute><code>PORT_NUMBER</code>"
            "<attribute>${ORI_PORT}</attribute></attribute></attributes></connection></transformation>"
        )
        with tempfile.TemporaryDirectory() as d:
            root, dest = Path(d) / "pkg", Path(d) / "stage"
            root.mkdir()
            (root / "t.ktr").write_text(ktr, "utf-8")
            sb = run.Sandbox("img", "x")
            plan = {"connections": {"ORI_DB": {"engine": "mysql", "database": "marlo"}}}
            run.stage(root, dest, plan, sb)
            text = (dest / "t.ktr").read_text("utf-8")
        for want in ("<server>db-mysql</server>", "<type>MYSQL</type>", "<port>3306</port>",
                     "<database>marlo</database>", "<attribute>3306</attribute>"):
            self.assertIn(want, text)
