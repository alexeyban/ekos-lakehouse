//! EKOS RFC 0318 §5.1, RFC 0320 §4.3 (P6.18, P7.15): the catalog's grants as Superset roles.
//!
//! `lakehouse dashboards access` keeps one Superset role per granted group, `ekos:<group>`, holding exactly:
//! - `database_access` on the connection to the EKOS SQL endpoint;
//! - `datasource_access` on each of that connection's datasets whose table a grant of the group reaches.
//!
//! Rows and columns are not Superset's to filter here: Superset reads the endpoint as the person's role
//! (`ekos_superset.endpoint`), and the endpoint applies row filters and masks for every client alike. These roles
//! decide which datasets a person may open at all.
//!
//! The `ekos:` roles are EKOS's (RFC 0319 §4.5): a permission added or removed in Superset's screens is drift,
//! reported and put back; an `ekos:` role whose group no grant names any more is emptied. Other roles are never
//! touched. Planning is pure ([`wanted`]); [`sync`] is the I/O through `SupersetApi`.

use crate::dashboard_change::SupersetApi;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const ROLE_PREFIX: &str = "ekos:";

/// A Superset permission: (permission, view menu).
pub type Perm = (String, String);

/// A dataset of the endpoint connection, as Superset names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dataset {
    pub id: i64,
    pub schema: String,
    pub table: String,
    /// `[<database>].[<table>](id:<id>)`, Superset's view-menu name for it.
    pub perm: String,
}

/// Each granted group's role and the permissions it should hold.
pub fn wanted(
    grants: &[Value],
    datasets: &[Dataset],
    database_perm: &str,
) -> BTreeMap<String, BTreeSet<Perm>> {
    let mut out: BTreeMap<String, BTreeSet<Perm>> = BTreeMap::new();
    for g in grants {
        let Some(group) = g["group"].as_str() else {
            continue;
        };
        let tables: BTreeSet<String> = g["tables"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().map(str::to_lowercase))
            .collect();
        let perms = out.entry(format!("{ROLE_PREFIX}{group}")).or_default();
        perms.insert(("database_access".into(), database_perm.to_string()));
        for d in datasets {
            if tables.contains(&format!("{}.{}", d.schema, d.table).to_lowercase()) {
                perms.insert(("datasource_access".into(), d.perm.clone()));
            }
        }
    }
    out
}

/// What happened to one role.
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub role: String,
    pub created: bool,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub missing: Vec<String>,
    pub wrote: bool,
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn pages(sup: &dyn SupersetApi, path: &str, extra: &str) -> anyhow::Result<Vec<Value>> {
    let mut out = vec![];
    for page in 0..200 {
        let v = sup.read(&format!("{path}?q=({extra}page:{page},page_size:100)"))?;
        let rows = v["result"].as_array().cloned().unwrap_or_default();
        let n = rows.len();
        out.extend(rows);
        if n < 100 {
            break;
        }
    }
    Ok(out)
}

/// The endpoint connection's name and its datasets.
pub fn endpoint_datasets(sup: &dyn SupersetApi, db: i64) -> anyhow::Result<(String, Vec<Dataset>)> {
    let database = sup.read(&format!("/api/v1/database/{db}"))?;
    let name = text(&database["result"]["database_name"]);
    anyhow::ensure!(!name.is_empty(), "Superset has no database {db}");
    let rows = pages(
        sup,
        "/api/v1/dataset/",
        &format!("filters:!((col:database,opr:rel_o_m,value:{db})),"),
    )?;
    let datasets = rows
        .iter()
        .filter_map(|r| {
            let id = r["id"].as_i64()?;
            let table = text(&r["table_name"]);
            Some(Dataset {
                id,
                schema: text(&r["schema"]),
                perm: format!("[{name}].[{table}](id:{id})"),
                table,
            })
        })
        .collect();
    Ok((name, datasets))
}

/// Bring the `ekos:` roles to what the grants say. `dry`: report only.
pub fn sync(
    sup: &dyn SupersetApi,
    db: i64,
    grants: &[Value],
    dry: bool,
) -> anyhow::Result<Vec<Outcome>> {
    let (db_name, datasets) = endpoint_datasets(sup, db)?;
    let want = wanted(grants, &datasets, &format!("[{db_name}].(id:{db})"));
    let ids: BTreeMap<Perm, i64> = pages(sup, "/api/v1/security/permissions-resources/", "")?
        .iter()
        .filter_map(|p| {
            Some((
                (
                    text(&p["permission"]["name"]),
                    text(&p["view_menu"]["name"]),
                ),
                p["id"].as_i64()?,
            ))
        })
        .collect();
    let roles: BTreeMap<String, i64> = pages(sup, "/api/v1/security/roles/", "")?
        .iter()
        .filter_map(|r| Some((text(&r["name"]), r["id"].as_i64()?)))
        .collect();
    let mut names: BTreeSet<String> = want.keys().cloned().collect();
    // An `ekos:` role no grant names any more is emptied.
    names.extend(roles.keys().filter(|r| r.starts_with(ROLE_PREFIX)).cloned());
    let mut out = vec![];
    for role in names {
        let target = want.get(&role).cloned().unwrap_or_default();
        let mut o = Outcome {
            role: role.clone(),
            created: false,
            added: vec![],
            removed: vec![],
            missing: target
                .iter()
                .filter(|p| !ids.contains_key(*p))
                .map(|(p, v)| format!("{p} on {v}"))
                .collect(),
            wrote: false,
        };
        let current: BTreeSet<Perm> = match roles.get(&role) {
            Some(id) => sup.read(&format!("/api/v1/security/roles/{id}/permissions/"))?["result"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| (text(&p["permission_name"]), text(&p["view_menu_name"])))
                .collect(),
            None => BTreeSet::new(),
        };
        let present: BTreeSet<Perm> = target
            .iter()
            .filter(|p| ids.contains_key(*p))
            .cloned()
            .collect();
        o.added = present
            .difference(&current)
            .map(|(p, v)| format!("{p} on {v}"))
            .collect();
        o.removed = current
            .difference(&present)
            .map(|(p, v)| format!("{p} on {v}"))
            .collect();
        let role_id = match roles.get(&role) {
            Some(id) => Some(*id),
            None if present.is_empty() => None,
            None => {
                o.created = true;
                if dry {
                    None
                } else {
                    let v = sup.write(
                        "POST",
                        "/api/v1/security/roles/",
                        Some(&json!({"name": role})),
                    )?;
                    Some(
                        v["id"]
                            .as_i64()
                            .ok_or_else(|| anyhow::anyhow!("Superset made no role {role}: {v}"))?,
                    )
                }
            }
        };
        if !dry
            && (!o.added.is_empty() || !o.removed.is_empty())
            && let Some(id) = role_id
        {
            let wanted_ids: Vec<i64> = present.iter().filter_map(|p| ids.get(p).copied()).collect();
            sup.write(
                "POST",
                &format!("/api/v1/security/roles/{id}/permissions"),
                Some(&json!({"permission_view_menu_ids": wanted_ids})),
            )?;
            o.wrote = true;
        }
        o.wrote |= o.created && !dry;
        out.push(o);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_gets_the_endpoint_and_the_datasets_its_grants_reach() {
        let grants = vec![
            json!({"policy": "a", "group": "analysts", "tables": ["doli_dolibarr.llx_societe"]}),
            json!({"policy": "s", "group": "stewards", "tables": ["doli_dolibarr.llx_societe", "doli_dolibarr.llx_user"]}),
        ];
        let datasets = vec![
            Dataset {
                id: 7,
                schema: "doli_dolibarr".into(),
                table: "LLX_SOCIETE".into(),
                perm: "[lake].[LLX_SOCIETE](id:7)".into(),
            },
            Dataset {
                id: 8,
                schema: "doli_dolibarr".into(),
                table: "llx_user".into(),
                perm: "[lake].[llx_user](id:8)".into(),
            },
            Dataset {
                id: 9,
                schema: "other".into(),
                table: "llx_user".into(),
                perm: "[lake].[llx_user](id:9)".into(),
            },
        ];
        let w = wanted(&grants, &datasets, "[lake].(id:3)");
        let a: Vec<&Perm> = w["ekos:analysts"].iter().collect();
        assert_eq!(a.len(), 2);
        assert!(a.contains(&&("database_access".to_string(), "[lake].(id:3)".to_string())));
        assert!(a.contains(&&(
            "datasource_access".to_string(),
            "[lake].[LLX_SOCIETE](id:7)".to_string()
        )));
        assert_eq!(
            w["ekos:stewards"].len(),
            3,
            "the same table name in another schema is not granted"
        );
    }
}
