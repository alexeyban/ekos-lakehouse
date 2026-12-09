//! EKOS RFC 0280 by execution: a source query run in its own engine returns what its Trino
//! rewrite returns on the same rows. Opt-in: `EKOS_RFC0280_TRINO_URL`, a Trino with the catalogs
//! `memory`, `mysql`, `sqlserver` and `postgresql`, the last three on throwaway servers (MySQL 8.4,
//! SQL Server 2022, PostgreSQL 16; the database `rfc0280` in each). Skipped, saying so, when unset.
//!
//! The source side runs through Trino's `system.query` table function, which hands the text to
//! the source engine unchanged: the engine's own semantics, not Trino's. The rows are loaded into
//! each engine through Trino, then copied to `memory` for the rewritten side.
//!
//! ```sh
//! docker network create rfc0280
//! docker run -d --name rfc0280-mysql --network rfc0280 -e MYSQL_ROOT_PASSWORD=… -e MYSQL_DATABASE=rfc0280 mysql:8.4
//! docker run -d --name rfc0280-mssql --network rfc0280 -e ACCEPT_EULA=Y -e MSSQL_SA_PASSWORD=… mcr.microsoft.com/mssql/server:2022-latest
//! #   then CREATE DATABASE rfc0280 with sqlcmd
//! docker run -d --name rfc0280-pg --network rfc0280 -e POSTGRES_PASSWORD=… -e POSTGRES_DB=rfc0280 postgres:16
//! docker run -d --name rfc0280-trino --network rfc0280 -p 127.0.0.1:58280:8080 -v <catalogs>:/etc/trino/catalog:ro trinodb/trino:483
//! EKOS_RFC0280_TRINO_URL=http://127.0.0.1:58280 cargo test -p ekos-lakehouse-etl-dbt --test source_sql_live
//! ```
//!
//! Oracle is not among them: its rows are reported «not run», never passed.

use ekos_lakehouse_etl_dbt::source_sql::to_trino;
use ekos_lakehouse_etl_expr::Gap;
use ekos_lakehouse_etl_rel::SqlEngine;
use ekos_lakehouse_trino::{Client, Connection};
use serde_json::Value;
use sqlparser::ast::ObjectName;

/// What the two runs must show.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Expect {
    /// The rewrite returns the source engine's rows.
    Same,
    /// They differ: the evidence for a note or a question, not a pass.
    Differs,
    /// The walker refuses it: an earlier run of this test showed the results differ.
    Refused,
}

const ROWS: &str = "(1, 7, 2, 'abc', 'x', DECIMAL '1.50'), \
                    (2, 1, 3, 'ABC', NULL, NULL), \
                    (3, NULL, 4, '', 'y ', DECIMAL '2.25'), \
                    (4, 5, NULL, NULL, 'Z', DECIMAL '0.10'), \
                    (5, 2, 2, 'q', concat('q', chr(9)), DECIMAL '3.00')";

/// (engine, Trino catalog, its schema, cases).
/// An engine, its Trino catalog and schema, and its cases.
type EngineCases = (
    SqlEngine,
    &'static str,
    &'static str,
    Vec<(&'static str, Expect)>,
);

fn cases() -> Vec<EngineCases> {
    use Expect::*;
    vec![
        (
            SqlEngine::MySql,
            "mysql",
            "rfc0280",
            vec![
                ("SELECT `id`, IFNULL(a, 0) AS a FROM rfc0280.t", Same),
                (
                    "SELECT id, IF(a > 3, 'big', \"small\") AS size FROM rfc0280.t",
                    Same,
                ),
                ("SELECT id, CHAR_LENGTH(s) AS n FROM rfc0280.t", Same),
                (
                    "SELECT id, CHAR_LENGTH(RTRIM(s2)) AS n, LTRIM(s2) AS l FROM rfc0280.t",
                    Same,
                ),
                ("SELECT id, INSTR(s, 'b') AS p FROM rfc0280.t", Refused),
                (
                    "SELECT x.id FROM rfc0280.t x JOIN rfc0280.t y ON x.a <=> y.a",
                    Same,
                ),
                ("SELECT id, a / 2.0 AS h FROM rfc0280.t", Refused),
                ("SELECT id, a / 3.0 AS h FROM rfc0280.t", Refused),
                ("SELECT id, CONCAT(s, s2) AS c FROM rfc0280.t", Same),
                // EKOS RFC 0286: MySQL prints a number as text in CONCAT.
                (
                    "SELECT id, CONCAT(id, '-', a, '-', d) AS c FROM rfc0280.t",
                    Same,
                ),
                ("SELECT b, count(*) AS n FROM rfc0280.t GROUP BY b", Same),
                ("SELECT id, a / b AS q FROM rfc0280.t", Refused),
                // EKOS RFC 0286: group_concat, every form the corpus uses.
                (
                    "SELECT b, GROUP_CONCAT(s ORDER BY id SEPARATOR '|') AS g FROM rfc0280.t GROUP BY b",
                    Same,
                ),
                (
                    "SELECT b, GROUP_CONCAT(DISTINCT a ORDER BY a SEPARATOR ', ') AS g FROM rfc0280.t GROUP BY b",
                    Same,
                ),
                (
                    "SELECT GROUP_CONCAT(a, '-', s ORDER BY id) AS g FROM rfc0280.t",
                    Same,
                ),
                (
                    "SELECT b, GROUP_CONCAT(d ORDER BY id) AS g FROM rfc0280.t GROUP BY b",
                    Same,
                ),
                (
                    "SELECT GROUP_CONCAT(CONCAT(id, ':', s2) ORDER BY id SEPARATOR ';') AS g FROM rfc0280.t",
                    Same,
                ),
                // MySQL orders text without regard to case: the collation note's evidence.
                (
                    "SELECT GROUP_CONCAT(s2 ORDER BY s2) AS g FROM rfc0280.t",
                    Differs,
                ),
                ("SELECT id FROM rfc0280.t WHERE s = 'abc'", Differs),
                (
                    "SELECT t.id, k.label FROM rfc0280.t JOIN rfc0280.k ON t.s = k.s",
                    Differs,
                ),
            ],
        ),
        (
            SqlEngine::SqlServer,
            "sqlserver",
            "dbo",
            vec![
                (
                    "SELECT TOP 2 [id], ISNULL(a, 0) AS a FROM [dbo].[t] ORDER BY id",
                    Same,
                ),
                ("SELECT id, LEN(s2) AS n FROM t", Same),
                (
                    "SELECT id, LEN(RTRIM(s2)) AS n, LTRIM(s2) AS l FROM t",
                    Same,
                ),
                ("SELECT id, CONVERT(VARCHAR(10), a) AS v FROM t", Same),
                ("SELECT id, CONVERT(INT, d) AS i FROM t", Refused),
                ("SELECT id, CAST(d AS INT) AS i FROM t", Refused),
                ("SELECT id, a + 1 AS n, a / b AS q FROM t", Same),
                ("SELECT id FROM t WHERE s = N'abc'", Differs),
            ],
        ),
        (
            SqlEngine::Postgres,
            "postgresql",
            "public",
            vec![
                ("SELECT id, concat(s, s2) AS c FROM t", Same),
                (
                    "SELECT id, greatest(a, b) AS g, least(a, b) AS l FROM t",
                    Refused,
                ),
                ("SELECT id, s || s2 AS c FROM t", Same),
                (
                    "SELECT id, length(rtrim(s2)) AS n, ltrim(s2) AS l FROM t",
                    Same,
                ),
                ("SELECT id, a / b AS q, a::numeric AS n FROM t", Same),
                ("SELECT id FROM t WHERE s = 'abc'", Same),
            ],
        ),
    ]
}

/// A cell compared by value: numbers as numbers (engines print decimals with their own scale).
fn cell(v: &Value) -> String {
    let num = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse::<f64>().ok(),
        _ => None,
    };
    match (v, num) {
        (Value::Null, _) => "NULL".into(),
        (_, Some(f)) => format!("{f:.6}"),
        (Value::String(s), None) => format!("'{s}'"),
        (other, None) => other.to_string(),
    }
}

fn rows(trino: &Client, sql: &str) -> Result<Vec<String>, String> {
    let r = trino.execute(sql).map_err(|e| format!("{e}\n{sql}"))?;
    let mut out: Vec<String> = r
        .rows
        .iter()
        .map(|row| row.iter().map(cell).collect::<Vec<_>>().join(" | "))
        .collect();
    out.sort();
    Ok(out)
}

fn load(trino: &Client, catalog: &str, schema: &str) {
    for (table, ddl, values) in [
        (
            "t",
            "(id integer, a integer, b integer, s varchar(20), s2 varchar(20), d decimal(10,2))",
            ROWS,
        ),
        (
            "k",
            "(s varchar(20), label varchar(20))",
            "('ABC', 'upper'), ('xyz', 'other')",
        ),
    ] {
        let name = format!("{catalog}.{schema}.{table}");
        trino
            .execute(&format!("DROP TABLE IF EXISTS {name}"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        trino
            .execute(&format!("CREATE TABLE {name} {ddl}"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        trino
            .execute(&format!("INSERT INTO {name} VALUES {values}"))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn rewrites_return_what_the_source_engine_returns() {
    let Ok(url) = std::env::var("EKOS_RFC0280_TRINO_URL") else {
        eprintln!("skipped: EKOS_RFC0280_TRINO_URL is not set");
        return;
    };
    let trino = Client::new(Connection {
        base_url: url,
        user: "ekos".into(),
        catalog: Some("memory".into()),
        schema: None,
    })
    .expect("client");
    trino
        .execute("CREATE SCHEMA IF NOT EXISTS memory.rfc0280")
        .unwrap();
    load(&trino, "memory", "rfc0280");
    let resolve =
        |n: &ObjectName| -> Result<String, Gap> { Ok(n.0.last().unwrap().value.to_lowercase()) };
    let mut failures = Vec::new();
    for (engine, catalog, schema, cases) in cases() {
        load(&trino, catalog, schema);
        for (sql, expect) in cases {
            let rewritten = match (to_trino(&engine, sql, &resolve), expect) {
                (Ok(r), Expect::Same | Expect::Differs) => r.sql,
                (Err(g), Expect::Refused) => {
                    eprintln!("{:<10} refused  {sql}: {g}", engine.label());
                    continue;
                }
                (Ok(r), Expect::Refused) => {
                    failures.push(format!("{} `{sql}`: rewritten: {}", engine.label(), r.sql));
                    continue;
                }
                (Err(g), _) => {
                    failures.push(format!("{} `{sql}`: refused: {g}", engine.label()));
                    continue;
                }
            };
            let mut trino_sql = rewritten;
            for t in ["t", "k"] {
                trino_sql = trino_sql.replace(
                    &format!("{{{{ ref('{t}') }}}}"),
                    &format!("memory.rfc0280.{t}"),
                );
            }
            let native = format!(
                "SELECT * FROM TABLE({catalog}.system.query(query => '{}'))",
                sql.replace('\'', "''")
            );
            let (src, got) = match (rows(&trino, &native), rows(&trino, &trino_sql)) {
                (Ok(a), Ok(b)) => (a, b),
                (a, b) => {
                    failures.push(format!(
                        "{} `{sql}`: did not run: {:?} / {:?}",
                        engine.label(),
                        a.err(),
                        b.err()
                    ));
                    continue;
                }
            };
            let same = src == got;
            eprintln!(
                "{:<10} {:<8} {sql}\n           source  {src:?}\n           trino   {got:?}",
                engine.label(),
                if same { "same" } else { "DIFFERS" }
            );
            if same != (expect == Expect::Same) {
                failures.push(format!(
                    "{} `{sql}`: expected {expect:?}\n  source {src:?}\n  trino  {got:?}\n  rewrite {trino_sql}",
                    engine.label()
                ));
            }
        }
    }
    eprintln!("Oracle: not run (no Oracle server in this test)");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
