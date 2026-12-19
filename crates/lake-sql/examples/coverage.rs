//! What of a pipeline's SQL the native engine has rules for: `cargo run --example coverage -- <dir>…`.
//! Every SELECT of every `.sql` file; what is refused is counted by reason.

use ekos_lakehouse_lake_sql::query;
use std::collections::BTreeMap;
use std::path::Path;

fn files(p: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(dir) = std::fs::read_dir(p) else {
        return;
    };
    for e in dir.flatten().map(|e| e.path()) {
        if e.is_dir() && !e.ends_with("target") && !e.ends_with("gold-duckdb") {
            files(&e, out);
        } else if e.extension().is_some_and(|x| x == "sql") {
            out.push(e);
        }
    }
}

fn main() {
    for dir in std::env::args().skip(1) {
        let mut fs = vec![];
        files(Path::new(&dir), &mut fs);
        let (mut ok, mut skipped) = (0, 0);
        let mut no: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for f in fs {
            let text = std::fs::read_to_string(&f).unwrap_or_default();
            // A load's SELECT, without the statement that stores it.
            let at = text
                .find("SELECT\n")
                .filter(|_| text.contains("\"iceberg\"."));
            let sql = at.map_or(text.as_str(), |i| &text[i..]);
            let sql = sql.trim_end().trim_end_matches("WITH NO DATA");
            if ["ALTER TABLE", "CREATE SCHEMA", "{% macro", "{% test"]
                .iter()
                .any(|k| sql.contains(k))
            {
                skipped += 1;
                continue;
            }
            match query(sql) {
                Ok(_) => ok += 1,
                Err(e) => {
                    let e = e.to_string();
                    let e: String = e.chars().take(110).collect();
                    no.entry(e).or_insert((0, f.display().to_string())).0 += 1;
                }
            }
        }
        let bad: usize = no.values().map(|n| n.0).sum();
        println!(
            "{dir}: {ok} of {} queries have rules; {skipped} files are not queries",
            ok + bad
        );
        let mut no: Vec<_> = no.into_iter().collect();
        no.sort_by_key(|n| std::cmp::Reverse(n.1.0));
        for (why, (n, f)) in no.iter().take(22) {
            println!(
                "  {n:>5}  {why}   e.g. {}",
                f.rsplit('/').next().unwrap_or("")
            );
        }
    }
}
