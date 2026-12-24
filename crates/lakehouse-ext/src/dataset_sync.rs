//! EKOS RFC 0319 §4.4 point 3 (P7.8): datasets that describe themselves.
//!
//! `lakehouse dashboards datasets` gives every gold mart the pipeline repository describes a dataset
//! in Superset (the mart's table in the gold schema), and writes onto it, through the REST API only:
//! - the description: the specification's prose;
//! - each column's description: the dimension's or measure's definition as written;
//! - one metric per measure that rolls up from the mart's rows (`sum` and `count` add, `min` and
//!   `max` keep); an average or a distinct count does not, and is named as skipped;
//! - the owners: the data product's owner, else its domain's owners (ekos-govern), matched to
//!   Superset users by name or e-mail; an owner Superset does not know is named, never guessed;
//! - the certification: EKOS certifies a mart whose data product is published and was built from
//!   its approved specification. A certification by anyone else is a person's and is left;
//! - the glossary in context (§4.4 point 6, P7.9): an approved term linked to the mart's table or
//!   to one of its columns (`lakehouse/gold/gold__<mart>[.<column>]`) leads that description as
//!   `[Term] `. A draft, changed or deprecated term is not shown.
//!
//! Description, column descriptions, EKOS's own metrics, owners and certification are EKOS's
//! fields (RFC 0319 §4.5): a change made in Superset's screens is drift, reported and put back. A
//! metric someone added is kept. Only fields that differ are written, so a second run writes
//! nothing. Planning is pure ([`desired`], [`plan`]); [`sync`] is the I/O.

use crate::dashboard_change::SupersetApi;
use ekos_govern::glossary::{self, Term as GlossaryTerm};
use ekos_govern::{domains::Domain, products::Product};
use ekos_lakehouse_gold::Term;
use ekos_lakehouse_gold::dashboard::Mart;
use serde::Serialize;
use serde_json::{Map, Value, json};

/// The certifier EKOS writes on a dataset. A certification by anyone else is never removed.
pub const CERTIFIER: &str = "EKOS (data product)";
/// The mark on a metric EKOS made: `extra = {"ekos_measure": "<measure>"}`.
const MARK: &str = "ekos_measure";
const MAINTAINED: &str = "Maintained by EKOS from the mart's specification";

/// One metric to keep on the dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Metric {
    pub name: String,
    pub expression: String,
    pub description: String,
}

/// What the dataset of one mart should say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Desired {
    pub mart: String,
    pub schema: String,
    pub description: String,
    /// (column, description), in the specification's order: dimensions, then measures.
    pub columns: Vec<(String, String)>,
    pub metrics: Vec<Metric>,
    /// Measures with no metric, and why.
    pub skipped: Vec<String>,
    /// Who owns it, as the catalog names them (empty: the catalog names nobody, owners are left).
    pub owners: Vec<String>,
    /// `Some((by, details))`: EKOS certifies; `None`: EKOS does not (its own is removed).
    pub certification: Option<(String, String)>,
}

fn ident(name: &str) -> String {
    let plain = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if plain {
        name.to_string()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

/// The metric over the mart's rows for one measure, or why there is none.
fn metric_for(name: &str, term: Option<&Term>) -> Result<String, String> {
    match term {
        Some(Term::Aggregate {
            func,
            distinct: false,
            ..
        }) => match func.as_str() {
            "sum" | "count" => Ok(format!("SUM({})", ident(name))),
            "min" => Ok(format!("MIN({})", ident(name))),
            "max" => Ok(format!("MAX({})", ident(name))),
            f => Err(format!(
                "{name}: a {f} does not roll up from the mart's rows"
            )),
        },
        Some(Term::Aggregate { func, .. }) => Err(format!(
            "{name}: a {func} distinct does not roll up from the mart's rows"
        )),
        _ => Err(format!("{name}: not resolved to an aggregate")),
    }
}

/// The product of a mart, and who owns it: the product's owner, else its domain's owners.
pub fn owners_of(mart: &str, products: &[Product], domains: &[Domain]) -> Vec<String> {
    let Some(p) = product_of(mart, products) else {
        return vec![];
    };
    if let Some(o) = p.owner.as_deref().filter(|o| !o.trim().is_empty()) {
        return vec![o.trim().to_string()];
    }
    p.domain
        .as_deref()
        .and_then(|d| domains.iter().find(|x| x.name == d))
        .map(|d| d.owners.clone())
        .unwrap_or_default()
}

fn product_of<'a>(mart: &str, products: &'a [Product]) -> Option<&'a Product> {
    products
        .iter()
        .find(|p| p.spec.as_ref().is_some_and(|s| s.mart == mart))
}

/// EKOS certifies a mart whose product is published (the publication names the current version)
/// and whose model was built from the approved specification.
pub fn certification_of(mart: &str, products: &[Product]) -> Option<(String, String)> {
    let p = product_of(mart, products)?;
    let spec = p.spec.as_ref()?;
    let publication = p.publication.as_ref()?;
    if p.status() != ekos_govern::products::Status::Published || !spec.model_matches_spec {
        return None;
    }
    Some((
        CERTIFIER.to_string(),
        format!(
            "Data product {}, published by {} on {}; built from the specification approved by {}.",
            p.name, publication.by, publication.at, spec.approved_by
        ),
    ))
}

/// The approved terms linked to `asset` (a qualified name), as `[A] [B] ` — empty when none.
fn term_prefix(terms: &[GlossaryTerm], assets: &[String]) -> String {
    let mut names: Vec<&str> = terms
        .iter()
        .filter(|t| t.status() == glossary::Status::Approved)
        .filter(|t| t.links.iter().any(|l| assets.contains(&l.asset)))
        .map(|t| t.name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    names.iter().map(|n| format!("[{n}] ")).collect()
}

/// The qualified names a gold mart's table (or one column of it) may be linked under.
fn gold_assets(mart: &str, column: Option<&str>) -> Vec<String> {
    let col = column.map(|c| format!(".{c}")).unwrap_or_default();
    vec![
        format!("lakehouse/gold/gold__{mart}{col}"),
        format!("lakehouse/gold/{mart}{col}"),
    ]
}

/// What the dataset of `mart` should say.
pub fn desired(
    mart: &Mart,
    schema: &str,
    products: &[Product],
    domains: &[Domain],
    terms: &[GlossaryTerm],
) -> Desired {
    let spec = &mart.spec;
    let mut description = term_prefix(terms, &gold_assets(&spec.mart, None));
    description.push_str(spec.prose.trim());
    if !description.is_empty() {
        description.push_str("\n\n");
    }
    description.push_str(&format!(
        "{MAINTAINED} (marts/{}.md); a change made here is put back at the next sync.",
        spec.mart
    ));
    let columns: Vec<(String, String)> = spec
        .dimensions
        .iter()
        .chain(spec.measures.iter())
        .map(|(n, def)| {
            let prefix = term_prefix(terms, &gold_assets(&spec.mart, Some(n)));
            (n.clone(), format!("{prefix}{def}"))
        })
        .collect();
    let mut metrics = vec![];
    let mut skipped = vec![];
    for (name, def) in &spec.measures {
        let term = mart
            .resolved
            .iter()
            .find(|r| r.section == "measures" && &r.term == name)
            .and_then(|r| r.resolution.as_ref().ok());
        match metric_for(name, term) {
            Ok(expression) => metrics.push(Metric {
                name: name.clone(),
                expression,
                description: def.clone(),
            }),
            Err(why) => skipped.push(why),
        }
    }
    Desired {
        mart: spec.mart.clone(),
        schema: schema.to_string(),
        description,
        columns,
        metrics,
        skipped,
        owners: owners_of(&spec.mart, products, domains),
        certification: certification_of(&spec.mart, products),
    }
}

/// A Superset user an owner may be: `(id, full name, e-mail)` from `related/owners`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
}

/// Owner names to Superset ids: a name matches a user's full name or e-mail (or the e-mail's part
/// before `@`), case ignored. Returns (ids, names no user matched). Two users matching one name is
/// no match: EKOS never picks between people.
pub fn match_owners(names: &[String], users: &[User]) -> (Vec<i64>, Vec<String>) {
    let mut ids = vec![];
    let mut missing = vec![];
    for n in names {
        let n = n.trim().to_lowercase();
        let hits: Vec<i64> = users
            .iter()
            .filter(|u| {
                let email = u.email.to_lowercase();
                u.name.to_lowercase() == n
                    || (!email.is_empty()
                        && (email == n || email.split('@').next() == Some(n.as_str())))
            })
            .map(|u| u.id)
            .collect();
        match hits.as_slice() {
            [one] => ids.push(*one),
            _ => missing.push(n),
        }
    }
    ids.sort_unstable();
    ids.dedup();
    (ids, missing)
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn extra_of(v: &Value) -> Map<String, Value> {
    match v {
        Value::String(s) => serde_json::from_str::<Value>(s)
            .ok()
            .and_then(|x| x.as_object().cloned())
            .unwrap_or_default(),
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    }
}

/// What one dataset needs: the `PUT` body (`None`: nothing to write) and what was found, in words.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Planned {
    pub body: Option<Value>,
    pub changes: Vec<String>,
    pub notes: Vec<String>,
}

fn plan_columns(current: &Value, d: &Desired, p: &mut Planned) -> Option<Vec<Value>> {
    let cols = current["columns"].as_array().cloned().unwrap_or_default();
    let mut changed = false;
    let mut out = vec![];
    for c in &cols {
        let name = text(&c["column_name"]);
        let mut row = json!({"id": c["id"], "column_name": name});
        if let Some((_, want)) = d.columns.iter().find(|(n, _)| n == name) {
            if text(&c["description"]) != want {
                changed = true;
                p.changes.push(format!("column {name}: description"));
            }
            row["description"] = json!(want);
        }
        out.push(row);
    }
    for (n, _) in &d.columns {
        if !cols.iter().any(|c| text(&c["column_name"]) == n) {
            p.notes.push(format!(
                "column {n} is not in Superset's dataset (refresh its columns once the mart is built)"
            ));
        }
    }
    changed.then_some(out)
}

fn plan_metrics(current: &Value, d: &Desired, p: &mut Planned) -> Option<Vec<Value>> {
    let have = current["metrics"].as_array().cloned().unwrap_or_default();
    let mut changed = false;
    let mut out = vec![];
    for m in &have {
        let name = text(&m["metric_name"]);
        let ours = extra_of(&m["extra"]).contains_key(MARK);
        let want = d.metrics.iter().find(|w| w.name == name);
        let mut row = json!({"id": m["id"], "metric_name": name,
                             "expression": m["expression"], "description": m["description"],
                             "extra": m["extra"]});
        match (ours, want) {
            (true, Some(w)) => {
                if text(&m["expression"]) != w.expression
                    || text(&m["description"]) != w.description
                {
                    changed = true;
                    p.changes.push(format!("metric {name}: put back"));
                }
                row["expression"] = json!(w.expression);
                row["description"] = json!(w.description);
            }
            (true, None) => {
                changed = true;
                p.changes.push(format!(
                    "metric {name}: removed (no longer a measure of the mart)"
                ));
                continue;
            }
            (false, Some(_)) => p.notes.push(format!(
                "metric {name} was made by someone else — left as it is, no EKOS metric added"
            )),
            (false, None) => {}
        }
        out.push(row);
    }
    for w in &d.metrics {
        if !have.iter().any(|m| text(&m["metric_name"]) == w.name) {
            changed = true;
            p.changes.push(format!("metric {}: added", w.name));
            out.push(json!({"metric_name": w.name, "expression": w.expression,
                            "description": w.description,
                            "extra": json!({MARK: w.name}).to_string()}));
        }
    }
    changed.then_some(out)
}

fn plan_certification(current: &Value, d: &Desired, p: &mut Planned) -> Option<String> {
    let mut extra = extra_of(&current["extra"]);
    let cert = extra.get("certification").cloned().unwrap_or(Value::Null);
    let by = text(&cert["certified_by"]).to_string();
    let details = text(&cert["details"]).to_string();
    if !by.is_empty() && by != CERTIFIER {
        p.notes
            .push(format!("certified by {by:?}, not EKOS — left as it is"));
        return None;
    }
    match &d.certification {
        Some((b, det)) if *b != by || *det != details => {
            extra.insert(
                "certification".into(),
                json!({"certified_by": b, "details": det}),
            );
            p.changes.push("certification".into());
        }
        None if by == CERTIFIER => {
            extra.remove("certification");
            p.changes
                .push("certification: removed (the product is not published as built)".into());
        }
        _ => return None,
    }
    Some(Value::Object(extra).to_string())
}

/// What to write onto one dataset (`current` is `GET /api/v1/dataset/<id>`'s `result`), given the
/// owners' Superset ids (`None`: the catalog names nobody, so owners are left as they are).
pub fn plan(current: &Value, d: &Desired, owner_ids: Option<&[i64]>) -> Planned {
    let mut p = Planned::default();
    let mut body = Map::new();
    if text(&current["description"]) != d.description {
        body.insert("description".into(), json!(d.description));
        p.changes.push("description".into());
    }
    if let Some(cols) = plan_columns(current, d, &mut p) {
        body.insert("columns".into(), json!(cols));
    }
    if let Some(ms) = plan_metrics(current, d, &mut p) {
        body.insert("metrics".into(), json!(ms));
    }
    if let Some(extra) = plan_certification(current, d, &mut p) {
        body.insert("extra".into(), json!(extra));
    }
    if let Some(want) = owner_ids {
        let mut have: Vec<i64> = current["owners"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| o["id"].as_i64())
            .collect();
        have.sort_unstable();
        if have != want {
            body.insert("owners".into(), json!(want));
            p.changes.push("owners".into());
        }
    }
    if !body.is_empty() {
        p.body = Some(Value::Object(body));
    }
    p
}

/// The users `related/owners` offers.
fn users(sup: &dyn SupersetApi) -> anyhow::Result<Vec<User>> {
    let mut out = vec![];
    for page in 0..50 {
        let v = sup.read(&format!(
            "/api/v1/dataset/related/owners?q=(page:{page},page_size:100)"
        ))?;
        let rows = v["result"].as_array().cloned().unwrap_or_default();
        out.extend(rows.iter().filter_map(|r| {
            Some(User {
                id: r["value"].as_i64()?,
                name: text(&r["text"]).to_string(),
                email: text(&r["extra"]["email"]).to_string(),
            })
        }));
        if rows.len() < 100 {
            break;
        }
    }
    Ok(out)
}

/// The dataset of `table` in `schema` on database `db`, if Superset has one.
fn find(sup: &dyn SupersetApi, db: i64, schema: &str, table: &str) -> anyhow::Result<Option<i64>> {
    let v = sup.read(&format!(
        "/api/v1/dataset/?q=(filters:!((col:table_name,opr:eq,value:'{table}')),page_size:100)"
    ))?;
    Ok(v["result"].as_array().into_iter().flatten().find_map(|r| {
        let same_db = r["database"]["id"].as_i64() == Some(db);
        let same_schema = text(&r["schema"]) == schema;
        let physical = r["sql"].as_str().is_none_or(|s| s.trim().is_empty());
        (same_db && same_schema && physical)
            .then(|| r["id"].as_i64())
            .flatten()
    }))
}

/// What happened to one mart's dataset.
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub mart: String,
    pub dataset_id: Option<i64>,
    pub created: bool,
    pub changes: Vec<String>,
    pub notes: Vec<String>,
    pub wrote: bool,
}

/// Bring every mart's dataset to what the ledger says. `dry`: plan only, write nothing (a dataset
/// that does not exist yet is reported as one to create).
pub fn sync(
    sup: &dyn SupersetApi,
    db: i64,
    wanted: &[Desired],
    dry: bool,
) -> anyhow::Result<Vec<Outcome>> {
    let people = if wanted.iter().any(|d| !d.owners.is_empty()) {
        users(sup)?
    } else {
        vec![]
    };
    let mut out = vec![];
    for d in wanted {
        let mut o = Outcome {
            mart: d.mart.clone(),
            dataset_id: find(sup, db, &d.schema, &d.mart)?,
            created: false,
            changes: vec![],
            notes: d
                .skipped
                .iter()
                .map(|s| format!("no metric for {s}"))
                .collect(),
            wrote: false,
        };
        if o.dataset_id.is_none() {
            o.changes.push("dataset: created".into());
            if dry {
                out.push(o);
                continue;
            }
            let v = sup.write(
                "POST",
                "/api/v1/dataset/",
                Some(&json!({"database": db, "schema": d.schema, "table_name": d.mart})),
            )?;
            o.dataset_id = v["id"].as_i64();
            o.created = true;
        }
        let id = o
            .dataset_id
            .ok_or_else(|| anyhow::anyhow!("Superset returned no dataset id for {}", d.mart))?;
        let current = sup.read(&format!("/api/v1/dataset/{id}"))?["result"].clone();
        let owner_ids = if d.owners.is_empty() {
            o.notes
                .push("the catalog names no owner for its data product — owners left".into());
            None
        } else {
            let (ids, missing) = match_owners(&d.owners, &people);
            for m in missing {
                o.notes.push(format!(
                    "owner {m:?} is not one Superset user — not written"
                ));
            }
            Some(ids)
        };
        let p = plan(&current, d, owner_ids.as_deref());
        o.changes.extend(p.changes);
        o.notes.extend(p.notes);
        if let Some(body) = p.body.filter(|_| !dry) {
            sup.write(
                "PUT",
                &format!("/api/v1/dataset/{id}?override_columns=false"),
                Some(&body),
            )?;
            o.wrote = true;
        }
        o.wrote |= o.created;
        out.push(o);
    }
    Ok(out)
}

pub const RECORD_METRIC: &str = "dataset_sync";

/// One fact per dataset written (RFC 0319 §4.5: every write names its reason in the ledger): the
/// mart, the dataset and what was written. The id is the mart's, so the newest is the last write.
pub fn record(
    store: &dyn ekos_ledger::KnowledgeStore,
    run: &str,
    o: &Outcome,
) -> anyhow::Result<()> {
    use ekos_kir::{KirId, KirObject, ObjectKind};
    store.set_write_context(Some(ekos_ledger::provenance::WriteContext {
        run_id: run.to_string(),
        stage: "lakehouse:datasets".into(),
        source_artifact_id: None,
    }));
    let out = (|| {
        let mut obj = KirObject::new(
            format!("dataset of gold mart {}", o.mart),
            ObjectKind::Custom(crate::facts::METRIC_KIND.into()),
        );
        obj.id = KirId(uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_URL,
            format!("lakehouse-dataset:{}", o.mart).as_bytes(),
        ));
        obj.properties
            .insert("table".into(), json!(format!("gold.{}", o.mart)));
        obj.properties.insert("metric".into(), json!(RECORD_METRIC));
        obj.properties.insert("run_id".into(), json!(run));
        obj.properties
            .insert("dataset_id".into(), json!(o.dataset_id));
        obj.properties.insert("created".into(), json!(o.created));
        obj.properties.insert("wrote".into(), json!(o.changes));
        store.append_object(&obj)?;
        Ok(())
    })();
    store.set_write_context(None);
    out
}

/// The plain report.
pub fn render(out: &[Outcome], dry: bool) -> String {
    let mut s = String::new();
    for o in out {
        let id = o
            .dataset_id
            .map(|i| format!(" (dataset {i})"))
            .unwrap_or_default();
        if o.changes.is_empty() {
            s.push_str(&format!("{}{id}: unchanged\n", o.mart));
        } else {
            let verb = if dry { "would write" } else { "wrote" };
            s.push_str(&format!(
                "{}{id}: {verb} {}\n",
                o.mart,
                o.changes.join(", ")
            ));
        }
        for n in &o.notes {
            s.push_str(&format!("  {n}\n"));
        }
    }
    s
}

#[cfg(test)]
#[path = "dataset_sync_tests.rs"]
mod tests;
