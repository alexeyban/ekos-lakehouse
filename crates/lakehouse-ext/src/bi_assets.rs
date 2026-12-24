//! EKOS RFC 0319 §4.4 point 7 (P7.10): every Superset chart and dashboard in the ledger, as catalog assets with
//! lineage.
//!
//! `lakehouse dashboards sync` reads every dashboard and every chart Superset holds, whoever made them, and records
//! each as an object: `LakehouseDashboard` and `LakehouseChart`, keyed by Superset's id. A chart `ReadsFrom` each
//! ledger table its dataset reads and `FeedsInto` each dashboard it is on. ekos-govern makes them assets in the `bi`
//! layer (`bi/superset/dashboard/<id>`, `bi/superset/chart/<id>`), so they show in the catalog and downstream of
//! the tables they read: in lineage and in impact lists.
//!
//! What a chart reads is matched to ledger objects by name only, and nothing is guessed:
//! - the live table of that name, in that schema when the read names one (`owner`);
//! - a dbt model of that name;
//! - for a gold mart, its dbt model `gold__<mart>` and its `LakehouseMart`.
//!
//! A read nothing matches is kept on the chart as `unresolved`. Objects are written only when they changed since
//! the last sync, and edges only when new, so a sync of an unchanged Superset writes nothing. A dashboard or chart
//! no longer in Superset gets one more version, marked `removed`, and stops being an asset.

use crate::dashboard_change::SupersetApi;
use ekos_kir::{KirId, KirObject, KirRelationship, ObjectKind, RelationshipKind};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const DASHBOARD_KIND: &str = "LakehouseDashboard";
pub const CHART_KIND: &str = "LakehouseChart";
pub const TOOL: &str = "superset";

/// A dashboard as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BiDashboard {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub published: bool,
}

/// A chart as read: its dataset and the tables that dataset reads.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BiChart {
    pub id: i64,
    pub name: String,
    pub viz: String,
    /// `schema.table_name` of its dataset.
    pub dataset: String,
    /// Tables as the dataset names them, lower case.
    pub reads: Vec<String>,
    pub unreadable: Option<String>,
    pub dashboards: Vec<i64>,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn pages(sup: &dyn SupersetApi, path: &str) -> anyhow::Result<Vec<Value>> {
    let mut out = vec![];
    for page in 0..100 {
        let v = sup.read(&format!("{path}?q=(page:{page},page_size:100)"))?;
        let rows = v["result"].as_array().cloned().unwrap_or_default();
        let n = rows.len();
        out.extend(rows);
        if n < 100 {
            break;
        }
    }
    Ok(out)
}

/// Every dashboard and chart Superset holds, with each chart's dataset reads.
pub fn read_all(sup: &dyn SupersetApi) -> anyhow::Result<(Vec<BiDashboard>, Vec<BiChart>)> {
    let mut dashboards = vec![];
    let mut on: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    for d in pages(sup, "/api/v1/dashboard/")? {
        let Some(id) = d["id"].as_i64() else { continue };
        dashboards.push(BiDashboard {
            id,
            title: text(&d["dashboard_title"]),
            url: d["url"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("/superset/dashboard/{id}/")),
            published: d["published"].as_bool().unwrap_or(false),
        });
        let charts = sup.read(&format!("/api/v1/dashboard/{id}/charts"))?;
        for c in charts["result"].as_array().into_iter().flatten() {
            if let Some(cid) = c["id"].as_i64() {
                on.entry(cid).or_default().insert(id);
            }
        }
    }
    let mut datasets: HashMap<i64, (String, Vec<String>, Option<String>)> = HashMap::new();
    let mut charts = vec![];
    for c in pages(sup, "/api/v1/chart/")? {
        let Some(id) = c["id"].as_i64() else { continue };
        let ds_id = c["datasource_id"].as_i64();
        let (dataset, reads, unreadable) = match ds_id {
            Some(ds) if c["datasource_type"].as_str().unwrap_or("table") == "table" => {
                if let std::collections::hash_map::Entry::Vacant(e) = datasets.entry(ds) {
                    let v = sup.read(&format!("/api/v1/dataset/{ds}"))?;
                    e.insert(dataset_reads(&v["result"]));
                }
                datasets[&ds].clone()
            }
            _ => (
                String::new(),
                vec![],
                Some("the chart has no table dataset".into()),
            ),
        };
        charts.push(BiChart {
            id,
            name: text(&c["slice_name"]),
            viz: text(&c["viz_type"]),
            dataset,
            reads,
            unreadable,
            dashboards: on
                .get(&id)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default(),
        });
    }
    dashboards.sort_by_key(|d| d.id);
    charts.sort_by_key(|c| c.id);
    Ok((dashboards, charts))
}

/// A dataset's name and the tables it reads (its SQL's, or its own table).
fn dataset_reads(ds: &Value) -> (String, Vec<String>, Option<String>) {
    let schema = ds["schema"].as_str().filter(|s| !s.is_empty());
    let table = text(&ds["table_name"]);
    let name = match schema {
        Some(s) => format!("{s}.{table}"),
        None => table.clone(),
    };
    match ds["sql"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(sql) => match crate::dashboards::sql_reads(sql, schema) {
            Ok(r) => (name, r, None),
            Err(e) => (name, vec![], Some(format!("its SQL does not parse: {e}"))),
        },
        None => {
            let lower = name.to_ascii_lowercase();
            (name, vec![lower], None)
        }
    }
}

fn det(seed: &str) -> KirId {
    KirId(uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        seed.as_bytes(),
    ))
}

pub fn dashboard_id(id: i64) -> KirId {
    det(&format!("lakehouse-bi:{TOOL}:dashboard:{id}"))
}

pub fn chart_id(id: i64) -> KirId {
    det(&format!("lakehouse-bi:{TOOL}:chart:{id}"))
}

fn prop<'a>(o: &'a KirObject, k: &str) -> Option<&'a str> {
    o.properties.get(k).and_then(Value::as_str)
}

fn is_table(o: &KirObject) -> bool {
    o.kind == ObjectKind::Table
}

/// The ledger objects a chart's read names: the live table (in its schema when named), a dbt model of that name,
/// and for a gold mart its model `gold__<mart>` and its `LakehouseMart`. Sorted, without repeats.
pub fn targets(read: &str, objects: &[&KirObject], marts: &[String]) -> Vec<KirId> {
    let parts: Vec<&str> = read.split('.').map(|p| p.trim_matches('"')).collect();
    let Some(table) = parts.last().map(|t| t.to_ascii_lowercase()) else {
        return vec![];
    };
    let schema = (parts.len() >= 2).then(|| parts[parts.len() - 2].to_ascii_lowercase());
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mart = marts.iter().find(|m| same(m, &table));
    let mut out: BTreeMap<uuid::Uuid, KirId> = BTreeMap::new();
    for o in objects {
        let live = is_table(o)
            && prop(o, "origin") == Some("live")
            && same(&o.name, &table)
            && schema
                .as_deref()
                .is_none_or(|s| prop(o, "owner").is_none_or(|ow| same(ow, s)));
        let model = is_table(o)
            && prop(o, "dbt_kind").is_some_and(|k| k != "source")
            && (same(&o.name, &table)
                || mart.is_some_and(|m| same(&o.name, &format!("gold__{m}"))));
        let lakehouse_mart = matches!(&o.kind, ObjectKind::Custom(k) if k == "LakehouseMart")
            && mart.is_some_and(|m| same(&o.name, &format!("gold mart {m}")));
        if live || model || lakehouse_mart {
            out.insert(o.id.0, o.id);
        }
    }
    out.into_values().collect()
}

/// What a sync writes: objects that changed, edges that are new, and counts for the report.
#[derive(Debug, Default)]
pub struct Planned {
    pub objects: Vec<KirObject>,
    pub relationships: Vec<KirRelationship>,
    pub dashboards: usize,
    pub charts: usize,
    pub removed: usize,
    /// Reads no ledger object matched, as `chart <id>: <read>`.
    pub unresolved: Vec<String>,
}

fn newest<'a>(objects: &[&'a KirObject], kind: &str) -> HashMap<KirId, &'a KirObject> {
    let mut by: HashMap<KirId, &KirObject> = HashMap::new();
    for o in objects
        .iter()
        .copied()
        .filter(|o| matches!(&o.kind, ObjectKind::Custom(k) if k == kind))
    {
        if by
            .get(&o.id)
            .is_none_or(|old| o.created_at >= old.created_at)
        {
            by.insert(o.id, o);
        }
    }
    by
}

fn object(kind: &str, id: KirId, name: &str, props: Value) -> KirObject {
    let mut o = KirObject::new(name, ObjectKind::Custom(kind.into()));
    o.id = id;
    if let Value::Object(m) = props {
        o.properties = m.into_iter().collect();
    }
    o
}

/// Keeps `next` only when its name or properties differ from the newest version recorded (the run that wrote it
/// is not a difference).
fn changed(before: Option<&&KirObject>, next: &KirObject) -> bool {
    before.is_none_or(|b| {
        let mut props = b.properties.clone();
        props.remove("run_id");
        b.name != next.name || props != next.properties
    })
}

/// Plans one sync from what Superset holds and what the ledger has. `edge_exists(rel)` says whether an edge with the
/// same kind and ends is already recorded. Pure.
pub fn plan(
    dashboards: &[BiDashboard],
    charts: &[BiChart],
    objects: &[&KirObject],
    marts: &[String],
    edge_exists: &dyn Fn(&KirRelationship) -> bool,
) -> Planned {
    let mut p = Planned {
        dashboards: dashboards.len(),
        charts: charts.len(),
        ..Default::default()
    };
    let known_d = newest(objects, DASHBOARD_KIND);
    let known_c = newest(objects, CHART_KIND);
    for d in dashboards {
        let o = object(
            DASHBOARD_KIND,
            dashboard_id(d.id),
            &d.title,
            json!({"tool": TOOL, "bi_id": d.id, "url": d.url, "published": d.published}),
        );
        if changed(known_d.get(&o.id), &o) {
            p.objects.push(o);
        }
    }
    for c in charts {
        let mut reads_ids: Vec<KirId> = vec![];
        let mut unresolved: Vec<String> = vec![];
        for r in &c.reads {
            let t = targets(r, objects, marts);
            if t.is_empty() {
                unresolved.push(r.clone());
                p.unresolved.push(format!("chart {}: {r}", c.id));
            }
            reads_ids.extend(t);
        }
        reads_ids.sort_by_key(|k| k.0);
        reads_ids.dedup();
        let mut props = json!({"tool": TOOL, "bi_id": c.id, "viz_type": c.viz, "dataset": c.dataset,
                               "reads": c.reads, "dashboards": c.dashboards});
        if !unresolved.is_empty() {
            props["unresolved"] = json!(unresolved);
        }
        if let Some(u) = &c.unreadable {
            props["unreadable"] = json!(u);
        }
        let o = object(CHART_KIND, chart_id(c.id), &c.name, props);
        let id = o.id;
        if changed(known_c.get(&o.id), &o) {
            p.objects.push(o);
        }
        let mut edges: Vec<KirRelationship> = reads_ids
            .iter()
            .map(|t| {
                KirRelationship::deterministic(
                    RelationshipKind::Custom("ReadsFrom".into()),
                    id,
                    *t,
                    "bi",
                )
            })
            .collect();
        edges.extend(c.dashboards.iter().map(|d| {
            KirRelationship::deterministic(
                RelationshipKind::Custom("FeedsInto".into()),
                id,
                dashboard_id(*d),
                "bi",
            )
        }));
        p.relationships
            .extend(edges.into_iter().filter(|e| !edge_exists(e)));
    }
    // Gone from Superset: one more version, marked removed.
    let seen_d: HashSet<KirId> = dashboards.iter().map(|d| dashboard_id(d.id)).collect();
    let seen_c: HashSet<KirId> = charts.iter().map(|c| chart_id(c.id)).collect();
    for (known, seen) in [(&known_d, &seen_d), (&known_c, &seen_c)] {
        let mut gone: Vec<&&KirObject> = known
            .values()
            .filter(|o| !seen.contains(&o.id))
            .filter(|o| o.properties.get("removed").and_then(Value::as_bool) != Some(true))
            .collect();
        gone.sort_by_key(|o| o.id.0);
        for o in gone {
            let mut next = (**o).clone();
            next.properties.insert("removed".into(), json!(true));
            next.created_at = chrono::Utc::now();
            p.objects.push(next);
            p.removed += 1;
        }
    }
    p
}

/// Appends what `plan` decided, under one write context.
pub fn write(
    store: &dyn ekos_ledger::KnowledgeStore,
    run: &str,
    p: &Planned,
) -> anyhow::Result<()> {
    if p.objects.is_empty() && p.relationships.is_empty() {
        return Ok(());
    }
    store.set_write_context(Some(ekos_ledger::provenance::WriteContext {
        run_id: run.to_string(),
        stage: "lakehouse:bi-assets".into(),
        source_artifact_id: None,
    }));
    let out = (|| {
        for o in &p.objects {
            let mut o = o.clone();
            o.properties.insert("run_id".into(), json!(run));
            store.append_object(&o)?;
        }
        for r in &p.relationships {
            store.append_relationship(r)?;
        }
        Ok(())
    })();
    store.set_write_context(None);
    out
}

#[cfg(test)]
#[path = "bi_assets_tests.rs"]
mod tests;
