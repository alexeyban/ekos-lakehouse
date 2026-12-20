//! A dbt project written for Trino, written for the native engine (EKOS RFC 0310 §3): the same files, the
//! SQL in them translated and laid out to be read. What has no rule is named and left out, never copied as
//! it was: Trino's text would run, and mean something else.

use crate::{Refused, rewritten};
use sqlparser_062::dialect::GenericDialect;
use sqlparser_062::parser::Parser;
use std::collections::BTreeMap;

/// The profile a translated project names, which the runner asks for.
pub const PROFILE: &str = "ekos_lake";

const IF: &str = "{% if is_incremental() %}";
const ELSE: &str = "{% else %}";
const END: &str = "{% endif %}";

/// The lines before the query: comments, blanks and `{{ config(…) }}`.
fn head(text: &str) -> (&str, &str) {
    let mut at = 0;
    loop {
        let rest = &text[at..];
        let blank = rest.len() - rest.trim_start().len();
        let t = rest.trim_start();
        let end = if t.starts_with("--") {
            t.find('\n').map(|i| i + 1)
        } else if t.starts_with("{#") {
            t.find("#}").map(|i| i + 2)
        } else if t
            .strip_prefix("{{")
            .is_some_and(|c| c.trim_start().starts_with("config("))
        {
            crate::jinja::expression_end(t)
        } else {
            None
        };
        match end {
            Some(e) => at += blank + e,
            None => return text.split_at(at + blank),
        }
    }
}

/// `sql` with each incremental test decided one way.
fn decided(sql: &str, incremental: bool) -> Result<String, Refused> {
    let open = || Refused::Unreadable("a Jinja block that does not end".into());
    let mut out = String::new();
    let mut rest = sql;
    while let Some(i) = rest.find(IF) {
        out.push_str(&rest[..i]);
        let (inside, next) = rest[i + IF.len()..].split_once(END).ok_or_else(open)?;
        let (yes, no) = inside.split_once(ELSE).unwrap_or((inside, ""));
        out.push_str(if incremental { yes } else { no });
        rest = next;
    }
    out.push_str(rest);
    Ok(out)
}

/// One query, on lines of its own clauses.
fn laid_out(sql: &str) -> Result<String, Refused> {
    let (text, held) = rewritten(sql)?;
    let q = Parser::parse_sql(&GenericDialect {}, &text)
        .map_err(|e| Refused::Unreadable(e.to_string()))?;
    let [q] = q.as_slice() else {
        return Err(Refused::Unreadable("more than one query".into()));
    };
    Ok(held.put_back(&format!("{q:#}")))
}

fn body(sql: &str) -> Result<String, Refused> {
    let (head, sql) = head(sql);
    let sql = sql.trim().trim_end_matches(';');
    let sql = if sql.contains(IF) {
        let (yes, no) = (
            laid_out(&decided(sql, true)?)?,
            laid_out(&decided(sql, false)?)?,
        );
        format!("{IF}\n{yes}\n{ELSE}\n{no}\n{END}")
    } else {
        laid_out(sql)?
    };
    let head = head.trim_end();
    let gap = if head.is_empty() { "" } else { "\n\n" };
    Ok(format!("{head}{gap}{sql}\n"))
}

/// A model, a singular test, or a file of snapshots.
pub fn file(text: &str) -> Result<String, Refused> {
    const OPEN: &str = "{% snapshot ";
    const CLOSE: &str = "{% endsnapshot %}";
    if !text.contains(OPEN) {
        return body(text);
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(OPEN) {
        let after = &rest[i..];
        let unended = || Refused::Unreadable("a snapshot's block that does not end".into());
        let name = after.find("%}").ok_or_else(unended)? + 2;
        let end = after.find(CLOSE).ok_or_else(unended)?;
        out.push_str(&rest[..i]);
        out.push_str(&after[..name]);
        out.push('\n');
        out.push_str(&body(after.get(name..end).ok_or_else(unended)?)?);
        out.push_str(CLOSE);
        rest = &after[end + CLOSE.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Whether a file of a native project is a query, in each of its branches.
pub fn reads(text: &str) -> Result<(), Refused> {
    let text = match (text.find("{% snapshot "), text.find("{% endsnapshot %}")) {
        (Some(i), Some(j)) if i < j => text[i..j].split_once("%}").map_or("", |t| t.1),
        _ => text,
    };
    for incremental in [true, false] {
        let (sql, _) = crate::jinja::hold(head(&decided(text, incremental)?).1)?;
        let q = Parser::parse_sql(&GenericDialect {}, sql.trim().trim_end_matches(';'))
            .map_err(|e| Refused::Unreadable(e.to_string()))?;
        if !matches!(q.as_slice(), [sqlparser_062::ast::Statement::Query(_)]) {
            return Err(Refused::Unreadable("a file holds one query".into()));
        }
    }
    Ok(())
}

/// What could not be translated: the file, and why.
pub type Left = Vec<(String, Refused)>;

/// The files of a dbt project, by path under it.
pub fn files(all: &BTreeMap<String, String>) -> (BTreeMap<String, String>, Left) {
    let mut out = BTreeMap::new();
    let mut left = vec![];
    for (path, text) in all {
        let name = path.rsplit('/').next().unwrap_or(path);
        // dbt-trino's connection, and a linter for Trino's SQL.
        if matches!(name, "profiles.yml" | ".sqlfluff" | ".sqlfluffignore") {
            continue;
        }
        let of_query = path.ends_with(".sql")
            && !path.starts_with("macros/")
            && !path.starts_with("tests/generic/");
        let new = if of_query {
            match file(text) {
                Ok(t) => t,
                Err(e) => {
                    left.push((path.clone(), e));
                    continue;
                }
            }
        } else if path == "dbt_project.yml" {
            let line = |l: &str| match l.strip_prefix("profile:") {
                Some(_) => format!("profile: {PROFILE}\n"),
                None => format!("{l}\n"),
            };
            text.lines().map(line).collect()
        } else {
            text.clone()
        };
        out.insert(path.clone(), new);
    }
    (out, left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_keeps_its_head_and_reads_well() {
        let t = file(
            "-- Generated.\n{{ config(materialized='table', alias='x') }}\n\nwith b as (select * from {{ source('S', 'T') }})\n\
             select \"ID\", a + 1 as n from b where \"ID\" is distinct from 2 and a = 1\n",
        )
        .unwrap();
        assert_eq!(
            t,
            "-- Generated.\n{{ config(materialized='table', alias='x') }}\n\n\
             WITH b AS (\n  SELECT\n    *\n  FROM\n    {{ source('S', 'T') }}\n)\nSELECT\n  \"id\",\n  \
             ekos_add(a, CAST(1 AS INT)) AS n\nFROM\n  b\nWHERE\n  \"id\" IS DISTINCT FROM CAST(2 AS INT) AND a = 1\n"
        );
    }

    #[test]
    fn a_config_ends_where_its_call_does() {
        for head in [
            "{{ config(meta={'dagster': {'group': 'silver'}}, alias='x') }}",
            "{{ config(alias='a}} )', note=\"it's (\") }}",
            "{{\n  config(\n    tags=['a']\n  )\n}}",
        ] {
            let t = file(&format!("{head}\nselect a from t\n")).unwrap();
            assert_eq!(t, format!("{head}\n\nSELECT\n  a\nFROM\n  t\n"));
        }
        assert!(file("{{ config(alias='x'\nselect a from t\n").is_err());
    }

    #[test]
    fn both_branches_of_an_incremental_model_are_translated() {
        let t = file("select a from t {% if is_incremental() %}where a > 1.5{% else %}where false{% endif %}").unwrap();
        let (yes, no) = t.split_once(ELSE).unwrap();
        assert!(
            yes.starts_with(IF) && yes.contains("a >") && !yes.contains("false"),
            "{t}"
        );
        assert!(no.contains("false") && no.trim_end().ends_with(END), "{t}");
        assert!(file("select a {% for x in y %} from t").is_err());
        let s = file("-- N\n{% snapshot h %}\n{{ config(unique_key='a') }}\nselect \"A\" from t\n{% endsnapshot %}\n").unwrap();
        assert!(s.starts_with("-- N\n{% snapshot h %}\n"), "{s}");
        assert!(
            s.contains("config(unique_key='a')")
                && s.contains("\"a\"")
                && s.contains("{% endsnapshot %}"),
            "{s}"
        );
    }

    #[test]
    fn what_has_no_rule_is_left_out_and_named() {
        let all = BTreeMap::from(
            [
                ("dbt_project.yml", "name: x\nprofile: ekos_lakehouse\n"),
                ("profiles.yml", "type: trino"),
                ("macros/m.sql", "{% macro m() %}{% endmacro %}"),
                ("models/a.sql", "select 1 as a"),
                ("models/b.sql", "select no_such_function(1) as a"),
                ("models/a.yml", "version: 2\n"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string())),
        );
        let (new, left) = files(&all);
        assert_eq!(new["dbt_project.yml"], "name: x\nprofile: ekos_lake\n");
        let names: Vec<&str> = new.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "dbt_project.yml",
                "macros/m.sql",
                "models/a.sql",
                "models/a.yml"
            ]
        );
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].0, "models/b.sql");
    }
}
