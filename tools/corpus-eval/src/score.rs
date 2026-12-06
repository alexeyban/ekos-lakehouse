//! One project's numbers: what the scoreboard holds and `compare` reads.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Models of one layer or rule: how many, and how many are enabled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Count {
    pub total: usize,
    pub enabled: usize,
}

/// What `dbt parse` said of the generated package.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DbtParse {
    Pass,
    Fail(String),
    /// Not run: no dbt with the Trino adapter, or no package to parse.
    #[default]
    Skipped,
}

impl DbtParse {
    pub fn passed(&self) -> bool {
        matches!(self, DbtParse::Pass)
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The counts of one project (a Talend project or a Pentaho package). Counts, folded reasons and
/// table names only: the corpora are not ours to quote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Score {
    /// Talend: jobs (latest versions); Pentaho: transformations and jobs.
    pub jobs: usize,
    /// Talend: components of those jobs; Pentaho: steps.
    pub components: usize,
    /// What the reader counted and did not read, by kind.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub not_read: BTreeMap<String, usize>,
    /// Reader diagnostics, by code (Pentaho's have no code: `all`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub diagnostics: BTreeMap<String, usize>,
    /// `exact` / `rewritten` / `gap` over the translation report's components or steps.
    pub fidelity: BTreeMap<String, usize>,
    /// `exact + rewritten`.
    pub translated: usize,
    /// Pentaho: gaps that are not a cascade of another gap (`rootcause`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_cause: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub root_cause_types: Vec<(String, usize)>,
    /// Folded gap reasons, the most frequent first: root causes for Pentaho, every gap for Talend.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gap_reasons: Vec<(String, usize)>,
    /// Models per layer.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<String, Count>,
    /// Talend: models per idiom (rule).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, Count>,
    /// Disabled models whose reason is a gate (Trino parse, anti-invention, Java text, scope).
    #[serde(skip_serializing_if = "is_zero")]
    pub gate_hits: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub questions: usize,
    pub dbt_parse: DbtParse,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panic: Option<String>,
}

impl Score {
    pub fn enabled_models(&self) -> usize {
        self.models.values().map(|c| c.enabled).sum()
    }
}

/// The `n` largest entries, ties by key, so the order never depends on a map's.
pub fn top(m: BTreeMap<String, usize>, n: usize) -> Vec<(String, usize)> {
    let mut v: Vec<_> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}

/// The reasons a gate gives when it disables a model.
pub const GATES: [&str; 4] = [
    "does not parse as Trino",
    "anti-invention",
    "Java text left",
    "(scope)",
];
