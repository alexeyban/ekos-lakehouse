//! EKOS RFC 0285: the `ekos_var` macro, run by real dbt on a real Trino, prints what
//! `render_value` says for every kind, and refuses what it refuses. Needs `EKOS_DBT` (a dbt with
//! dbt-trino) and `EKOS_RFC0285_TRINO_URL` (e.g. `http://127.0.0.1:58110`, a throwaway
//! `trinodb/trino`); skipped, saying so, without them.

use ekos_lakehouse_etl_dbt::orchestration::{MACRO, render_value};
use std::process::Command;

fn setup() -> Option<(std::path::PathBuf, String, String)> {
    let (Some(dbt), Some(url)) = (
        std::env::var_os("EKOS_DBT"),
        std::env::var("EKOS_RFC0285_TRINO_URL").ok(),
    ) else {
        eprintln!("skipped: set EKOS_DBT and EKOS_RFC0285_TRINO_URL");
        return None;
    };
    let rest = url.split("://").nth(1)?;
    let (host, port) = rest.trim_end_matches('/').split_once(':')?;
    let dir = std::env::temp_dir().join(format!("ekos-var-live-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("macros")).ok()?;
    std::fs::create_dir_all(dir.join("models")).ok()?;
    std::fs::write(
        dir.join("dbt_project.yml"),
        "name: v\nversion: '1.0.0'\nconfig-version: 2\nprofile: v\n",
    )
    .ok()?;
    std::fs::write(
        dir.join("profiles.yml"),
        format!(
            "v:\n  target: t\n  outputs:\n    t: {{type: trino, method: none, user: ekos, host: {host}, port: {port}, database: system, schema: runtime, threads: 1}}\n"
        ),
    )
    .ok()?;
    std::fs::write(dir.join("macros/ekos_var.sql"), MACRO).ok()?;
    std::fs::write(dir.join("models/m.sql"), "select 1 as x\n").ok()?;
    Some((dir, dbt.to_string_lossy().to_string(), "v".to_string()))
}

/// What dbt prints for `ekos_var('n', kind)` with `value` passed (`None`: nothing passed and no
/// default), or the error line.
fn compiled(
    dir: &std::path::Path,
    dbt: &str,
    kind: &str,
    value: Option<&str>,
) -> Result<String, String> {
    let mut cmd = Command::new(dbt);
    cmd.current_dir(dir)
        .env("DBT_SEND_ANONYMOUS_USAGE_STATS", "false")
        .args(["compile", "--profiles-dir", ".", "--quiet", "--inline"])
        .arg(format!("{{{{ ekos_var('n', '{kind}', none) }}}}"));
    if let Some(v) = value {
        cmd.arg("--vars")
            .arg(serde_json::json!({ "n": v }).to_string());
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        Ok(text.trim().to_string())
    } else {
        Err(text)
    }
}

#[test]
fn the_macro_prints_what_the_rust_rule_prints() {
    let Some((dir, dbt, _)) = setup() else { return };
    let cases: &[(&str, Option<&str>)] = &[
        ("text", Some("O'Neil \\ x")),
        ("text", Some("")),
        ("integer", Some(" 42 ")),
        ("integer", Some("1; drop table t")),
        ("number", Some("-1.5e3")),
        ("number", Some("2.50")),
        ("number", Some("1e")),
        ("timestamp", Some("2026-12-09 10:00:00.123")),
        ("timestamp", Some("2026-12-09")),
        ("timestamp", Some("2026-12-09' OR '1'='1")),
        ("boolean", Some("true")),
        ("boolean", Some("yes")),
        ("integer", None),
    ];
    for (kind, value) in cases {
        let want = render_value("n", kind, *value);
        let got = compiled(&dir, &dbt, kind, *value);
        match (&want, &got) {
            (Ok(w), Ok(g)) => assert_eq!(g, w, "{kind} {value:?}"),
            (Err(_), Err(e)) => {
                assert!(e.contains("ekos_var: `n` must be"), "{kind} {value:?}: {e}")
            }
            _ => panic!("{kind} {value:?}: Rust {want:?}, dbt {got:?}"),
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
