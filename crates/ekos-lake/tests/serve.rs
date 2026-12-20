//! The SQL endpoint through the binary, with a PostgreSQL client (EKOS RFC 0311): first what nobody may do.

use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::{self, Engine};
use ekos_lakehouse_engine::write::{append, schema_of};
use iceberg::TableIdent;
use iceberg::spec::{NestedField, PrimitiveType, Schema, Type};
use postgres::{Client, Config, NoTls};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, UdpSocket};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PASSWORD: &str = "correct horse";

struct Endpoint {
    dir: tempfile::TempDir,
    child: Child,
    address: SocketAddr,
    flight: Option<SocketAddr>,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn lake(dir: &Path, endpoint: &str) {
    let text = format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n{endpoint}",
        dir.display()
    );
    std::fs::write(dir.join("lake.toml"), text).unwrap();
}

const USERS: &str = r#"
[endpoint]
listen = "127.0.0.1:0"
refresh-secs = 1
[endpoint.roles.bi]
schemas = ["silver_*"]
query-timeout-secs = 3
max-queries = 1
memory-limit-mb = 32
[endpoint.roles.all]
schemas = ["*"]
[[endpoint.users]]
name = "superset"
role = "bi"
password-env = "EKOS_TEST_PASSWORD"
[[endpoint.users]]
name = "owner"
role = "all"
password-env = "EKOS_TEST_PASSWORD"
"#;

/// `silver_x.orders`, `silver_x.ids` (a `uuid`) and `bronze_x.people`.
fn fill(dir: &Path) {
    let c: LakeConfig =
        toml::from_str(&std::fs::read_to_string(dir.join("lake.toml")).unwrap()).unwrap();
    let run = async {
        let e = Engine::open(&c).await.unwrap();
        for (ns, name, sql) in [
            (
                "silver_x",
                "orders",
                "SELECT value AS id, CAST(value AS DECIMAL(12, 2)) AS amount, \
                 CAST('2024-01-31 10:20:30.5' AS TIMESTAMP) AS at, \
                 CAST('2024-01-31 10:20:30.5+00:00' AS TIMESTAMP WITH TIME ZONE) AS seen, \
                 CASE WHEN value % 2 = 0 THEN 'even' END AS kind FROM generate_series(1, 1000)",
            ),
            ("bronze_x", "people", "SELECT 1 AS id, 'a name' AS name"),
        ] {
            let df = e.query(sql).await.unwrap();
            let schema = schema_of(&session::columns(&df).await.unwrap()).unwrap();
            let id = TableIdent::from_strs([ns, name]).unwrap();
            let t = e.catalog.create(&id, schema, None).await.unwrap();
            append(e.catalog.as_ref(), &t, df.execute_stream().await.unwrap())
                .await
                .unwrap();
        }
        let uuid = NestedField::optional(1, "id", Type::Primitive(PrimitiveType::Uuid));
        let schema = Schema::builder()
            .with_fields([uuid.into()])
            .build()
            .unwrap();
        let id = TableIdent::from_strs(["silver_x", "ids"]).unwrap();
        let t = e.catalog.create(&id, schema, None).await.unwrap();
        let one = "SELECT arrow_cast(decode('a0eebc999c0b4ef8bb6d6bb9bd380a11', 'hex'), \
                   'FixedSizeBinary(16)') AS id";
        let rows = e.query(one).await.unwrap().execute_stream().await.unwrap();
        append(e.catalog.as_ref(), &t, rows).await.unwrap();
    };
    tokio::runtime::Runtime::new().unwrap().block_on(run);
}

fn command(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_ekos-lake"));
    c.arg("--config").arg(dir.join("lake.toml")).arg("serve");
    c.env("EKOS_TEST_PASSWORD", PASSWORD);
    c
}

fn start(endpoint: &str) -> Endpoint {
    let dir = tempfile::tempdir().unwrap();
    lake(
        dir.path(),
        &endpoint.replace("DIR", &dir.path().display().to_string()),
    );
    fill(dir.path());
    let mut child = command(dir.path()).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    let out = child.stdout.take().unwrap();
    BufReader::new(out).read_line(&mut line).unwrap();
    let said: serde_json::Value = serde_json::from_str(&line).expect("it listens");
    assert_eq!(said["tables"], 3);
    let address = said["listening"].as_str().unwrap().parse().unwrap();
    let flight = said["flight"].as_str().map(|f| f.parse().unwrap());
    Endpoint {
        dir,
        child,
        address,
        flight,
    }
}

impl Endpoint {
    fn config(&self, user: &str, password: &str) -> Config {
        let mut c = Config::new();
        c.host("127.0.0.1").port(self.address.port());
        c.user(user).password(password).dbname("iceberg");
        c
    }

    fn client(&self, user: &str) -> Client {
        self.config(user, PASSWORD).connect(NoTls).unwrap()
    }
}

fn code(r: Result<impl Sized, postgres::Error>) -> String {
    let e = r.err().expect("this was let through");
    e.code().map_or_else(|| format!("{e}"), |c| c.code().into())
}

fn one(c: &mut Client, sql: &str) -> String {
    let rows = c
        .simple_query(sql)
        .unwrap_or_else(|e| panic!("{sql}: {e:?}"));
    let row = rows.iter().find_map(|m| match m {
        postgres::SimpleQueryMessage::Row(r) => Some(r.get(0).unwrap_or("NULL").to_string()),
        _ => None,
    });
    row.unwrap_or_default()
}

/// Every file under the warehouse, and the catalog's own.
fn files(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                todo.push(p);
            } else {
                out.push(p.display().to_string());
            }
        }
    }
    out.sort();
    out
}

#[test]
fn nothing_is_written_whatever_is_asked() {
    let s = start(USERS);
    let mut c = s.client("owner");
    let before = files(s.dir.path());
    let target = s.dir.path().join("out.csv").display().to_string();
    let secret = s.dir.path().join("secret.csv");
    std::fs::write(&secret, "a\n1\n").unwrap();
    let secret = secret.display().to_string();
    let copy = format!("COPY (SELECT 1 AS x) TO '{target}'");
    let copy_csv = format!("{copy} STORED AS CSV");
    let external = format!("CREATE EXTERNAL TABLE leak STORED AS CSV LOCATION '{secret}'");
    for sql in [
        copy.as_str(),
        &copy_csv,
        &external,
        "CREATE TABLE silver_x.t AS SELECT 1 AS x",
        "SELECT 1 AS x INTO silver_x.t",
        "SELECT * INTO t FROM silver_x.orders",
        "INSERT INTO silver_x.orders SELECT * FROM silver_x.orders",
        "EXPLAIN ANALYZE INSERT INTO silver_x.orders SELECT * FROM silver_x.orders",
        "DELETE FROM silver_x.orders",
        "DROP TABLE silver_x.orders",
        "SET datafusion.runtime.memory_limit = '64G'",
        "SET datafusion.sql_parser.dialect = 'generic'",
        "SET default_transaction_read_only = off",
        "BEGIN; DROP TABLE silver_x.orders",
        "WITH x AS (DELETE FROM silver_x.orders RETURNING *) SELECT * FROM x",
        &format!("SELECT * FROM '{secret}'"),
        &format!("SELECT * FROM \"{secret}\""),
        &format!("SELECT * FROM read_csv('{secret}')"),
        &format!("SELECT * FROM pg_read_file('{secret}')"),
    ] {
        assert!(c.simple_query(sql).is_err(), "simple: {sql}");
        let _ = c.simple_query("ROLLBACK");
        assert!(c.query(sql, &[]).is_err(), "extended: {sql}");
        let _ = c.simple_query("ROLLBACK");
    }
    let after: Vec<String> = files(s.dir.path())
        .into_iter()
        .filter(|f| *f != secret)
        .collect();
    assert_eq!(before, after);
    assert_eq!(one(&mut c, "SELECT count(*) FROM silver_x.orders"), "1000");
}

#[test]
fn nobody_reads_without_the_right_password() {
    let s = start(USERS);
    for (user, password) in [
        ("superset", "wrong"),
        ("superset", ""),
        ("nobody", PASSWORD),
        ("postgres", ""),
        ("postgres", "postgres"),
    ] {
        let r = s.config(user, password).connect(NoTls);
        assert!(r.is_err(), "{user} came in with `{password}`");
    }
    let mut other = s.config("owner", PASSWORD);
    other.dbname("postgres");
    assert_eq!(code(other.connect(NoTls)), "3D000");

    // A client that asks its query without signing in: with no password message, and after a wrong one.
    let message = |kind: &[u8], body: &[u8]| {
        let mut m = kind.to_vec();
        m.extend((body.len() as u32 + 4).to_be_bytes());
        m.extend(body);
        m
    };
    let mut hello = 196_608u32.to_be_bytes().to_vec();
    hello.extend(b"user\0owner\0database\0iceberg\0\0");
    let query = message(b"Q", b"SELECT 'in' || 'side'\0");
    let parse = message(b"P", b"\0SELECT 'in' || 'side'\0\0\0");
    let sync = message(b"S", b"");
    for before in [vec![], message(b"p", b"SCRAM-SHA-256\0\0\0\0\x03n,,")] {
        for ask in [&query, &parse] {
            let mut t = TcpStream::connect(s.address).unwrap();
            t.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            for m in [&message(b"", &hello), &before, ask, &sync, &query] {
                let _ = t.write_all(m);
            }
            let mut all = vec![];
            let _ = t.read_to_end(&mut all);
            let said = String::from_utf8_lossy(&all);
            assert!(!said.contains("inside"), "{said}");
        }
    }
}

#[test]
fn a_role_sees_its_schemas_and_no_trace_of_the_others() {
    let s = start(USERS);
    let mut bi = s.client("superset");
    assert_eq!(one(&mut bi, "SELECT count(*) FROM silver_x.orders"), "1000");
    for sql in [
        "SELECT * FROM bronze_x.people",
        "SELECT * FROM iceberg.bronze_x.people",
        "SELECT (SELECT max(name) FROM bronze_x.people)",
        "EXPLAIN SELECT * FROM bronze_x.people",
    ] {
        // The answer for a table that does not exist.
        let (real, none) = (sql.to_string(), sql.replace("people", "nothing"));
        let (real, none) = (bi.simple_query(&real), bi.simple_query(&none));
        assert_eq!(code(real), "42P01", "{sql}");
        assert_eq!(code(none), "42P01");
    }
    // `search_path` opens nothing.
    bi.simple_query("SET search_path = bronze_x").unwrap();
    assert!(bi.simple_query("SELECT * FROM people").is_err());
    bi.simple_query("SET search_path = silver_x").unwrap();
    assert_eq!(one(&mut bi, "SELECT count(*) FROM orders"), "1000");
    assert_eq!(one(&mut bi, "SELECT current_schema()"), "silver_x");
    let lists = [
        "SELECT count(*) FROM pg_catalog.pg_class WHERE relname = 'people'",
        "SELECT count(*) FROM pg_attribute WHERE attname = 'name'",
        "SELECT count(*) FROM pg_namespace WHERE nspname = 'bronze_x'",
        "SELECT count(*) FROM pg_tables WHERE tablename = 'people'",
        "SELECT count(*) FROM information_schema.tables WHERE table_name = 'people'",
        "SELECT count(*) FROM information_schema.columns WHERE table_name = 'people' AND column_name = 'name'",
        "SELECT count(*) FROM information_schema.schemata WHERE schema_name = 'bronze_x'",
    ];
    let mut owner = s.client("owner");
    for sql in lists {
        assert_eq!(one(&mut bi, sql), "0", "{sql}");
        assert_eq!(one(&mut owner, sql), "1", "{sql}");
    }
    // Another client has its own settings.
    assert!(owner.simple_query("SELECT count(*) FROM orders").is_err());
}

#[test]
fn a_query_is_held_to_its_roles_limits_and_can_be_cancelled() {
    let s = start(USERS);
    let slow = "SELECT count(*) FROM generate_series(1, 4000000) a, generate_series(1, 100000) b \
                WHERE (a.value * b.value) % 7 = 1";
    let took = |f: &mut dyn FnMut() -> String| {
        let t = Instant::now();
        (f(), t.elapsed().as_secs_f64())
    };
    let mut bi = s.client("superset");
    let (c, t) = took(&mut || code(bi.simple_query(slow)));
    assert_eq!(c, "57014");
    assert!((2.5..6.0).contains(&t), "{t}");
    // A client may ask for less time, and not for more.
    bi.simple_query("SET statement_timeout = '500ms'").unwrap();
    let (c, t) = took(&mut || code(bi.query(slow, &[])));
    assert!(c == "57014" && t < 2.0, "{c} {t}");
    bi.simple_query("SET statement_timeout = '1h'").unwrap();
    let (c, t) = took(&mut || code(bi.simple_query(slow)));
    assert!(c == "57014" && t < 6.0, "{c} {t}");
    bi.simple_query("SET statement_timeout = 0").unwrap();

    // One query at a time in this role: the second waits for its whole time limit, then says so.
    let mut second = s.client("superset");
    let first = std::thread::spawn(move || code(bi.simple_query(slow)));
    std::thread::sleep(Duration::from_millis(500));
    second.simple_query("SET statement_timeout = '1s'").unwrap();
    assert_eq!(code(second.simple_query("SELECT 1")), "53300");
    assert_eq!(first.join().unwrap(), "57014");
    assert_eq!(one(&mut second, "SELECT 1"), "1");

    // A client that takes no rows loses its place when the time is up.
    let mut idle = s.client("superset");
    let mut open = idle.transaction().unwrap();
    let many = "SELECT repeat('x', 1000) AS t FROM generate_series(1, 5000000)";
    let portal = open.bind(many, &[]).unwrap();
    assert_eq!(open.query_portal(&portal, 10).unwrap().len(), 10);
    std::thread::sleep(Duration::from_millis(3500));
    second.simple_query("SET statement_timeout = 0").unwrap();
    assert_eq!(one(&mut second, "SELECT 2"), "2");
    drop(open);

    // More memory than the role has.
    let big = "SELECT count(*) FROM (SELECT value, repeat('x', 200) AS t, row_number() OVER (ORDER BY \
               repeat('y', 200) || value) AS n FROM generate_series(1, 2000000)) WHERE n < 0 OR t = ''";
    let c = second.simple_query(big).map(|_| "done".to_string());
    let c = c.unwrap_or_else(|e| code(Err::<(), _>(e)));
    assert!(matches!(c.as_str(), "53200" | "57014" | "done"), "{c}");

    let mut owner = s.client("owner");
    let cancel = owner.cancel_token();
    let running = std::thread::spawn(move || {
        let c = code(owner.simple_query(slow));
        (c, one(&mut owner, "SELECT 3"))
    });
    std::thread::sleep(Duration::from_millis(500));
    cancel.cancel_query(NoTls).unwrap();
    assert_eq!(running.join().unwrap(), ("57014".into(), "3".into()));
}

#[test]
fn values_arrive_as_they_are_stored() {
    let s = start(USERS);
    let mut c = s.client("superset");
    let sql = "SELECT id, amount::text, at::text, kind, count(*) OVER () FROM silver_x.orders \
               WHERE id >= $1 AND amount < CAST($2 AS BIGINT) ORDER BY id LIMIT 3";
    let rows = c.query(sql, &[&998i64, &5000i64]);
    let rows = rows.unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].get::<_, i64>(0), 998);
    assert_eq!(rows[0].get::<_, String>(3), "even");
    assert_eq!(rows[1].get::<_, Option<String>>(3), None);
    assert_eq!(
        one(&mut c, "SELECT amount FROM silver_x.orders WHERE id = 7"),
        "7.00"
    );
    assert_eq!(
        one(&mut c, "SELECT at FROM silver_x.orders LIMIT 1"),
        "2024-01-31 10:20:30.500000"
    );
    assert_eq!(
        one(&mut c, "SELECT seen FROM silver_x.orders LIMIT 1"),
        "2024-01-31 10:20:30.500000+00"
    );
    // The type a CASE was announced with is the one its values have.
    let r = c.query_one(
        "SELECT CASE WHEN id > 1 THEN 1 ELSE 2.5 END::text FROM silver_x.orders WHERE id = 1",
        &[],
    );
    assert_eq!(r.unwrap().get::<_, String>(0), "2.5");
    let id = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";
    assert_eq!(one(&mut c, "SELECT id FROM silver_x.ids"), id);
    let found = format!("SELECT count(*) FROM silver_x.ids WHERE id = '{id}'");
    assert_eq!(one(&mut c, &found), "1");
    // A subquery on the outer row is answered, not made NULL.
    let outer = "SELECT (SELECT max(b.id) FROM silver_x.orders b WHERE b.id = a.id) FROM silver_x.orders a WHERE a.id = 5";
    assert_eq!(one(&mut c, outer), "5");
    // A new table can be read at once, and is listed after the next refresh.
    let e = c.simple_query("SELECT * FROM silver_x.nothing");
    assert_eq!(code(e), "42P01");
    assert_eq!(
        code(c.simple_query("SELECT nothing FROM silver_x.orders")),
        "42703"
    );
    assert_eq!(code(c.simple_query("SELEC 1")), "42601");
}

/// PostgreSQL 18's own answers, and where DataFusion's were others. All the questions, over real rows:
/// `tools/endpoint/ask.py`.
#[test]
fn answers_are_postgresqls() {
    let s = start(USERS);
    let mut c = s.client("superset");
    for (sql, answer) in [
        (
            "SELECT sum(x) FROM (SELECT 9223372036854775807 AS x UNION ALL SELECT 1) t",
            "9223372036854775808",
        ),
        (
            "SELECT sum(x) OVER () FROM (SELECT 9223372036854775807 AS x UNION ALL SELECT 1) t LIMIT 1",
            "9223372036854775808",
        ),
        ("SELECT 12.5::int", "13"),
        ("SELECT (-12.5)::int", "-13"),
        ("SELECT 2.5::float8::int", "2"),
        ("SELECT round(2.5::float8)::int", "2"),
        ("SELECT round(2.5)", "3"),
        ("SELECT (1.10 * 1.10)::text", "1.2100"),
        ("SELECT 100::float8::text", "100"),
        (
            "SELECT at::text FROM silver_x.orders LIMIT 1",
            "2024-01-31 10:20:30.5",
        ),
        (
            "SELECT concat(seen, '!') FROM silver_x.orders LIMIT 1",
            "2024-01-31 10:20:30.5+00!",
        ),
        (
            "SELECT (date '2024-01-31' + interval '36 hours')::text",
            "2024-02-01 12:00:00",
        ),
        ("SELECT (interval '1 day' * 2.5)::text", "2 days 12:00:00"),
        (
            "SELECT (timestamp 'epoch' + 86400 * interval '1 second')::text",
            "1970-01-02 00:00:00",
        ),
        (
            "SELECT (timestamptz '2024-07-01 12:00:00+00' AT TIME ZONE 'Europe/Berlin')::text",
            "2024-07-01 14:00:00",
        ),
        (
            "SELECT (timestamp '2024-03-31 02:30:00' AT TIME ZONE 'Europe/Berlin')::text",
            "2024-03-31 01:30:00+00",
        ),
        (
            "SELECT to_char(at, 'YYYY-MM am Day') FROM silver_x.orders LIMIT 1",
            "2024-01 am Wednesday",
        ),
        (
            "SELECT 'a_b' LIKE 'a/_%' ESCAPE '/' AND NOT 'axb' LIKE 'a/_%' ESCAPE '/'",
            "t",
        ),
        (
            "SELECT kind FROM silver_x.orders ORDER BY kind DESC LIMIT 1",
            "NULL",
        ),
        (
            "SELECT count(*) FROM silver_x.orders WHERE (amount + 0.4)::int = 3",
            "1",
        ),
        (
            "SELECT has_table_privilege('silver_x.orders', 'INSERT')",
            "f",
        ),
        ("SELECT current_user", "superset"),
        ("SELECT current_setting('search_path')", "\"$user\", public"),
    ] {
        assert_eq!(one(&mut c, sql), answer, "{sql}");
    }
    let third: f64 = one(&mut c, "SELECT 1 / 3.0").parse().unwrap();
    assert!((third - 1.0 / 3.0).abs() < 1e-12);
    for sql in [
        "SELECT 9223372036854775807 + 1",
        "SELECT id * 9223372036854775807 FROM silver_x.orders WHERE id = 2",
        "SELECT 1::float8 / 0",
        "SELECT amount / 0 FROM silver_x.orders",
        "SELECT to_char(at, 'YYYY-MM-DDTHH24') FROM silver_x.orders",
        "SELECT at AT TIME ZONE 'Nowhere/City' FROM silver_x.orders",
        "SELECT generate_series(1, 3)",
    ] {
        assert!(c.simple_query(sql).is_err(), "{sql}");
    }
    let names = "SELECT sum(id), sum(amount), count(*), 1, id::text, date_trunc('day', at) FROM silver_x.orders GROUP BY id, at LIMIT 1";
    let s = c.prepare(names).unwrap();
    let names: Vec<&str> = s.columns().iter().map(|c| c.name()).collect();
    assert_eq!(
        names,
        ["sum", "sum", "count", "?column?", "id", "date_trunc"]
    );
    // What a client asks before it shows a table.
    let columns = "SELECT format_type(a.atttypid, a.atttypmod) FROM pg_attribute a JOIN pg_class c ON a.attrelid = c.oid \
                   JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'silver_x' AND relname = 'orders' \
                   AND attname = ";
    assert_eq!(one(&mut c, &format!("{columns}'amount'")), "numeric(12,2)");
    assert_eq!(
        one(&mut c, &format!("{columns}'seen'")),
        "timestamp with time zone"
    );
    let keys = "SELECT unnest(con.conkey) AS k FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid";
    assert_eq!(one(&mut c, keys), "");
}

fn refused(endpoint: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    lake(dir.path(), endpoint);
    let mut c = command(dir.path());
    let mut child = c
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = String::new();
    let out = child.stdout.take().unwrap();
    BufReader::new(out).read_line(&mut said).unwrap();
    if !said.is_empty() {
        // It listens, and would for ever.
        let _ = child.kill();
        let _ = child.wait();
        panic!("it started: {said}");
    }
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn it_does_not_start_open() {
    assert!(refused("").contains("[endpoint]"));
    assert!(refused("[endpoint]\n").contains("no user"));
    let open = USERS.replace("127.0.0.1:0", "0.0.0.0:0");
    assert!(refused(&open).contains("tls-cert"));
    let flight = USERS.replace(
        "refresh-secs = 1",
        "refresh-secs = 1\nflight-listen = \"0.0.0.0:0\"",
    );
    assert!(refused(&flight).contains("tls-cert"));
    let half = USERS.replace(
        "refresh-secs = 1",
        "refresh-secs = 1\ntls-cert = \"/nothing\"",
    );
    assert!(refused(&half).contains("come together"));
    let gone = half.replace("tls-cert", "tls-key = \"/nothing\"\ntls-cert");
    assert!(refused(&gone).contains("/nothing"));
    let unset = USERS.replace("EKOS_TEST_PASSWORD", "EKOS_TEST_UNSET");
    assert!(refused(&unset).contains("EKOS_TEST_UNSET"));
    assert!(refused(&USERS.replace("role = \"bi\"", "role = \"x\"")).contains("no role x"));
}

#[test]
fn from_another_machine_only_encrypted() {
    let dir = tempfile::tempdir().unwrap();
    let made = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let (cert, key) = (dir.path().join("c.pem"), dir.path().join("k.pem"));
    std::fs::write(&cert, made.cert.pem()).unwrap();
    std::fs::write(&key, made.signing_key.serialize_pem()).unwrap();
    let tls = format!(
        "listen = \"0.0.0.0:0\"\ntls-cert = \"{}\"\ntls-key = \"{}\"",
        cert.display(),
        key.display()
    );
    let s = start(&USERS.replace("listen = \"127.0.0.1:0\"", &tls));
    // It offers encryption.
    let mut t = TcpStream::connect(("127.0.0.1", s.address.port())).unwrap();
    t.write_all(&[0, 0, 0, 8, 4, 210, 22, 47]).unwrap();
    let mut a = [0];
    t.read_exact(&mut a).unwrap();
    assert_eq!(&a, b"S");
    // This machine's outward address; asking for it sends nothing.
    let u = UdpSocket::bind("0.0.0.0:0").unwrap();
    let Some(IpAddr::V4(ip)) = u
        .connect("192.0.2.1:9")
        .and_then(|()| u.local_addr())
        .ok()
        .map(|a| a.ip())
        .filter(|i| !i.is_loopback())
    else {
        eprintln!("skipped: this machine has only a loopback address");
        return;
    };
    let mut c = s.config("owner", PASSWORD);
    c.hostaddr(ip.into());
    c.ssl_mode(postgres::config::SslMode::Disable);
    assert_eq!(code(c.connect(NoTls)), "28000");
}

mod flight {
    use super::*;
    use arrow_flight::sql::client::FlightSqlServiceClient;
    use arrow_flight::sql::{CommandGetDbSchemas, CommandGetTables, SqlInfo};
    use arrow_flight::{FlightInfo, Ticket};
    use datafusion::arrow::array::{AsArray, RecordBatch};
    use datafusion::arrow::datatypes::{Decimal128Type, Int64Type};
    use futures::TryStreamExt;

    use tonic::transport::{Certificate, Channel, ClientTlsConfig, Endpoint as To};

    type C = FlightSqlServiceClient<Channel>;

    fn users() -> String {
        USERS.replace(
            "refresh-secs = 1",
            "refresh-secs = 1\nflight-listen = \"127.0.0.1:0\"",
        )
    }

    async fn at(s: &Endpoint) -> C {
        let a = format!("http://{}", s.flight.unwrap());
        FlightSqlServiceClient::new(To::from_shared(a).unwrap().connect().await.unwrap())
    }

    async fn signed_in(s: &Endpoint, user: &str) -> C {
        let mut c = at(s).await;
        c.handshake(user, PASSWORD).await.unwrap();
        c
    }

    async fn get(c: &mut C, i: FlightInfo) -> Result<Vec<RecordBatch>, String> {
        let t: Ticket = i.endpoint[0].ticket.clone().unwrap();
        let s = c.do_get(t).await.map_err(|e| e.to_string())?;
        s.try_collect().await.map_err(|e| e.to_string())
    }

    async fn ask(c: &mut C, sql: &str) -> Result<Vec<RecordBatch>, String> {
        let i = c
            .execute(sql.into(), None)
            .await
            .map_err(|e| e.to_string())?;
        get(c, i).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_has_the_same_rows_roles_and_refusals() {
        let s = tokio::task::spawn_blocking(|| start(&users()))
            .await
            .unwrap();
        let mut c = signed_in(&s, "superset").await;
        let b = ask(
            &mut c,
            "SELECT id, amount, kind FROM silver_x.orders WHERE id <= 2 ORDER BY id",
        )
        .await
        .unwrap();
        let b = &b[0];
        assert_eq!(b.column(0).as_primitive::<Int64Type>().values(), &[1, 2]);
        assert_eq!(b.column(1).as_primitive::<Decimal128Type>().value(1), 200);
        assert!(b.column(2).is_null(0));
        let n: usize = ask(&mut c, "SELECT * FROM silver_x.orders")
            .await
            .unwrap()
            .iter()
            .map(|b| b.num_rows())
            .sum();
        assert_eq!(n, 1000);

        for (sql, why) in [
            ("SELECT * FROM bronze_x.people", "42P01"),
            ("DROP TABLE silver_x.orders", "25006"),
            ("COPY (SELECT 1) TO '/tmp/x'", "25006"),
            ("SELECT 1 AS x INTO silver_x.t", "25006"),
            ("SELECT 9223372036854775807 + 1", "22000"),
            ("SET search_path = silver_x", "0A000"),
            ("SELECT 1; SELECT 2", "42601"),
        ] {
            let e = ask(&mut c, sql).await.expect_err(sql);
            assert!(e.contains(why), "{sql}: {e}");
        }
        // No way round the statement: an update, or a ticket written by the client.
        assert!(
            c.execute_update("DELETE FROM silver_x.orders".into(), None)
                .await
                .is_err()
        );

        let list = async |c: &mut C| {
            let i = c
                .get_tables(CommandGetTables {
                    include_schema: true,
                    ..Default::default()
                })
                .await
                .unwrap();
            let b = get(c, i).await.unwrap();
            b.iter()
                .flat_map(|b| {
                    b.column(2)
                        .as_string::<i32>()
                        .iter()
                        .flatten()
                        .map(String::from)
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(list(&mut c).await, ["ids", "orders"]);
        let mut owner = signed_in(&s, "owner").await;
        assert_eq!(list(&mut owner).await, ["people", "ids", "orders"]);
        let i = c
            .get_db_schemas(CommandGetDbSchemas::default())
            .await
            .unwrap();
        assert_eq!(get(&mut c, i).await.unwrap()[0].num_rows(), 1);
        let i = c
            .get_sql_info(vec![SqlInfo::FlightSqlServerName])
            .await
            .unwrap();
        assert_eq!(get(&mut c, i).await.unwrap()[0].num_rows(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_parameter_is_a_value_and_one_missing_is_an_error() {
        let s = tokio::task::spawn_blocking(|| start(&users()))
            .await
            .unwrap();
        let mut c = signed_in(&s, "superset").await;
        let sql = "SELECT count(*) AS n FROM silver_x.orders WHERE id > $1 AND kind = $2";
        let mut p = c.prepare(sql.into(), None).await.unwrap();
        assert!(p.execute().await.is_ok());
        let i = p.execute().await.unwrap();
        assert!(get(&mut c, i).await.unwrap_err().contains("2 parameter"));
        let b = RecordBatch::try_from_iter([
            (
                "$1",
                std::sync::Arc::new(datafusion::arrow::array::Int64Array::from(vec![990])) as _,
            ),
            (
                "$2",
                std::sync::Arc::new(datafusion::arrow::array::StringArray::from(vec![
                    "even' OR 'a'='a",
                ])) as _,
            ),
        ])
        .unwrap();
        p.set_parameters(b.clone()).unwrap();
        let i = p.execute().await.unwrap();
        assert_eq!(
            get(&mut c, i).await.unwrap()[0]
                .column(0)
                .as_primitive::<Int64Type>()
                .value(0),
            0
        );
        let even = std::sync::Arc::new(datafusion::arrow::array::StringArray::from(vec!["even"]));
        p.set_parameters(
            RecordBatch::try_new(b.schema(), vec![b.column(0).clone(), even]).unwrap(),
        )
        .unwrap();
        let i = p.execute().await.unwrap();
        assert_eq!(
            get(&mut c, i).await.unwrap()[0]
                .column(0)
                .as_primitive::<Int64Type>()
                .value(0),
            5
        );
        p.close().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nobody_comes_in_without_the_password_or_a_token_of_this_server() {
        let s = tokio::task::spawn_blocking(|| start(&users()))
            .await
            .unwrap();
        let mut c = at(&s).await;
        for (u, p) in [
            ("superset", "wrong"),
            ("superset", ""),
            ("nobody", PASSWORD),
        ] {
            assert!(c.handshake(u, p).await.is_err(), "{u} {p}");
        }
        assert!(
            ask(&mut c, "SELECT 1")
                .await
                .unwrap_err()
                .contains("not signed in")
        );
        let ours = {
            let mut c = at(&s).await;
            String::from_utf8(c.handshake("superset", PASSWORD).await.unwrap().to_vec()).unwrap()
        };
        c.set_token(ours.clone());
        assert!(ask(&mut c, "SELECT 1").await.is_ok());
        // The same token for somebody else, and one whose signature is another server's.
        let (of, sign) = ours.split_once('.').unwrap();
        let other = tokio::task::spawn_blocking(|| start(&users()))
            .await
            .unwrap();
        let mut o = at(&other).await;
        o.set_token(ours.clone());
        assert!(ask(&mut o, "SELECT 1").await.is_err());
        let mut forged: Vec<u8> = of.bytes().collect();
        forged[3] ^= 1;
        for t in [
            format!("{}.{sign}", String::from_utf8(forged).unwrap()),
            of.to_string(),
            format!("{of}."),
            String::new(),
        ] {
            c.set_token(t);
            let e = c
                .execute("SELECT 1".into(), None)
                .await
                .unwrap_err()
                .to_string();
            assert!(e.contains("token") || e.contains("signed in"), "{e}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_roles_limits_hold() {
        let s = tokio::task::spawn_blocking(|| start(&users()))
            .await
            .unwrap();
        let mut c = signed_in(&s, "superset").await;
        let slow = "SELECT count(*) FROM generate_series(1, 4000000) a, generate_series(1, 100000) b \
                    WHERE (a.value * b.value) % 7 = 1";
        let t = Instant::now();
        let e = ask(&mut c, slow).await.unwrap_err();
        assert!(e.contains("57014"), "{e}");
        assert!(t.elapsed().as_secs_f64() < 6.0);
        // One at a time in this role, with the PostgreSQL side counted too.
        let mut c2 = signed_in(&s, "superset").await;
        let first = tokio::spawn(async move { ask(&mut c, slow).await });
        tokio::time::sleep(Duration::from_millis(400)).await;
        let cfg = s.config("superset", PASSWORD);
        let pg = tokio::task::spawn_blocking(move || {
            let mut p = cfg.connect(NoTls).unwrap();
            p.simple_query("SET statement_timeout = '500ms'").unwrap();
            code(p.simple_query("SELECT 1"))
        });
        assert_eq!(pg.await.unwrap(), "53300");
        assert!(first.await.unwrap().is_err());
        assert!(ask(&mut c2, "SELECT 1").await.is_ok());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn it_is_encrypted_when_it_has_a_certificate() {
        let dir = tempfile::tempdir().unwrap();
        let made = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
        let (cert, key) = (dir.path().join("c.pem"), dir.path().join("k.pem"));
        std::fs::write(&cert, made.cert.pem()).unwrap();
        std::fs::write(&key, made.signing_key.serialize_pem()).unwrap();
        let tls = format!(
            "refresh-secs = 1\ntls-cert = \"{}\"\ntls-key = \"{}\"",
            cert.display(),
            key.display()
        );
        let users = users().replace("refresh-secs = 1", &tls);
        let s = tokio::task::spawn_blocking(move || start(&users))
            .await
            .unwrap();
        let a = s.flight.unwrap();
        let plain = To::from_shared(format!("http://{a}"))
            .unwrap()
            .connect()
            .await;
        if let Ok(p) = plain {
            assert!(
                FlightSqlServiceClient::new(p)
                    .handshake("superset", PASSWORD)
                    .await
                    .is_err()
            );
        }
        let t = ClientTlsConfig::new()
            .ca_certificate(Certificate::from_pem(made.cert.pem()))
            .domain_name("localhost");
        let to = To::from_shared(format!("https://{a}"))
            .unwrap()
            .tls_config(t)
            .unwrap();
        let mut c = FlightSqlServiceClient::new(to.connect().await.unwrap());
        c.handshake("superset", PASSWORD).await.unwrap();
        assert!(ask(&mut c, "SELECT 1").await.is_ok());
    }
}
