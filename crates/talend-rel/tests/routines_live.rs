//! EKOS RFC 0283 C4 by execution: a routine call lowered to SQL returns, in Trino, what the
//! routine's own Java returns on the same values.
//!
//! Opt-in: `EKOS_RFC0283_JAVA=1`, `EKOS_TRINO_URL` (a Trino; only literals are queried) and
//! `EKOS_CORPUS_DIR` (the fetched corpus: the routines are read from it, never vendored). The
//! Java side compiles the corpus's routine sources and a generated `Main` in a throwaway
//! `eclipse-temurin:17-jdk` container with no network, the JVM in UTC as the plan runs jobs.
//!
//! One stand-in: Talend's `routines.system.FastDateParser` is in Talend's runtime jar, not in a
//! project. It is replaced by `SimpleDateFormat`, which is what it returns for the patterns used
//! here (it caches instances per pattern).

use ekos_lakehouse_etl_expr::KType;
use ekos_lakehouse_etl_expr::java::parse_expr;
use ekos_lakehouse_talend_rel::expr::{Scope, lower_parsed};
use ekos_lakehouse_trino::{Client, Connection};
use ekos_talend::Routine;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A call, its columns (`row1.<name>`, with type), and rows of values: the Java literal and
/// the Trino literal of each column, in order.
struct Case {
    call: &'static str,
    columns: &'static [(&'static str, KType, &'static str)],
    rows: Vec<Vec<(&'static str, &'static str)>>,
}

fn ts(java: &'static str, sql: &'static str) -> (&'static str, &'static str) {
    (java, sql)
}

fn cases() -> Vec<Case> {
    let stamps = || {
        vec![
            vec![ts("null", "CAST(NULL AS timestamp(3))")],
            vec![ts(
                "t(\"2020-03-08 02:30:15.123\")",
                "TIMESTAMP '2020-03-08 02:30:15.123'",
            )],
            vec![ts(
                "t(\"1969-12-31 23:59:59.999\")",
                "TIMESTAMP '1969-12-31 23:59:59.999'",
            )],
            vec![ts(
                "t(\"2024-02-29 00:00:00.000\")",
                "TIMESTAMP '2024-02-29 00:00:00.000'",
            )],
            vec![ts(
                "t(\"1900-01-01 12:00:00.500\")",
                "TIMESTAMP '1900-01-01 12:00:00.500'",
            )],
        ]
    };
    let days = |extra: bool| {
        let mut v = vec![
            vec![("0.0", "DOUBLE '0.0'")],
            vec![("1.5", "DOUBLE '1.5'")],
            vec![("-0.5", "DOUBLE '-0.5'")],
            vec![("19326.1830555648", "DOUBLE '19326.1830555648'")],
            vec![("24926.625011999975", "DOUBLE '24926.625011999975'")],
            vec![("24985.53751199995", "DOUBLE '24985.53751199995'")],
            vec![("Double.NaN", "nan()")],
            vec![("null", "CAST(NULL AS double)")],
            // Half a millisecond either side of zero: Math.round rounds half up.
            vec![("5.787037037037037E-9", "DOUBLE '5.787037037037037E-9'")],
            vec![("-5.787037037037037E-9", "DOUBLE '-5.787037037037037E-9'")],
        ];
        if extra {
            v.push(vec![("0.00000578", "DOUBLE '0.00000578'")]);
            v.push(vec![("-0.00000578", "DOUBLE '-0.00000578'")]);
        }
        v
    };
    let texts = || {
        vec![
            vec![("null", "CAST(NULL AS varchar)")],
            vec![("\"\"", "''")],
            vec![("\"2012-01-01T00:00:00Z\"", "'2012-01-01T00:00:00Z'")],
            vec![("\"ZZ-Z\"", "'ZZ-Z'")],
            vec![("\"a.b-c\"", "'a.b-c'")],
        ]
    };
    let date = &[("d", KType::Timestamp, "Date")][..];
    let dbl = &[("t", KType::Number, "Double")][..];
    let txt = &[("s", KType::String, "String")][..];
    vec![
        Case {
            call: "RoutineHistoryETL.startOfDay(row1.d)",
            columns: date,
            rows: stamps(),
        },
        Case {
            call: "RoutineHistoryETL.startOfHour(row1.d)",
            columns: date,
            rows: stamps(),
        },
        Case {
            call: "RoutineHistoryETL.startOfMinute(row1.d)",
            columns: date,
            rows: stamps(),
        },
        Case {
            call: "RoutineHistoryETL.startOfSecond(row1.d)",
            columns: date,
            rows: stamps(),
        },
        Case {
            call: "NetCDFUtils.addDays(\"1950-01-01 00:00:00\", \"yyyy-MM-dd HH:mm:ss\", row1.t)",
            columns: dbl,
            rows: days(false),
        },
        Case {
            call: "NetCDFUtils.addDays(\"01/01/1950 00:00:00\", \"MM/dd/yyyy HH:mm:ss\", row1.t, true)",
            columns: dbl,
            rows: days(true),
        },
        Case {
            call: "StringHandling.EREPLACE(row1.s, \"Z\", \"+0000\")",
            columns: txt,
            rows: texts(),
        },
        Case {
            call: "StringHandling.CHANGE(row1.s, \"-\", \" \")",
            columns: txt,
            rows: texts(),
        },
        Case {
            call: "Mathematical.INT(row1.s)",
            columns: txt,
            rows: vec![
                vec![("\"2026\"", "'2026'")],
                vec![("\"-7\"", "'-7'")],
                vec![("\"0\"", "'0'")],
            ],
        },
        Case {
            call: "Integer.toString(row1.i)",
            columns: &[("i", KType::Integer, "Integer")],
            rows: vec![
                vec![("0", "0")],
                vec![("-5", "-5")],
                vec![("2147483647", "2147483647")],
            ],
        },
    ]
}

/// The routine files of the corpus the cases use: (class, path under the corpus).
const ROUTINES: &[(&str, &str, bool)] = &[
    (
        "RoutineHistoryETL",
        "talend/ovirt-dwh/tos_project/code/routines/RoutineHistoryETL_4.5.item",
        false,
    ),
    (
        "NetCDFUtils",
        "talend/aodn-harvesters/workspace/AUS_CHLA_DB/code/routines/NetCDFUtils_0.1.item",
        false,
    ),
    (
        "StringHandling",
        "talend/aodn-harvesters/workspace/AUS_CHLA_DB/code/routines/system/StringHandling_0.1.item",
        true,
    ),
    (
        "Mathematical",
        "talend/aodn-harvesters/workspace/AUS_CHLA_DB/code/routines/system/Mathematical_0.1.item",
        true,
    ),
];

const FAST_DATE_PARSER: &str = "package routines.system;\n\
public class FastDateParser {\n\
    public static java.text.DateFormat getInstance(String pattern) {\n\
        return new java.text.SimpleDateFormat(pattern);\n\
    }\n\
}\n";

fn java_main(cases: &[Case]) -> String {
    let mut body = String::new();
    for (c, case) in cases.iter().enumerate() {
        for (r, row) in case.rows.iter().enumerate() {
            let mut call = case.call.to_string();
            let mut decls = String::new();
            for ((name, _, jtype), (java, _)) in case.columns.iter().zip(row) {
                decls.push_str(&format!("{jtype} {name} = {java}; "));
                call = call.replace(&format!("row1.{name}"), name);
            }
            body.push_str(&format!(
                "        try {{ {decls}System.out.println(\"{c}\\t{r}\\t\" + show({call})); }} \
                 catch (Throwable e) {{ System.out.println(\"{c}\\t{r}\\tERROR \" + e.getClass().getSimpleName()); }}\n"
            ));
        }
    }
    format!(
        "import routines.*;\nimport java.util.*;\nimport java.text.*;\n\
public class Main {{\n\
    static SimpleDateFormat f() {{ SimpleDateFormat f = new SimpleDateFormat(\"yyyy-MM-dd HH:mm:ss.SSS\"); f.setTimeZone(TimeZone.getTimeZone(\"UTC\")); return f; }}\n\
    static Date t(String s) throws Exception {{ return f().parse(s); }}\n\
    static String show(Object o) {{ if (o == null) return \"NULL\"; if (o instanceof Date) return f().format((Date) o); return o.toString(); }}\n\
    public static void main(String[] a) {{\n{body}    }}\n}}\n"
    )
}

/// Runs the Java side: `case \t row \t value` lines.
fn run_java(work: &Path, corpus: &Path, cases: &[Case]) -> Vec<(usize, usize, String)> {
    let src = work.join("src");
    std::fs::create_dir_all(src.join("routines/system")).unwrap();
    for (class, path, _) in ROUTINES {
        let text =
            std::fs::read_to_string(corpus.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        std::fs::write(src.join(format!("routines/{class}.java")), text).unwrap();
    }
    std::fs::write(
        src.join("routines/system/FastDateParser.java"),
        FAST_DATE_PARSER,
    )
    .unwrap();
    std::fs::write(src.join("Main.java"), java_main(cases)).unwrap();
    let out = Command::new("docker")
        .args(["run", "--rm", "--network", "none", "-v"])
        .arg(format!("{}:/w", src.display()))
        .args([
            "-w",
            "/w",
            "eclipse-temurin:17-jdk",
            "sh",
            "-c",
            "mkdir -p /tmp/c && javac -nowarn -d /tmp/c $(find . -name '*.java') && java -Duser.timezone=UTC -cp /tmp/c Main",
        ])
        .output()
        .expect("docker");
    assert!(
        out.status.success(),
        "java: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some((
                p.next()?.parse().ok()?,
                p.next()?.parse().ok()?,
                p.next()?.to_string(),
            ))
        })
        .collect()
}

fn routines(corpus: &Path) -> Vec<Routine> {
    ROUTINES
        .iter()
        .map(|(class, path, system)| Routine {
            name: (*class).into(),
            version: "0.1".into(),
            path: (*path).into(),
            system: *system,
            source: std::fs::read_to_string(corpus.join(path)).ok(),
            methods: vec![],
        })
        .collect()
}

fn sql_of(case: &Case, routines: &[Routine]) -> (String, Vec<String>) {
    let cols = case.columns;
    let column = |q: &str, c: &str| {
        (q == "row1")
            .then(|| cols.iter().find(|(n, _, _)| *n == c))
            .flatten()
            .map(|(n, t, _)| (ekos_lakehouse_etl_expr::Expr::col(n), *t))
    };
    let none = |_: &str| None;
    let no_ctx = |_: &str| None;
    let no_global = |_: &str| None;
    let no_seq = |_: &str| None;
    let scope = Scope {
        column: &column,
        var: &none,
        context: &no_ctx,
        job: "j",
        global: &no_global,
        routines,
        locale: None,
        sequence: &no_seq,
    };
    let e = parse_expr(case.call).unwrap();
    let (l, _) = lower_parsed(&e, &scope).unwrap_or_else(|g| panic!("{}: {}", case.call, g.reason));
    (l.expr.sql(), l.notes)
}

fn cell(v: &Value) -> String {
    match v {
        Value::Null => "NULL".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

#[test]
fn lowered_routines_return_what_the_java_returns() {
    if std::env::var("EKOS_RFC0283_JAVA").as_deref() != Ok("1") {
        eprintln!("skipped: EKOS_RFC0283_JAVA is not 1");
        return;
    }
    let url = std::env::var("EKOS_TRINO_URL").expect("EKOS_TRINO_URL");
    let corpus = PathBuf::from(std::env::var("EKOS_CORPUS_DIR").expect("EKOS_CORPUS_DIR"));
    let cases = cases();
    let work = std::env::temp_dir().join(format!("rfc0283-java-{}", std::process::id()));
    let java = run_java(&work, &corpus, &cases);
    let _ = std::fs::remove_dir_all(&work);
    let trino = Client::new(Connection {
        base_url: url,
        user: "ekos".into(),
        catalog: None,
        schema: None,
    })
    .unwrap();
    let routines = routines(&corpus);
    let mut failures = Vec::new();
    for (c, case) in cases.iter().enumerate() {
        let (sql, notes) = sql_of(case, &routines);
        let names: Vec<&str> = case.columns.iter().map(|(n, _, _)| *n).collect();
        let values: Vec<String> = case
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                let v: Vec<&str> = row.iter().map(|(_, s)| *s).collect();
                format!("({r}, {})", v.join(", "))
            })
            .collect();
        let q = format!(
            "SELECT r, CAST({sql} AS varchar) FROM (VALUES {}) AS t(r, {}) ORDER BY r",
            values.join(", "),
            names
                .iter()
                .map(|n| format!("\"{n}\""))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let got = trino.execute(&q).unwrap_or_else(|e| panic!("{e}\n{q}"));
        for row in &got.rows {
            let r: usize = cell(&row[0]).parse().unwrap();
            let sql_value = cell(&row[1]);
            let java_value = java
                .iter()
                .find(|(jc, jr, _)| *jc == c && *jr == r)
                .map(|(_, _, v)| v.clone())
                .unwrap_or_default();
            let line = format!("{} row {r}: java {java_value} · sql {sql_value}", case.call);
            println!("{line}");
            if java_value != sql_value {
                failures.push(format!("{line}\n    {sql}\n    notes: {notes:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
