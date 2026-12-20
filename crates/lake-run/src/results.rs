//! `target/manifest.json` and `target/run_results.json`, in the fields their readers use: `lakehouse
//! status`, lakehouse-docs and EKOS's dbt analyzer. The compiled SQL is left out: it holds the masking key.

use crate::build::{Report, Status};
use crate::project::{Node, Project, Test};
use anyhow::{Context, Result};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

fn metadata(p: &Project, kind: &str, at: &str) -> Value {
    json!({
        "dbt_schema_version": format!("https://schemas.getdbt.com/dbt/{kind}.json"),
        "dbt_version": format!("ekos-lake {}", env!("CARGO_PKG_VERSION")),
        "generated_at": at,
        "invocation_id": uuid::Uuid::new_v4().to_string(),
        "project_name": p.name,
        "adapter_type": "ekos-lake",
    })
}

fn node(p: &Project, n: &Node) -> Value {
    let columns: Map<String, Value> = n
        .columns
        .iter()
        .map(|c| {
            let name = c.get("name").and_then(Value::as_str).unwrap_or_default();
            let get = |k: &str| c.get(k).cloned().unwrap_or(Value::Null);
            let v = json!({
                "name": name, "data_type": get("data_type"), "description": get("description").as_str().unwrap_or(""),
                "quote": get("quote"), "meta": c.get("config").and_then(|c| c.get("meta")).cloned().unwrap_or(json!({})),
            });
            (name.to_string(), v)
        })
        .collect();
    let mut config = n.config.clone();
    config
        .entry("materialized")
        .or_insert_with(|| match n.kind {
            crate::Kind::Snapshot => "snapshot".into(),
            crate::Kind::Model => "table".into(),
        });
    json!({
        "unique_id": n.id, "name": n.name, "resource_type": n.kind.name(), "package_name": p.name,
        "database": "iceberg", "schema": n.schema, "alias": n.alias, "relation_name": n.relation(),
        "path": n.path.split_once('/').map_or(n.path.as_str(), |x| x.1), "original_file_path": n.path,
        "raw_code": n.raw, "language": "sql", "description": n.description, "columns": columns,
        "meta": config.get("meta").cloned().unwrap_or(json!({})),
        "tags": config.get("tags").cloned().unwrap_or(json!([])),
        "config": config, "depends_on": {"macros": [], "nodes": n.depends_on},
    })
}

fn test(p: &Project, t: &Test) -> Value {
    json!({
        "unique_id": t.id, "name": t.name, "resource_type": "test", "package_name": p.name,
        "database": "iceberg", "alias": t.name, "original_file_path": t.path, "language": "sql",
        "config": t.config, "depends_on": {"macros": [], "nodes": t.depends_on},
        "test_metadata": t.metadata, "column_name": t.column, "attached_node": t.on,
    })
}

/// Seconds since 1970 as dbt writes a moment.
fn moment() -> String {
    let t: datafusion::arrow::array::timezone::Tz =
        "+00:00".parse().unwrap_or_else(|_| unreachable!());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let us = now.as_micros() as i64;
    let d = datafusion::arrow::temporal_conversions::as_datetime_with_timezone::<
        datafusion::arrow::datatypes::TimestampMicrosecondType,
    >(us, t);
    d.map_or(String::new(), |d| {
        d.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
    })
}

/// What an orchestrator shows of each model and snapshot, before anything is built.
pub fn nodes(p: &Project) -> Vec<Value> {
    let of = |n: &Node| {
        json!({
            "id": n.id, "name": n.name, "kind": n.kind.name(), "path": n.path,
            "table": format!("{}.{}", n.schema.to_lowercase(), n.alias.to_lowercase()),
            "description": n.description, "depends_on": n.depends_on,
            "meta": n.config.get("meta").cloned().unwrap_or(json!({})),
        })
    };
    p.nodes.values().map(of).collect()
}

/// Writes both files in `dir`.
pub fn write(p: &Project, r: &Report, dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| dir.display().to_string())?;
    let at = moment();
    let mut nodes: BTreeMap<String, Value> = p
        .nodes
        .values()
        .map(|n| (n.id.clone(), node(p, n)))
        .collect();
    nodes.extend(p.tests.iter().map(|t| (t.id.clone(), test(p, t))));
    let mut parents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let all = p.nodes.values().map(|n| (&n.id, &n.depends_on));
    for (id, d) in all.chain(p.tests.iter().map(|t| (&t.id, &t.depends_on))) {
        parents.insert(id, d.iter().map(String::as_str).collect());
        children.entry(id).or_default();
        for d in d {
            children.entry(d).or_default().push(id);
        }
    }
    let sources: BTreeMap<&str, Value> = p
        .sources
        .iter()
        .map(|(id, (s, t, r, d))| {
            let schema = r.split('"').nth(1).unwrap_or_default();
            let v = json!({
                "unique_id": id, "resource_type": "source", "package_name": p.name, "database": "iceberg",
                "schema": schema, "source_name": s, "name": t, "relation_name": r, "description": d,
            });
            (id.as_str(), v)
        })
        .collect();
    let manifest = json!({
        "metadata": metadata(p, "manifest/v12", &at), "nodes": nodes, "sources": sources,
        "macros": {}, "docs": {}, "exposures": {}, "metrics": {}, "groups": {}, "selectors": {},
        "disabled": {}, "parent_map": parents, "child_map": children,
    });
    let results: Vec<Value> = r
        .outcomes
        .iter()
        .map(|o| {
            let adapter = match &o.built {
                Some(b) => json!({
                    "_message": o.message, "rows_affected": b.rows, "strategy": b.how,
                    "reason": b.reason, "snapshot_id": b.snapshot_id.map(|s| s.to_string()),
                }),
                None => json!({}),
            };
            json!({
                "unique_id": o.id, "status": o.status.name(), "execution_time": o.seconds, "timing": [],
                "thread_id": "main", "failures": o.failures, "adapter_response": adapter,
                "message": (!o.message.is_empty()).then_some(&o.message),
                "relation_name": p.nodes.get(&o.id).map(Node::relation),
                "compiled": o.status != Status::Skipped, "compiled_code": null,
            })
        })
        .collect();
    let results = json!({
        "metadata": metadata(p, "run-results/v6", &at), "results": results,
        "elapsed_time": r.seconds, "args": {},
    });
    for (f, v) in [("manifest.json", &manifest), ("run_results.json", &results)] {
        // Whole or not at all: a reader may look while this runs.
        let tmp = dir.join(format!("{f}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_string(v)?)?;
        std::fs::rename(&tmp, dir.join(f))?;
    }
    Ok(())
}
