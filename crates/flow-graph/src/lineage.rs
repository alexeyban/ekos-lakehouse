//! The graph against the ledger's lineage (RFC 0312 §3): EKOS compiles the same repository's dbt projects into
//! `Table` objects and `DependsOn` edges, each with the line that says so. The ledger explains an edge; it never
//! defines one. This compares the two: an edge only the graph has, or only the ledger has, is a finding to read.

use crate::{AssetKind, Graph};
use serde::Serialize;
use std::collections::BTreeSet;

/// One end of a ledger edge, as EKOS's dbt analyzer names it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum LedgerRef {
    /// `dbt_kind: model`: a model of the project at `project` (`dbt`, `gold-duckdb`).
    Model { project: String, name: String },
    /// `dbt_kind: source`: table `table` of source `source`.
    Source {
        project: String,
        source: String,
        table: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LedgerEdge {
    /// The model that reads.
    pub from: LedgerRef,
    /// What it reads.
    pub to: LedgerRef,
    /// Where the ledger saw it: `<file>:<line> <text>`.
    pub evidence: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Check {
    /// Edges out of the graph's models (silver, gold, marts).
    pub graph_edges: usize,
    pub ledger_edges: usize,
    pub agreed: usize,
    /// (from, to): the graph has it, the ledger does not.
    pub only_in_graph: Vec<(String, String)>,
    /// (from, to, evidence): the ledger has it, the graph does not.
    pub only_in_ledger: Vec<(String, String, String)>,
    /// Ledger ends that are no asset of the graph, with the edge's evidence.
    pub unresolved: Vec<String>,
}

impl Check {
    pub fn agrees(&self) -> bool {
        self.only_in_graph.is_empty()
            && self.only_in_ledger.is_empty()
            && self.unresolved.is_empty()
    }
}

/// The project a ledger path names: `dbt` or `gold-duckdb`, also as the last part of a longer path or after a
/// source key (`pipeline/dbt` when the workspace observes `.`, `pipeline:dbt` in a project with `[[sources]]`).
fn project_of(p: &str) -> &str {
    p.trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or(p)
}

fn resolve(g: &Graph, r: &LedgerRef) -> Option<String> {
    match r {
        LedgerRef::Model { project, name } => g
            .assets
            .values()
            .find(|a| {
                a.detail.get("project").map(String::as_str) == Some(project_of(project))
                    && a.detail.get("model") == Some(name)
            })
            .map(|a| a.key.clone()),
        LedgerRef::Source {
            project,
            source,
            table,
        } => g
            .sources
            .get(&format!("{}:{source}.{table}", project_of(project)))
            .cloned(),
    }
}

pub fn cross_check(g: &Graph, edges: &[LedgerEdge]) -> Check {
    let modelled = |k: &str| {
        g.assets.get(k).is_some_and(|a| {
            matches!(
                a.kind,
                AssetKind::Silver | AssetKind::Gold | AssetKind::Mart
            )
        })
    };
    let graph: BTreeSet<(String, String)> = g
        .assets
        .values()
        .filter(|a| modelled(&a.key))
        .flat_map(|a| a.needs.iter().map(move |n| (a.key.clone(), n.clone())))
        .collect();
    let mut c = Check {
        graph_edges: graph.len(),
        ledger_edges: edges.len(),
        ..Check::default()
    };
    let mut ledger: BTreeSet<(String, String)> = BTreeSet::new();
    for e in edges {
        match (resolve(g, &e.from), resolve(g, &e.to)) {
            (Some(f), Some(t)) => {
                if !graph.contains(&(f.clone(), t.clone())) {
                    c.only_in_ledger
                        .push((f.clone(), t.clone(), e.evidence.clone()));
                }
                ledger.insert((f, t));
            }
            (f, t) => {
                let side =
                    |r: &LedgerRef, got: Option<String>| got.unwrap_or_else(|| format!("{r:?}"));
                c.unresolved.push(format!(
                    "{} → {} ({})",
                    side(&e.from, f),
                    side(&e.to, t),
                    e.evidence
                ));
            }
        }
    }
    c.agreed = graph.intersection(&ledger).count();
    c.only_in_graph = graph.difference(&ledger).cloned().collect();
    c.only_in_ledger.sort();
    c.only_in_ledger.dedup();
    c.unresolved.sort();
    c
}
