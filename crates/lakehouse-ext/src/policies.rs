//! EKOS RFC 0318 §5.1 (P6.17): the catalog's compiled policies, named as the lakehouse serves its tables.
//!
//! `lakehouse policies compile` reads the policies EKOS compiles (`ekos_govern::compile`, tables as catalog
//! qualified names) and writes the document the SQL endpoint reads (`[endpoint] policies`), each table named as the
//! endpoint serves it:
//! - `lakehouse/bronze/<namespace>.<table>` → `<namespace>.<table>`;
//! - `lakehouse/silver/<model>` → `<silver schema>.<model>` (the plan's table whose model it is);
//! - `lakehouse/gold/gold__<mart>` → `<gold schema>.<mart>`.
//!
//! A table that is not in the lake (a source's live table, a script) has no name there and is listed as unmapped;
//! nothing is guessed. Pure over the compiled document and the plan.

use ekos_govern::compile::{Compiled, Grant};
use ekos_lakehouse_bronze::plan::{Plan, gold_schema};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The endpoint's name of a catalog table, or `None` when it is not a lake table.
pub fn endpoint_name(qualified: &str, plan: &Plan) -> Option<String> {
    if let Some(rest) = qualified.strip_prefix("lakehouse/bronze/") {
        return rest.contains('.').then(|| rest.to_lowercase());
    }
    if let Some(model) = qualified.strip_prefix("lakehouse/silver/") {
        return plan
            .tables
            .iter()
            .find(|t| ekos_lakehouse_silver::model_name(t) == model)
            .map(|t| {
                format!("{}.{model}", ekos_lakehouse_silver::silver_schema(t)).to_lowercase()
            });
    }
    if let Some(model) = qualified.strip_prefix("lakehouse/gold/") {
        let mart = model.strip_prefix("gold__").unwrap_or(model);
        return Some(
            format!("{}.{mart}", gold_schema(&plan.settings.namespace_prefix)).to_lowercase(),
        );
    }
    None
}

/// The endpoint's document, and the catalog tables that have no lake name.
pub fn endpoint_document(c: &Compiled, plan: &Plan) -> (Value, Vec<String>) {
    let mut unmapped: BTreeSet<String> = BTreeSet::new();
    let mut name = |qn: &str| {
        let n = endpoint_name(qn, plan);
        if n.is_none() {
            unmapped.insert(qn.to_string());
        }
        n
    };
    let mut labelled: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    for (qn, cols) in &c.labelled {
        if let Some(n) = name(qn) {
            labelled.entry(n).or_default().extend(cols.clone());
        }
    }
    let grants: Vec<Grant> = c
        .grants
        .iter()
        .map(|g| Grant {
            tables: g.tables.iter().filter_map(|t| name(t)).collect(),
            ..g.clone()
        })
        .filter(|g| !g.tables.is_empty())
        .collect();
    let unmapped: Vec<String> = unmapped.into_iter().collect();
    let doc = json!({
        "version": c.version,
        "today": c.today,
        "labelled": labelled,
        "grants": grants,
        "skipped": c.skipped,
        "unmapped": unmapped.len(),
    });
    (doc, unmapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_lakehouse_bronze::plan::{PlanSettings, plan_with};

    fn plan() -> Plan {
        let settings = PlanSettings {
            namespace_prefix: "doli_".into(),
            ..Default::default()
        };
        let src = ekos_lakehouse_bronze::SourceTable {
            schema: "dolibarr".into(),
            name: "llx_societe".into(),
            oid: 0,
            columns: vec![ekos_lakehouse_bronze::SourceColumn {
                name: "rowid".into(),
                pg_type: "int".into(),
                kind: ekos_lakehouse_bronze::TypeKind::Base,
                not_null: true,
                trino_type: Some("integer".into()),
                numeric_used: None,
                comment: None,
                enum_labels: vec![],
                pii_candidate: None,
                infinite_values: None,
                attnum: 1,
                has_default: false,
            }],
            primary_key: vec!["rowid".into()],
            row_estimate: 10,
            update_triggers: vec![],
            foreign_keys: vec![],
            comment: None,
        };
        plan_with(&[src], &settings, &Default::default())
    }

    #[test]
    fn catalog_names_become_the_endpoints_and_the_rest_are_listed() {
        let p = plan();
        let t = &p.tables[0];
        let model = ekos_lakehouse_silver::model_name(t);
        assert_eq!(
            endpoint_name("lakehouse/bronze/doli_dolibarr.llx_societe", &p).as_deref(),
            Some("doli_dolibarr.llx_societe")
        );
        assert_eq!(
            endpoint_name(&format!("lakehouse/silver/{model}"), &p),
            Some(format!(
                "{}.{model}",
                ekos_lakehouse_silver::silver_schema(t)
            ))
        );
        assert_eq!(
            endpoint_name("lakehouse/gold/gold__sales", &p).as_deref(),
            Some("gold_doli.sales")
        );
        assert_eq!(endpoint_name("dolibarr_db/dolibarr.llx_societe", &p), None);

        let c = Compiled {
            version: 1,
            today: "2026-12-24".into(),
            labelled: [
                (
                    "lakehouse/bronze/doli_dolibarr.llx_societe".to_string(),
                    [("email".to_string(), vec!["email".to_string()])].into(),
                ),
                (
                    "dolibarr_db/dolibarr.llx_societe".to_string(),
                    [("email".to_string(), vec!["email".to_string()])].into(),
                ),
            ]
            .into(),
            grants: vec![Grant {
                policy: "analysts".into(),
                group: "analysts".into(),
                tables: vec![
                    "lakehouse/bronze/doli_dolibarr.llx_societe".into(),
                    "dolibarr_db/dolibarr.llx_societe".into(),
                ],
                row_filter: None,
                masks: [("email".to_string(), "hash".to_string())].into(),
                min_group_size: None,
                expires: None,
            }],
            skipped: vec![],
        };
        let (doc, unmapped) = endpoint_document(&c, &p);
        assert_eq!(unmapped, ["dolibarr_db/dolibarr.llx_societe"]);
        assert_eq!(
            doc["grants"][0]["tables"],
            json!(["doli_dolibarr.llx_societe"])
        );
        assert!(doc["labelled"]["doli_dolibarr.llx_societe"]["email"].is_array());
        assert_eq!(doc["unmapped"], json!(1));
    }
}
