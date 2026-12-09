//! The `dbt parse` gate: a translation, inside the dbt project a real run deploys, must parse.
//!
//! The project is what `lakehouse generate` writes for the plan — silver's `dbt_project.yml`,
//! profile, macros, generic tests and silver models (`ekos_lakehouse_silver::files`) — plus the
//! translation's files. No stub stands in for a missing model, group or macro: what dbt refuses
//! here, it refuses in a customer's repository.

use crate::score::DbtParse;
use ekos_lakehouse_bronze::plan::Plan;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long one `dbt parse` may take.
const TIMEOUT: Duration = Duration::from_secs(600);

/// Every file of the pipeline repository a run would deploy, by path under the repository.
pub fn assemble(plan: &Plan, translation: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    // The pipeline repository a run deploys: bronze's files (the lock, the Dagster definitions)
    // and silver's dbt project, then the translation (EKOS RFC 0285: its orchestration manifest
    // and `dagster/etl.py` sit beside them).
    let mut files = ekos_lakehouse_bronze::render::files(plan);
    let (silver, _) =
        ekos_lakehouse_silver::files(plan, &ekos_lakehouse_silver::SilverSettings::default());
    files.extend(silver);
    for (path, text) in translation {
        files.insert(path.clone(), text.clone());
    }
    files
}

/// Write `files` under `dir`. A path that would leave `dir` is refused.
pub fn write(dir: &Path, files: &BTreeMap<String, String>) -> anyhow::Result<()> {
    for (path, text) in files {
        let rel = Path::new(path);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            anyhow::bail!("`{path}` leaves the project directory");
        }
        let f = dir.join(rel);
        if let Some(parent) = f.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(f, text)?;
    }
    Ok(())
}

/// The dbt to run: `EKOS_DBT` (a path to a dbt executable), else `dbt` on `PATH` — and only when
/// it has the Trino adapter. `Err` says why there is none.
pub fn find() -> Result<PathBuf, String> {
    let dbt = std::env::var_os("EKOS_DBT").map_or_else(|| PathBuf::from("dbt"), PathBuf::from);
    let out = Command::new(&dbt)
        .arg("--version")
        .env("DBT_SEND_ANONYMOUS_USAGE_STATS", "false")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| {
            format!(
                "no dbt (`{}`: {e}); set EKOS_DBT to a dbt with dbt-trino",
                dbt.display()
            )
        })?;
    let text = String::from_utf8_lossy(&out.stdout);
    if text.lines().any(|l| l.trim_start().starts_with("- trino:")) {
        Ok(dbt)
    } else {
        Err(format!(
            "`{}` has no Trino adapter; set EKOS_DBT to a dbt with dbt-trino",
            dbt.display()
        ))
    }
}

/// What dbt printed after «Encountered an error:», without timestamps and colours, cut short.
fn error_summary(output: &str) -> String {
    let lines: Vec<String> = output
        .lines()
        .map(strip_noise)
        .filter(|l| !l.is_empty())
        .collect();
    let start = lines
        .iter()
        .position(|l| l.contains("Encountered an error"))
        .map_or(0, |i| i + 1);
    // Log lines interleaved with the error (the Trino driver's keyring notice, dbt's deprecation
    // summary) are not the error, and change with versions: left out.
    let picked: Vec<&str> = lines[start..]
        .iter()
        .map(String::as_str)
        .filter(|l| {
            !(l.starts_with("INFO:") || l.starts_with("WARNING:") || l.starts_with("[WARNING]"))
        })
        .take(2)
        .collect();
    let text = if picked.is_empty() {
        "dbt parse failed without a message".to_string()
    } else {
        picked.join(" | ")
    };
    text.chars().take(240).collect()
}

/// Drop ANSI colour codes and dbt's leading `HH:MM:SS` stamp.
fn strip_noise(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    let t = out.trim();
    let stamped = t.len() > 8
        && t.as_bytes()[2] == b':'
        && t.as_bytes()[5] == b':'
        && t[..8].bytes().all(|b| b.is_ascii_digit() || b == b':');
    if stamped {
        t[8..].trim().to_string()
    } else {
        t.to_string()
    }
}

/// `dbt parse` of the project under `repo/dbt`. Never connects: parsing needs no warehouse.
pub fn parse(dbt: &Path, repo: &Path) -> DbtParse {
    let project = repo.join("dbt");
    if !project.join("dbt_project.yml").is_file() {
        return DbtParse::Fail("no dbt/dbt_project.yml".into());
    }
    let child = Command::new(dbt)
        .args([
            "parse",
            "--no-partial-parse",
            "--no-use-colors",
            "--profiles-dir",
        ])
        .arg(&project)
        .arg("--project-dir")
        .arg(&project)
        .env("DBT_SEND_ANONYMOUS_USAGE_STATS", "false")
        .env("DO_NOT_TRACK", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return DbtParse::Fail(format!("cannot start dbt: {e}")),
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return DbtParse::Fail(format!("dbt parse took more than {}s", TIMEOUT.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => return DbtParse::Fail(format!("waiting for dbt: {e}")),
        }
    }
    match child.wait_with_output() {
        Ok(out) if out.status.success() => DbtParse::Pass,
        Ok(out) => {
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            DbtParse::Fail(error_summary(&text))
        }
        Err(e) => DbtParse::Fail(format!("reading dbt's output: {e}")),
    }
}

/// Assemble, write to a fresh temporary directory, parse, clean up.
pub fn check(dbt: &Path, plan: &Plan, translation: &BTreeMap<String, String>) -> DbtParse {
    let dir = match tempfile::tempdir() {
        Ok(d) => d,
        Err(e) => return DbtParse::Fail(format!("temporary directory: {e}")),
    };
    if let Err(e) = write(dir.path(), &assemble(plan, translation)) {
        return DbtParse::Fail(e.to_string());
    }
    parse(dbt, dir.path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_error_is_what_follows_encountered_an_error() {
        let out = "\u{1b}[0m11:48:41  Running with dbt=1.11.0\n\
                   \u{1b}[0m11:48:41  [\u{1b}[31mERROR\u{1b}[0m]: Encountered an error:\n\
                   Compilation Error\nINFO:trino.auth:keyring module not found.\n  Invalid group 'gold', expected one of []\n\
                   [WARNING][DeprecationsSummary]: Deprecated functionality\n";
        assert_eq!(
            error_summary(out),
            "Compilation Error | Invalid group 'gold', expected one of []"
        );
    }

    #[test]
    fn a_path_outside_the_project_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = BTreeMap::new();
        files.insert("../escape.sql".to_string(), "select 1".to_string());
        assert!(write(dir.path(), &files).is_err());
    }

    #[test]
    fn the_skeleton_is_the_lakehouse_s_own() {
        let plan = ekos_lakehouse_bronze::plan::plan(&[], &Default::default());
        let files = assemble(&plan, &BTreeMap::new());
        assert!(files["dbt/dbt_project.yml"].contains("name: ekos_lakehouse"));
        assert!(files.contains_key("dbt/tests/generic/ekos_unique_combination.sql"));
        assert!(files.contains_key("dbt/macros/generate_schema_name.sql"));
    }
}
