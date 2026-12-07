//! dbt refuses a whole project when an enabled model `ref()`s a disabled one (EKOS RFC 0204
//! amendment, RFC 0278 D1). Both translators disable such readers, round after round, until none
//! is left; this module finds them over a package's files.

use std::collections::{BTreeMap, BTreeSet};

/// The models a model's SQL `ref()`s, in order.
pub fn refs(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = sql;
    while let Some(i) = rest.find("{{ ref('") {
        let after = &rest[i + "{{ ref('".len()..];
        let Some(j) = after.find("') }}") else { break };
        out.push(after[..j].to_string());
        rest = &after[j..];
    }
    out
}

/// A dbt model or snapshot file of a package (`dbt/models/…/x.sql`, `dbt/snapshots/…/x.sql`).
pub fn is_model_file(path: &str) -> bool {
    path.ends_with(".sql")
        && (path.starts_with("dbt/models/") || path.starts_with("dbt/snapshots/"))
}

/// A model's name: its file's stem.
pub fn model_name(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".sql")
}

/// Whether a file defines a node dbt builds: a snapshot block, or a model not `enabled=false`.
pub fn defines_a_node(path: &str, sql: &str) -> bool {
    if path.starts_with("dbt/snapshots/") {
        sql.contains("{% snapshot")
    } else {
        !sql.contains("enabled=false")
    }
}

/// One round: every file that defines a node and reads a package model that defines none, with
/// the first such model it reads, in path order. Call [`reason`] for the text, disable each, and
/// call again until it returns nothing.
pub fn readers_of_disabled(files: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let package: BTreeMap<&str, (&String, &String)> = files
        .iter()
        .filter(|(p, _)| is_model_file(p))
        .map(|(p, sql)| (model_name(p), (p, sql)))
        .collect();
    let disabled: BTreeSet<&str> = package
        .iter()
        .filter(|(_, (p, sql))| !defines_a_node(p, sql))
        .map(|(n, _)| *n)
        .collect();
    files
        .iter()
        .filter(|(p, sql)| is_model_file(p) && defines_a_node(p, sql))
        .filter_map(|(p, sql)| {
            refs(sql)
                .into_iter()
                .find(|r| disabled.contains(r.as_str()))
                .map(|r| (p.clone(), r))
        })
        .collect()
}

/// Why a reader is disabled.
pub fn reason(read: &str) -> String {
    format!("reads `{read}`, which is disabled")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(name: &str, reads: &[&str], enabled: bool) -> (String, String) {
        let cfg = if enabled {
            "{{ config(materialized='table') }}"
        } else {
            "{{ config(enabled=false) }}"
        };
        let from = reads
            .iter()
            .map(|r| format!("SELECT * FROM {{{{ ref('{r}') }}}}"))
            .collect::<Vec<_>>()
            .join(" UNION ALL ");
        (
            format!("dbt/models/gold/p/{name}.sql"),
            format!("{cfg}\n{from}\n"),
        )
    }

    /// Disables as a translator would, returning every (model, read) in order.
    fn run(mut files: BTreeMap<String, String>) -> Vec<(String, String)> {
        let mut out = Vec::new();
        loop {
            let round = readers_of_disabled(&files);
            if round.is_empty() {
                return out;
            }
            for (p, read) in round {
                files.insert(p.clone(), "{{ config(enabled=false) }}\n".into());
                out.push((model_name(&p).to_string(), read));
            }
        }
    }

    #[test]
    fn a_chain_behind_a_disabled_model_is_disabled_to_its_end() {
        let files = BTreeMap::from([
            model("a", &[], false),
            model("b", &["a"], true),
            model("c", &["b"], true),
            model("d", &["silver_x"], true),
        ]);
        assert_eq!(
            run(files),
            vec![("b".into(), "a".into()), ("c".into(), "b".into())]
        );
    }

    #[test]
    fn a_disabled_snapshot_is_a_file_without_its_block() {
        let files = BTreeMap::from([
            (
                "dbt/snapshots/p/s.sql".to_string(),
                "-- DISABLED: not fully translated.\n".to_string(),
            ),
            model("g", &["s"], true),
            (
                "dbt/snapshots/p/t.sql".to_string(),
                "{% snapshot t %}\nSELECT 1\n{% endsnapshot %}\n".to_string(),
            ),
            model("h", &["t"], true),
        ]);
        assert_eq!(run(files), vec![("g".into(), "s".into())]);
    }

    #[test]
    fn a_reader_of_two_disabled_models_names_the_first_it_reads() {
        let files = BTreeMap::from([
            model("a", &[], false),
            model("b", &[], false),
            model("c", &["b", "a"], true),
        ]);
        assert_eq!(run(files), vec![("c".into(), "b".into())]);
        assert_eq!(reason("b"), "reads `b`, which is disabled");
    }
}
