//! The console's Flow page (EKOS RFC 0320 §4.1, P7.13's rest, for P7.18's every-module-healthy exit): ekos-flow's
//! graph of the pipeline repository and its runs, both read only. `lakehouse graph show` and `lakehouse graph runs`.

use anyhow::Result;
use flow_core::model::{RunState, StepState};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The graph as the page shows it: counts by kind, the crons, the pipeline's steps with what each needs.
pub fn graph_json(g: &flow_graph::Graph) -> Result<Value> {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for a in g.assets.values() {
        *kinds
            .entry(format!("{:?}", a.kind).to_lowercase())
            .or_insert(0) += 1;
    }
    let steps = g.steps(flow_graph::Schedule::Pipeline)?;
    Ok(json!({
        "commit": g.commit,
        "assets": g.assets.len(),
        "edges": g.assets.values().map(|a| a.needs.len()).sum::<usize>(),
        "pipeline_cron": g.pipeline_cron,
        "maintenance_cron": g.maintenance_cron,
        "kinds": kinds.iter().map(|(k, n)| json!({"kind": k, "assets": n})).collect::<Vec<_>>(),
        "steps": steps.iter().map(|s| json!({
            "step": s.id.to_string(),
            "needs": s.needs.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "),
        })).collect::<Vec<_>>(),
        "notes": g.notes,
    }))
}

fn summary(r: &RunState) -> (String, BTreeMap<&'static str, usize>) {
    let mut counts = BTreeMap::new();
    for s in r.state.values() {
        *counts.entry(s.word()).or_insert(0) += 1;
    }
    let status = r
        .finished
        .map(|s| format!("{s:?}").to_lowercase())
        .unwrap_or_else(|| "running".into());
    (status, counts)
}

/// The runs in the state store, newest id last as the store keeps them, each with its steps' states counted and
/// the first failure's message. `state` is ekos-flow's `--state`; a missing SQLite file is no runs (never created).
pub fn runs_json(state: &str) -> Result<Value> {
    let sqlite = state
        .strip_prefix("sqlite:")
        .or((!state.contains("://")).then_some(state));
    if let Some(path) = sqlite
        && !std::path::Path::new(path).exists()
    {
        return Ok(
            json!({"state": state, "runs": [], "note": format!("no ekos-flow state at {path} yet")}),
        );
    }
    let mut journal = flow_core::journal::Journal::new(flow_core::store::open(state)?);
    journal.catch_up()?;
    let runs: Vec<Value> = journal
        .state()
        .runs
        .iter()
        .map(|(id, r)| {
            let (status, counts) = summary(r);
            let failure = r.state.iter().find_map(|(step, s)| match s {
                StepState::Failed(_, m) => Some(format!("{step}: {m}")),
                _ => None,
            });
            json!({
                "run": id,
                "status": status,
                "steps": r.steps.len(),
                "counts": counts.iter().map(|(w, n)| format!("{n} {w}")).collect::<Vec<_>>().join(", "),
                "failure": failure,
            })
        })
        .collect();
    Ok(json!({"state": state, "runs": runs}))
}

/// Where ekos-flow keeps its state for this project: `EKOS_FLOW_STATE`, else `.ekos-flow/state.sqlite` in the
/// pipeline repository (where `ekos-flow` is run from).
pub fn state_location(pipeline: &std::path::Path) -> String {
    std::env::var("EKOS_FLOW_STATE")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            format!(
                "sqlite:{}",
                pipeline.join(".ekos-flow").join("state.sqlite").display()
            )
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_state_store_is_no_runs_and_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.sqlite");
        let v = super::runs_json(&format!("sqlite:{}", path.display())).unwrap();
        assert_eq!(v["runs"].as_array().unwrap().len(), 0);
        assert!(v["note"].as_str().unwrap().contains("no ekos-flow state"));
        assert!(!path.exists());
    }
}
