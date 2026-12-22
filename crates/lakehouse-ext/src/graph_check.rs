//! `lakehouse graph check` (EKOS RFC 0312 §3, P5.5): ekos-flow's graph of the pipeline repository against the
//! lineage EKOS compiled from the same files. Reads the latest compiled model (`ckm/model.json`), never the whole
//! ledger: the ledger keeps a deleted model's objects for ever, and only the current compile is the repository now.

use ekos_semantic::CkModel;
use flow_graph::lineage::{LedgerEdge, LedgerRef};
use std::collections::HashMap;

fn text(o: &ekos_semantic::CkmObject, k: &str) -> Option<String> {
    o.properties
        .get(k)
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// A dbt node as EKOS's dbt analyzer recorded it (`dbt_kind`, `dbt_project`, `dbt_source`).
fn node(o: &ekos_semantic::CkmObject) -> Option<LedgerRef> {
    let project = text(o, "dbt_project")?;
    match text(o, "dbt_kind")?.as_str() {
        "model" | "snapshot" => Some(LedgerRef::Model {
            project,
            name: o.name.clone(),
        }),
        "source" => Some(LedgerRef::Source {
            project,
            source: text(o, "dbt_source")?,
            table: o.name.clone(),
        }),
        _ => None,
    }
}

/// Every `DependsOn` between two dbt nodes of the compiled model, with the line it was read from.
pub fn ledger_edges(m: &CkModel) -> Vec<LedgerEdge> {
    let nodes: HashMap<_, _> = m
        .objects
        .iter()
        .filter_map(|o| node(o).map(|n| (o.id, n)))
        .collect();
    let mut out: Vec<LedgerEdge> = m
        .relationships
        .iter()
        .filter(|r| matches!(r.kind, ekos_kir::RelationshipKind::DependsOn))
        .filter_map(|r| {
            let (from, to) = (nodes.get(&r.from)?.clone(), nodes.get(&r.to)?.clone());
            let evidence = r
                .evidence
                .first()
                .map(|e| {
                    format!(
                        "{}:{} {}",
                        e.source,
                        e.line.map_or(String::new(), |l| l.to_string()),
                        e.fragment
                    )
                })
                .unwrap_or_default();
            Some(LedgerEdge { from, to, evidence })
        })
        .collect();
    out.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
    out
}

pub fn render(c: &flow_graph::lineage::Check) -> String {
    let mut s = format!(
        "graph: {} model edges; ledger: {} edges; agreed {}; only in the graph {}; only in the ledger {}; unresolved {}\n",
        c.graph_edges,
        c.ledger_edges,
        c.agreed,
        c.only_in_graph.len(),
        c.only_in_ledger.len(),
        c.unresolved.len()
    );
    for (f, t) in &c.only_in_graph {
        s.push_str(&format!("  graph only:  {f} → {t}\n"));
    }
    for (f, t, e) in &c.only_in_ledger {
        s.push_str(&format!("  ledger only: {f} → {t}   ({e})\n"));
    }
    for u in &c.unresolved {
        s.push_str(&format!("  unresolved:  {u}\n"));
    }
    s
}
