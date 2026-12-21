//! The differences that were looked at and are allowed. An entry says why, and who agreed; one that nobody
//! has agreed to is reported as waiting, and one that matches nothing fails the run.

use serde::Deserialize;
use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A column's values differ by nature: when it was loaded. Whether it is NULL is still compared.
    Values,
    /// The table's definition differs: a type, NOT NULL, the partitions.
    Definition,
    /// The rows differ.
    Rows,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub kind: Kind,
    /// `schema.table`, with `*` for any text.
    pub table: String,
    /// For `values`.
    pub column: Option<String>,
    pub reason: String,
    /// The person who agreed. Never filled in by a program.
    pub reviewer: Option<String>,
    #[serde(skip)]
    pub used: Cell<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accepted {
    #[serde(default, rename = "difference")]
    pub entries: Vec<Entry>,
}

impl Accepted {
    pub fn find(&self, kind: Kind, table: &str, column: Option<&str>) -> Option<&Entry> {
        self.entries.iter().find(|e| {
            e.kind == kind
                && like(&e.table, table)
                && e.column.as_deref().is_none_or(|c| Some(c) == column)
        })
    }

    pub fn unused(&self) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.used.get() == 0).collect()
    }
}

impl Entry {
    pub fn hit(&self) {
        self.used.set(self.used.get() + 1);
    }
}

/// `*` is any text, everything else is itself.
pub fn like(pattern: &str, text: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == text,
        Some((head, rest)) => text.strip_prefix(head).is_some_and(|t| {
            rest.is_empty() || (0..=t.len()).any(|i| t.is_char_boundary(i) && like(rest, &t[i..]))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_star_is_any_text() {
        assert!(like("silver_*.*_history", "silver_public.customer_history"));
        assert!(!like("silver_*.*_history", "silver_public.customer"));
        assert!(like("*", "a.b") && like("a.b", "a.b") && !like("a.b", "a.bc"));
    }

    #[test]
    fn an_entry_without_a_reason_is_refused_and_one_nobody_agreed_to_is_read() {
        let ok =
            "[[difference]]\nkind = \"values\"\ntable = \"*\"\ncolumn = \"x\"\nreason = \"r\"\n";
        let a: Accepted = toml::from_str(ok).unwrap();
        assert!(
            a.find(Kind::Values, "s.t", Some("x"))
                .unwrap()
                .reviewer
                .is_none()
        );
        assert!(a.find(Kind::Values, "s.t", Some("y")).is_none());
        assert!(a.find(Kind::Rows, "s.t", None).is_none());
        assert_eq!(a.unused().len(), 1);
        assert!(toml::from_str::<Accepted>(&ok.replace("reason = \"r\"\n", "")).is_err());
    }
}
