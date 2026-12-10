//! EKOS RFC 0287 §4: the customer evidence pack. Built from ledger facts only — the latest
//! translation, the verification runs, answers, sign-offs and the RFC 0262–0265 Talend objects —
//! into one JSON document, then rendered to one self-contained HTML file. Pure over the objects it
//! is given: no clock, everything sorted, so the same ledger gives the same bytes.
//!
//! The rule the pack keeps: a job is «proven by execution» only when the latest verification run
//! of the current translation compared every one of its tables equal, on every run, with the
//! planted-difference control passed. Anything else says why it is not.

use ekos_kir::{KirObject, ObjectKind};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// The pack's version: in the JSON and the HTML footer.
pub const PACK_VERSION: u32 = 1;

/// Component types the plan leaves to a person (RFC 0278 §Phase 1): third-party and web.
const THIRD_PARTY_PREFIXES: [&str; 4] = ["iNetCDF", "sOGR", "HTTPClient", "tREST"];

pub struct Input<'a> {
    pub engine: &'a str,
    pub project: &'a str,
    pub brand: &'a str,
    /// Show a step's own configuration text (Pentaho). Off unless the operator has the right to.
    pub with_source_text: bool,
    /// A dbt `run_results.json`, for section 7.
    pub dbt_results: Option<&'a Value>,
}

static NULL: Value = Value::Null;

/// A property, or null when the object has none.
pub fn prop<'a>(o: &'a KirObject, k: &str) -> &'a Value {
    o.properties.get(k).unwrap_or(&NULL)
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn kind_is(o: &KirObject, k: &str) -> bool {
    o.kind == ObjectKind::Custom(k.into())
}

/// The newest version of each object (the ledger keeps every one).
fn latest_by_id(objects: &[KirObject]) -> Vec<&KirObject> {
    let mut by: BTreeMap<String, &KirObject> = BTreeMap::new();
    for o in objects {
        let k = o.id.0.to_string();
        if by.get(&k).is_none_or(|old| o.created_at >= old.created_at) {
            by.insert(k, o);
        }
    }
    by.into_values().collect()
}

/// The translation the pack is about: the newest of the project (ties by hash).
fn current_translation<'o>(
    objects: &[&'o KirObject],
    engine: &str,
    project: &str,
) -> Option<&'o KirObject> {
    let (kind, record, key) = if engine == "talend" {
        (
            crate::migration_facts::TALEND_TRANSLATION_KIND,
            "project",
            "project",
        )
    } else {
        (crate::facts::TRANSLATION_KIND, "package", "package")
    };
    objects
        .iter()
        .copied()
        .filter(|o| {
            kind_is(o, kind) && s(prop(o, "record")) == record && s(prop(o, key)) == project
        })
        .max_by(|a, b| {
            (a.created_at, s(prop(a, "translation")))
                .cmp(&(b.created_at, s(prop(b, "translation"))))
        })
}

/// A translation report in one shape for both engines.
#[derive(Default)]
struct Norm {
    units: Vec<String>,
    /// id, unit, name, type, fidelity, notes, gap, models, sql, original
    items: Vec<Value>,
    /// name, unit, layer, target, enabled, fidelity, gaps, rule, sql
    models: Vec<Value>,
    /// unit, item, kind, question
    questions: Vec<Value>,
    skipped: Vec<(String, String)>,
    files: Vec<Value>,
}

fn normalize(engine: &str, report: &Value, model_sql: &BTreeMap<String, String>) -> Norm {
    let arr = |k: &str| report[k].as_array().cloned().unwrap_or_default();
    let mut n = Norm::default();
    if engine == "talend" {
        n.units = arr("jobs").iter().map(|j| s(j).to_string()).collect();
        n.items = arr("components")
            .iter()
            .map(|c| {
                json!({
                    "id": c["id"], "unit": c["job"], "name": c["component"],
                    "type": c["component_type"], "fidelity": c["fidelity"], "notes": c["notes"],
                    "gap": c["gap"], "models": c["models"],
                })
            })
            .collect();
        n.models = arr("models")
            .iter()
            .map(|m| {
                json!({
                    "name": m["name"], "unit": m["job"], "layer": m["layer"], "target": m["target"],
                    "enabled": m["enabled"], "fidelity": m["fidelity"], "gaps": m["gaps"],
                    "rule": m["rule"], "sql": model_sql.get(s(&m["name"])),
                })
            })
            .collect();
        n.questions = arr("questions")
            .iter()
            .map(|q| json!({"unit": q["job"], "item": q["component"], "kind": q["kind"], "question": q["question"]}))
            .collect();
        n.skipped = arr("skipped")
            .iter()
            .map(|p| (s(&p[0]).to_string(), s(&p[1]).to_string()))
            .collect();
        n.files = arr("files")
            .iter()
            .map(|p| json!({"table": p[0], "file": p[1]}))
            .collect();
    } else {
        n.units = arr("transformations")
            .iter()
            .map(|j| s(j).to_string())
            .collect();
        n.items = arr("steps")
            .iter()
            .map(|c| {
                json!({
                    "id": c["id"], "unit": c["transformation"], "name": c["step"],
                    "type": c["step_type"], "fidelity": c["fidelity"], "notes": c["notes"],
                    "gap": c["gap"], "models": c["models"], "sql": c["sql"], "original": c["original"],
                })
            })
            .collect();
        n.models = arr("models")
            .iter()
            .map(|m| {
                json!({
                    "name": m["name"], "unit": m["transformation"], "layer": m["layer"],
                    "target": m["target"], "enabled": m["enabled"], "fidelity": m["fidelity"],
                    "gaps": m["gaps"], "rule": m["materialization"],
                })
            })
            .collect();
        n.questions = arr("questions")
            .iter()
            .map(|q| json!({"unit": q["transformation"], "item": q["step"], "kind": "question", "question": q["question"]}))
            .collect();
        n.files = arr("files")
            .iter()
            .map(|f| json!({"table": f["name"], "file": f["path"], "unit": f["transformation"]}))
            .collect();
    }
    n.units.sort();
    n.units.dedup();
    n
}

/// A model's outcome in one run: `equal`, `differs`, `not_verified`, or absent.
fn result_of<'v>(run: &'v Value, model: &str) -> Option<&'v Value> {
    run.as_array()?.iter().find(|r| s(&r["model"]) == model)
}

fn proof_status(results: &[&Value], second: &[&Value], control_ok: bool) -> (&'static str, String) {
    let compared: Vec<&&Value> = results
        .iter()
        .filter(|r| s(&r["result"]) != "not_verified")
        .collect();
    if compared.is_empty() {
        let why = results
            .iter()
            .map(|r| s(&r["reason"]).to_string())
            .find(|r| !r.is_empty())
            .unwrap_or_else(|| "no table of this job was compared".into());
        return ("not-proven", format!("not compared: {why}"));
    }
    let differ = results
        .iter()
        .chain(second)
        .filter(|r| s(&r["result"]) == "differs")
        .count();
    if differ > 0 {
        return (
            "not-proven",
            format!("{differ} comparison(s) differ — back to review"),
        );
    }
    let unverified = results
        .iter()
        .filter(|r| s(&r["result"]) == "not_verified")
        .count();
    if !control_ok {
        return (
            "not-proven",
            "the planted-difference control did not pass".into(),
        );
    }
    // EKOS RFC 0289: equal except where the data repeats a key and the transformation states no
    // order that says which repeat Kettle kept: never proof.
    let order_dependent = results
        .iter()
        .chain(second)
        .filter(|r| s(&r["result"]) == "order_dependent")
        .count();
    if order_dependent > 0 {
        return (
            "not-proven",
            format!(
                "{order_dependent} table(s) equal except for keys the data repeats in one load with no stated order: which repeat the legacy step kept is not decided"
            ),
        );
    }
    if unverified > 0 {
        return (
            "not-proven",
            format!(
                "{} table(s) equal, {unverified} not compared",
                compared.len()
            ),
        );
    }
    (
        "proven",
        format!("{} table(s) equal on every run", compared.len()),
    )
}

/// Builds the pack's document from the ledger's objects (already narrowed to the current compile).
pub fn build(objects: &[KirObject], i: &Input<'_>) -> anyhow::Result<Value> {
    let latest = latest_by_id(objects);
    let Some(tr) = current_translation(&latest, i.engine, i.project) else {
        anyhow::bail!(
            "no {} translation of `{}` in the ledger: run `lakehouse {} translate` or `verify` first",
            i.engine,
            i.project,
            i.engine
        );
    };
    let hash = s(prop(tr, "translation")).to_string();
    let model_sql: BTreeMap<String, String> = latest
        .iter()
        .filter(|o| {
            kind_is(o, crate::migration_facts::TALEND_TRANSLATION_KIND)
                && s(prop(o, "translation")) == hash
                && s(prop(o, "record")) == "model"
        })
        .filter_map(|o| {
            Some((
                s(prop(o, "name")).to_string(),
                o.properties.get("sql")?.as_str()?.to_string(),
            ))
        })
        .collect();
    let report = prop(tr, "report");
    let n = normalize(i.engine, report, &model_sql);

    // Verification runs: all of the project, the latest of this translation decides.
    let mut runs: Vec<&KirObject> = latest
        .iter()
        .copied()
        .filter(|o| {
            kind_is(o, crate::migration_facts::VERIFICATION_KIND)
                && s(prop(o, "engine")) == i.engine
                && s(prop(o, "project")) == i.project
        })
        .collect();
    runs.sort_by_key(|r| (r.created_at, r.id.0));
    let current_runs: Vec<&KirObject> = runs
        .iter()
        .copied()
        .filter(|r| s(prop(r, "translation")) == hash)
        .collect();
    let decisive = current_runs.last().copied();
    let control_ok =
        decisive.is_some_and(|r| &prop(r, "control")["found_the_planted_difference"] == true);

    let approvals = |record: &str| -> Vec<&KirObject> {
        let mut v: Vec<&KirObject> = latest
            .iter()
            .copied()
            .filter(|o| {
                kind_is(o, crate::migration_facts::APPROVAL_KIND)
                    && s(prop(o, "record")) == record
                    && s(prop(o, "engine")) == i.engine
                    && s(prop(o, "project")) == i.project
            })
            .collect();
        v.sort_by(|a, b| (s(prop(a, "at")), a.id.0).cmp(&(s(prop(b, "at")), b.id.0)));
        v
    };
    let answers = approvals("answer");
    let signoffs = approvals("sign-off");
    let answer_of = |q: &Value| -> Option<&KirObject> {
        answers.iter().copied().find(|a| {
            s(prop(a, "job")) == s(&q["unit"])
                && s(prop(a, "component")) == s(&q["item"])
                && s(prop(a, "kind")) == s(&q["kind"])
        })
    };
    let current_run_ids: Vec<String> = current_runs.iter().map(|r| r.id.0.to_string()).collect();

    // 1. Verdict per job.
    let mut verdicts = Vec::new();
    let mut proven = 0usize;
    for unit in &n.units {
        let models: Vec<&Value> = n.models.iter().filter(|m| s(&m["unit"]) == unit).collect();
        let enabled: Vec<&&Value> = models.iter().filter(|m| m["enabled"] == true).collect();
        let qs: Vec<&Value> = n
            .questions
            .iter()
            .filter(|q| s(&q["unit"]) == unit)
            .collect();
        let answered = qs.iter().filter(|q| answer_of(q).is_some()).count();
        let blocking_open = qs
            .iter()
            .filter(|q| {
                answer_of(q).is_none() && crate::migrate_cmd::is_blocking(i.engine, s(&q["kind"]))
            })
            .count();
        let (status, why) = if enabled.is_empty() {
            let mut gaps: BTreeSet<String> = n
                .items
                .iter()
                .filter(|c| s(&c["unit"]) == unit)
                .filter_map(|c| c["gap"].as_str().map(str::to_string))
                .collect();
            gaps.extend(
                models
                    .iter()
                    .flat_map(|m| m["gaps"].as_array().cloned().unwrap_or_default())
                    .map(|g| s(&g).to_string()),
            );
            let why = if gaps.is_empty() {
                "no data flow to translate".to_string()
            } else {
                gaps.into_iter().take(3).collect::<Vec<_>>().join("; ")
            };
            ("not-migrated", why)
        } else if let Some(run) = decisive {
            let results: Vec<&Value> = models
                .iter()
                .filter_map(|m| result_of(prop(run, "results"), s(&m["name"])))
                .collect();
            let second: Vec<&Value> = models
                .iter()
                .filter_map(|m| result_of(&prop(run, "second_run")["models"], s(&m["name"])))
                .collect();
            let (st, why) = proof_status(&results, &second, control_ok);
            if st == "proven" {
                proven += 1;
                ("proven", why)
            } else {
                ("migrated-not-proven", why)
            }
        } else if !runs.is_empty() {
            (
                "migrated-not-proven",
                "verified only on an earlier translation".to_string(),
            )
        } else {
            ("migrated-not-proven", "no verification run yet".to_string())
        };
        let signed: Vec<Value> = signoffs
            .iter()
            .filter(|x| s(prop(x, "job")) == unit)
            .map(|x| {
                let mut signed_runs: Vec<String> = prop(x, "verifications")
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| s(v).to_string())
                    .collect();
                signed_runs.sort();
                let mut now = current_run_ids.clone();
                now.sort();
                let valid = s(prop(x, "translation")) == hash && signed_runs == now;
                json!({"by": prop(x, "by"), "role": prop(x, "role"), "at": prop(x, "at"), "valid": valid})
            })
            .collect();
        verdicts.push(json!({
            "job": unit, "status": status, "why": why,
            "models": models.len(), "enabled": enabled.len(),
            "questions": qs.len(), "answered": answered, "blocking_open": blocking_open, "sign_offs": signed,
        }));
    }

    let label = ledger_label(&latest, &n.units, i.project);

    // 2. Inventory.
    let mut by_type: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for c in &n.items {
        let e = by_type.entry(s(&c["type"]).to_string()).or_default();
        e.0 += 1;
        if s(&c["fidelity"]) != "gap" {
            e.1 += 1;
        }
    }
    let third_party: Vec<Value> = n
        .items
        .iter()
        .filter(|c| THIRD_PARTY_PREFIXES.iter().any(|p| s(&c["type"]).starts_with(p)))
        .map(|c| json!({"id": c["id"], "type": c["type"], "replacement": "a Python asset in Dagster, written by a person"}))
        .collect();
    let mut ledger_counts: BTreeMap<String, usize> = BTreeMap::new();
    if i.engine == "talend" {
        for o in &latest {
            if let ObjectKind::Custom(k) = &o.kind
                && k.starts_with("Talend")
                && !k.ends_with("Translation")
                && s(prop(o, "project")).eq_ignore_ascii_case(&label)
            {
                *ledger_counts.entry(k.clone()).or_default() += 1;
            }
        }
    }

    // 3. Lineage: job → models → targets, files read; Talend column lineage.
    let lineage: Vec<Value> = n
        .units
        .iter()
        .map(|u| {
            let mut columns: Vec<Value> = latest
                .iter()
                .filter(|o| kind_is(o, "TalendColumnLineage") && s(prop(o, "job")) == u && prop(o, "latest") != false)
                .map(|o| {
                    let origins: Vec<String> = prop(o, "origins")
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(origin_text)
                        .collect();
                    json!({"target": o.name, "from": origins, "gaps": prop(o, "gaps")})
                })
                .collect();
            columns.sort_by(|a, b| s(&a["target"]).cmp(s(&b["target"])));
            json!({
                "job": u,
                "models": n.models.iter().filter(|m| s(&m["unit"]) == u)
                    .map(|m| json!({"name": m["name"], "layer": m["layer"], "target": m["target"], "enabled": m["enabled"]}))
                    .collect::<Vec<_>>(),
                "files": n.files.iter().filter(|f| f["unit"].is_null() || s(&f["unit"]) == u).cloned().collect::<Vec<_>>(),
                "columns": columns,
            })
        })
        .collect();

    // 4. Mapping.
    let mapping: Vec<Value> = n
        .items
        .iter()
        .map(|c| {
            let mut v = c.clone();
            if !i.with_source_text {
                v["original"] = Value::Null;
            }
            v
        })
        .collect();

    // 5. Questions and answers.
    let questions: Vec<Value> = n
        .questions
        .iter()
        .map(|q| {
            let a = answer_of(q);
            json!({
                "job": q["unit"], "item": q["item"], "kind": q["kind"], "question": q["question"],
                "blocking": crate::migrate_cmd::is_blocking(i.engine, s(&q["kind"])),
                "answer": a.map(|a| prop(a, "answer").clone()),
                "by": a.map(|a| prop(a, "by").clone()), "at": a.map(|a| prop(a, "at").clone()),
            })
        })
        .collect();

    // 6. Proof by execution, 9. Reproduce: every run, newest last.
    let proof: Vec<Value> = runs
        .iter()
        .map(|r| {
            let p = |k: &str| prop(r, k);
            json!({
                "id": r.id.0.to_string(), "run": p("run"), "run_day": p("run_day"),
                "current": s(p("translation")) == hash, "decisive": decisive.is_some_and(|d| d.id == r.id),
                "summary": p("summary"), "scope": p("scope"), "data": p("data"),
                "tolerance": p("tolerance_in_words"), "control": p("control"),
                "mutation_score": p("mutation_score"), "coverage": p("coverage"),
                "results": p("results"), "second_run": p("second_run"),
            })
        })
        .collect();
    let reproduce: Vec<Value> = runs
        .iter()
        .map(|r| {
            let p = |k: &str| prop(r, k);
            json!({
                "run": p("run"), "manifest_sha256": p("manifest_sha256"), "translation": p("translation"),
                "tools": p("tools"), "inputs": p("inputs"), "legacy_outputs": p("legacy_outputs"),
                "dbt_outputs": p("dbt_outputs"),
                "commands": [
                    format!("lakehouse {} verify {} --run <run directory> --trino-url <url>", i.engine, i.project),
                    format!("lakehouse migration evidence {} {} --out <dir>", i.engine, i.project),
                ],
            })
        })
        .collect();

    // 7. Ongoing guarantees: the tests shipped with the models.
    let guarantees = guarantees(i.engine, tr, &n, i.dbt_results);

    // 8. Findings.
    let mut findings: Vec<Value> = latest
        .iter()
        .filter(|o| kind_is(o, "TalendFinding") && s(prop(o, "project")).eq_ignore_ascii_case(&label))
        .map(|o| {
            json!({"rule": prop(o, "rule"), "class": prop(o, "class"), "subject": prop(o, "subject"),
                   "job": prop(o, "job"), "message": prop(o, "message")})
        })
        .collect();
    findings
        .sort_by(|a, b| (s(&a["rule"]), s(&a["subject"])).cmp(&(s(&b["rule"]), s(&b["subject"]))));

    // The facts read, for the footer's hash.
    let mut read: Vec<String> = vec![format!("{}:{}", tr.id.0, sha(&tr.properties))];
    for o in runs.iter().chain(&answers).chain(&signoffs) {
        read.push(format!("{}:{}", o.id.0, sha(&o.properties)));
    }
    read.sort();
    let facts_sha256 = crate::migration_facts::sha256_hex(read.join("\n").as_bytes());

    let units = n.units.len();
    Ok(json!({
        "pack_version": PACK_VERSION,
        "brand": i.brand,
        "engine": i.engine,
        "project": i.project,
        "translation": hash,
        "tools": tr.properties.get("tools").cloned().or_else(|| decisive.map(|d| prop(d, "tools").clone())).unwrap_or(Value::Null),
        "summary": {
            "jobs": units,
            "proven": proven,
            "proven_share": if units == 0 { 0.0 } else { (proven as f64 * 1000.0 / units as f64).round() / 10.0 },
            "not_migrated": verdicts.iter().filter(|v| v["status"] == "not-migrated").count(),
            "questions": questions.len(),
            "answered": questions.iter().filter(|q| !q["answer"].is_null()).count(),
            "verification_runs": runs.len(),
        },
        "verdicts": verdicts,
        "inventory": {
            "components_by_type": by_type.iter().map(|(k, (n, t))| json!({"type": k, "count": n, "translated": t})).collect::<Vec<_>>(),
            "ledger": ledger_counts,
            "skipped": n.skipped.iter().map(|(a, b)| json!({"id": a, "why": b})).collect::<Vec<_>>(),
            "third_party": third_party,
        },
        "lineage": lineage,
        "mapping": mapping,
        "questions": questions,
        "proof": proof,
        "guarantees": guarantees,
        "findings": findings,
        "reproduce": reproduce,
        "facts_read": read.len(),
        "facts_sha256": facts_sha256,
    }))
}

fn sha(v: &impl serde::Serialize) -> String {
    let v = canonical(serde_json::to_value(v).unwrap_or_default());
    crate::migration_facts::sha256_hex(v.to_string().as_bytes())[..16].to_string()
}

/// Keys sorted at every level, whatever map the value came from.
fn canonical(v: Value) -> Value {
    match v {
        Value::Object(m) => {
            let sorted: BTreeMap<String, Value> =
                m.into_iter().map(|(k, v)| (k, canonical(v))).collect();
            Value::Object(sorted.into_iter().collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(canonical).collect()),
        o => o,
    }
}

/// The project's name in the ledger (its Talend technical label), which may differ from the name
/// the lakehouse scan gives it: the label most of the report's jobs carry.
fn ledger_label(latest: &[&KirObject], units: &[String], fallback: &str) -> String {
    let mut votes: BTreeMap<String, usize> = BTreeMap::new();
    for o in latest {
        if kind_is(o, "TalendJob") && units.iter().any(|u| u == &o.name) {
            *votes.entry(s(prop(o, "project")).to_string()).or_default() += 1;
        }
    }
    votes
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(k, _)| k)
        .unwrap_or_else(|| fallback.to_string())
}

fn origin_text(o: &Value) -> String {
    match o {
        Value::String(x) => x.clone(),
        Value::Object(m) => m
            .values()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join("."),
        other => other.to_string(),
    }
}

/// The dbt tests the translation wrote, per model, with their last results when given.
fn guarantees(engine: &str, tr: &KirObject, n: &Norm, results: Option<&Value>) -> Value {
    let mut tests: Vec<(String, String)> = Vec::new();
    if engine == "talend" {
        if let Some(files) = prop(tr, "yml").as_object() {
            for (path, text) in files {
                let Ok(doc) = serde_yaml::from_str::<Value>(s(text)) else {
                    continue;
                };
                for m in doc["models"].as_array().into_iter().flatten() {
                    let model = s(&m["name"]).to_string();
                    for key in ["tests", "data_tests"] {
                        for t in m[key].as_array().into_iter().flatten() {
                            tests.push((model.clone(), test_name(t)));
                        }
                    }
                    for c in m["columns"].as_array().into_iter().flatten() {
                        for key in ["tests", "data_tests"] {
                            for t in c[key].as_array().into_iter().flatten() {
                                tests.push((
                                    model.clone(),
                                    format!("{} on {}", test_name(t), s(&c["name"])),
                                ));
                            }
                        }
                    }
                }
                let _ = path;
            }
        }
    } else {
        for m in n.models.iter().filter(|m| s(&m["layer"]) == "test") {
            tests.push((s(&m["unit"]).to_string(), s(&m["name"]).to_string()));
        }
    }
    tests.sort();
    tests.dedup();
    let status: BTreeMap<String, String> = results
        .and_then(|r| r["results"].as_array())
        .into_iter()
        .flatten()
        .map(|r| (s(&r["unique_id"]).to_string(), s(&r["status"]).to_string()))
        .collect();
    let last = |model: &str, test: &str| -> Option<String> {
        let head = test.split(' ').next().unwrap_or(test);
        status
            .iter()
            .find(|(id, _)| id.contains(head) && id.contains(model))
            .map(|(_, st)| st.clone())
    };
    json!({
        "results_given": results.is_some(),
        "tests": tests.iter().map(|(m, t)| json!({"model": m, "test": t, "last": last(m, t)})).collect::<Vec<_>>(),
    })
}

fn test_name(t: &Value) -> String {
    match t {
        Value::String(x) => x.clone(),
        Value::Object(m) => m.keys().next().cloned().unwrap_or_default(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// HTML

fn esc(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for ch in t.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

fn txt(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(x) => esc(x),
        Value::Array(a) => esc(&a
            .iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                o => o.to_string(),
            })
            .collect::<Vec<_>>()
            .join(", ")),
        o => esc(&o.to_string()),
    }
}

const CSS: &str = "body{font:14px/1.45 system-ui,-apple-system,'Segoe UI',sans-serif;color:#1d232a;max-width:1180px;margin:0 auto;padding:24px}\
h1{font-size:24px;margin:0 0 4px}h2{font-size:19px;margin:32px 0 8px;border-bottom:1px solid #d5dae0;padding-bottom:4px}\
h3{font-size:15px;margin:18px 0 6px}table{border-collapse:collapse;width:100%;margin:6px 0 12px}\
th,td{border:1px solid #d5dae0;padding:4px 6px;text-align:left;vertical-align:top;overflow-wrap:anywhere}th{background:#f2f4f7}\
code,pre{font:12px/1.4 ui-monospace,Menlo,Consolas,monospace}pre{background:#f6f8fa;padding:8px;overflow-x:auto;white-space:pre-wrap}\
.proven{background:#e3f4e8}.migrated-not-proven{background:#fdf3dc}.not-migrated{background:#f9e1e1}\
.muted{color:#5b6570}.kpi{display:inline-block;margin:0 24px 8px 0}.kpi b{font-size:22px;display:block}\
nav a{margin-right:12px}details{margin:4px 0}\
@media print{nav{display:none}details{display:block}h2{page-break-before:auto}tr{page-break-inside:avoid}}";

fn status_words(st: &str) -> &'static str {
    match st {
        "proven" => "Proven by execution",
        "migrated-not-proven" => "Migrated, not proven",
        _ => "Not migrated",
    }
}

/// The pack as one HTML file: no script, no external asset.
pub fn render_html(d: &Value) -> String {
    let mut h = String::new();
    let brand = s(&d["brand"]);
    let project = s(&d["project"]);
    let engine = s(&d["engine"]);
    h.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str(&format!(
        "<title>{} — migration evidence: {}</title><style>{CSS}</style></head><body>\n",
        esc(brand),
        esc(project)
    ));
    h.push_str(&format!(
        "<h1>Migration evidence: {} <span class=\"muted\">({})</span></h1>\n",
        esc(project),
        if engine == "talend" {
            "Talend"
        } else {
            "Pentaho"
        }
    ));
    h.push_str(&format!(
        "<p class=\"muted\">{} evidence pack v{} · translation <code>{}</code> · {} facts read, SHA-256 <code>{}</code></p>\n",
        esc(brand),
        d["pack_version"],
        txt(&d["translation"]),
        d["facts_read"],
        txt(&d["facts_sha256"])
    ));
    h.push_str("<nav><a href=\"#verdict\">1 Verdict</a><a href=\"#scope\">2 Scope</a><a href=\"#lineage\">3 Lineage</a><a href=\"#mapping\">4 Mapping</a><a href=\"#questions\">5 Questions</a><a href=\"#proof\">6 Proof</a><a href=\"#guarantees\">7 Guarantees</a><a href=\"#findings\">8 Findings</a><a href=\"#reproduce\">9 Reproduce</a><a href=\"#signoff\">10 Sign-off</a></nav>\n");

    // 1
    let sm = &d["summary"];
    h.push_str("<h2 id=\"verdict\">1. Verdict</h2>\n");
    h.push_str(&format!(
        "<p><span class=\"kpi\"><b>{}%</b>of jobs proven by execution ({} of {})</span><span class=\"kpi\"><b>{}</b>not migrated</span><span class=\"kpi\"><b>{} / {}</b>questions answered</span><span class=\"kpi\"><b>{}</b>verification runs</span></p>\n",
        sm["proven_share"], sm["proven"], sm["jobs"], sm["not_migrated"], sm["answered"], sm["questions"], sm["verification_runs"]
    ));
    h.push_str("<p class=\"muted\">«Proven by execution»: the latest verification run of this translation compared every table of the job equal with the legacy job's own output, on every run, and its planted-difference control passed. Nothing else is called proven.</p>\n");
    h.push_str("<table><tr><th>Job</th><th>Status</th><th>Why</th><th>Models (enabled)</th><th>Questions answered</th><th>Sign-off</th></tr>\n");
    for v in d["verdicts"].as_array().into_iter().flatten() {
        let st = s(&v["status"]);
        let signed = v["sign_offs"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| {
                format!(
                    "{} ({}){}",
                    txt(&x["by"]),
                    txt(&x["role"]),
                    if x["valid"] == true { "" } else { " — stale" }
                )
            })
            .collect::<Vec<_>>()
            .join("<br>");
        h.push_str(&format!(
            "<tr class=\"{st}\"><td>{}</td><td>{}</td><td>{}</td><td>{} ({})</td><td>{} / {}</td><td>{}</td></tr>\n",
            txt(&v["job"]),
            status_words(st),
            txt(&v["why"]),
            v["models"],
            v["enabled"],
            v["answered"],
            if v["blocking_open"].as_u64().unwrap_or(0) > 0 {
                format!("{} ({} blocking open)", v["questions"], v["blocking_open"])
            } else {
                v["questions"].to_string()
            },
            if signed.is_empty() { "—".into() } else { signed }
        ));
    }
    h.push_str("</table>\n");

    // 2
    let inv = &d["inventory"];
    h.push_str("<h2 id=\"scope\">2. Scope and inventory</h2>\n");
    if let Some(l) = inv["ledger"].as_object().filter(|l| !l.is_empty()) {
        h.push_str("<p>What EKOS read: ");
        h.push_str(
            &l.iter()
                .map(|(k, v)| format!("{} {}", v, esc(k)))
                .collect::<Vec<_>>()
                .join(", "),
        );
        h.push_str("</p>\n");
    }
    h.push_str("<table><tr><th>Component type</th><th>Count</th><th>Translated</th></tr>\n");
    for c in inv["components_by_type"].as_array().into_iter().flatten() {
        h.push_str(&format!(
            "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>\n",
            txt(&c["type"]),
            c["count"],
            c["translated"]
        ));
    }
    h.push_str("</table>\n");
    let tp = inv["third_party"].as_array().cloned().unwrap_or_default();
    if !tp.is_empty() {
        h.push_str("<h3>Not migrated by EKOS (third-party and web components)</h3><table><tr><th>Component</th><th>Type</th><th>Suggested replacement</th></tr>\n");
        for c in &tp {
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                txt(&c["id"]),
                txt(&c["type"]),
                txt(&c["replacement"])
            ));
        }
        h.push_str("</table>\n");
    }
    let sk = inv["skipped"].as_array().cloned().unwrap_or_default();
    if !sk.is_empty() {
        h.push_str(&format!("<details><summary>{} components outside every data flow</summary><table><tr><th>Component</th><th>Why</th></tr>\n", sk.len()));
        for c in &sk {
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}</td></tr>\n",
                txt(&c["id"]),
                txt(&c["why"])
            ));
        }
        h.push_str("</table></details>\n");
    }

    // 3
    h.push_str("<h2 id=\"lineage\">3. Lineage</h2>\n");
    for l in d["lineage"].as_array().into_iter().flatten() {
        let models = l["models"].as_array().cloned().unwrap_or_default();
        if models.is_empty() && l["columns"].as_array().is_none_or(|c| c.is_empty()) {
            continue;
        }
        h.push_str(&format!("<h3>{}</h3><table><tr><th>Model</th><th>Layer</th><th>Target</th><th>Enabled</th></tr>\n", txt(&l["job"])));
        for m in &models {
            h.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                txt(&m["name"]),
                txt(&m["layer"]),
                txt(&m["target"]),
                if m["enabled"] == true { "yes" } else { "no" }
            ));
        }
        h.push_str("</table>\n");
        let files = l["files"].as_array().cloned().unwrap_or_default();
        if !files.is_empty() {
            h.push_str(&format!(
                "<p>Files read: {}</p>\n",
                files
                    .iter()
                    .map(|f| format!("<code>{}</code>", txt(&f["file"])))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let cols = l["columns"].as_array().cloned().unwrap_or_default();
        if !cols.is_empty() {
            h.push_str(&format!("<details><summary>{} target columns, column-level lineage</summary><table><tr><th>Target column</th><th>From</th><th>Gaps</th></tr>\n", cols.len()));
            for c in &cols {
                h.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                    txt(&c["target"]),
                    txt(&c["from"]),
                    txt(&c["gaps"])
                ));
            }
            h.push_str("</table></details>\n");
        }
    }

    // 4
    h.push_str("<h2 id=\"mapping\">4. Component-by-component mapping</h2>\n");
    let mut by_unit: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for c in d["mapping"].as_array().into_iter().flatten() {
        by_unit
            .entry(s(&c["unit"]).to_string())
            .or_default()
            .push(c);
    }
    for (u, items) in &by_unit {
        h.push_str(&format!("<h3>{}</h3><table><tr><th>Component</th><th>Type</th><th>Fidelity</th><th>Notes / gap</th><th>Models</th></tr>\n", esc(u)));
        for c in items {
            let mut notes = txt(&c["notes"]);
            if !c["gap"].is_null() {
                notes = format!(
                    "<b>gap:</b> {}{}",
                    txt(&c["gap"]),
                    if notes.is_empty() {
                        String::new()
                    } else {
                        format!("<br>{notes}")
                    }
                );
            }
            let mut extra = String::new();
            if let Some(sql) = c["sql"].as_str() {
                extra.push_str(&format!(
                    "<details><summary>SQL</summary><pre>{}</pre></details>",
                    esc(sql)
                ));
            }
            if let Some(orig) = c["original"].as_str() {
                extra.push_str(&format!(
                    "<details><summary>Original configuration</summary><pre>{}</pre></details>",
                    esc(orig)
                ));
            }
            h.push_str(&format!(
                "<tr><td>{}{}</td><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                txt(&c["name"]),
                extra,
                txt(&c["type"]),
                txt(&c["fidelity"]),
                notes,
                txt(&c["models"])
            ));
        }
        h.push_str("</table>\n");
    }
    if d["mapping"]
        .as_array()
        .is_some_and(|m| m.iter().all(|c| c["original"].is_null()))
    {
        h.push_str("<p class=\"muted\">Source text withheld: the pack was written without <code>--with-source-text</code>.</p>\n");
    }

    // 5
    h.push_str("<h2 id=\"questions\">5. Questions and answers</h2>\n");
    let qs = d["questions"].as_array().cloned().unwrap_or_default();
    if qs.is_empty() {
        h.push_str("<p>The translation asked no question.</p>\n");
    } else {
        h.push_str("<table><tr><th>Job / component</th><th>Kind</th><th>Question</th><th>Answer</th><th>By, when</th></tr>\n");
        for q in &qs {
            h.push_str(&format!(
                "<tr><td>{} / {}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                txt(&q["job"]),
                txt(&q["item"]),
                txt(&q["kind"]),
                txt(&q["question"]),
                if q["answer"].is_null() {
                    "<i>open</i>".to_string()
                } else {
                    txt(&q["answer"])
                },
                if q["by"].is_null() {
                    String::new()
                } else {
                    format!("{}, {}", txt(&q["by"]), txt(&q["at"]))
                }
            ));
        }
        h.push_str("</table>\n");
    }

    // 6
    h.push_str("<h2 id=\"proof\">6. Proof by execution</h2>\n");
    let runs = d["proof"].as_array().cloned().unwrap_or_default();
    if runs.is_empty() {
        h.push_str("<p>No verification run is recorded: nothing in this pack is proven by execution.</p>\n");
    }
    for r in &runs {
        h.push_str(&format!(
            "<h3>Run {}{}</h3><p>{}</p><p class=\"muted\">Scope: {} · data: {} · tolerance: {} · run day: {}</p>\n",
            txt(&r["run"]),
            if r["decisive"] == true { " — decides the verdict" } else if r["current"] == true { "" } else { " — an earlier translation" },
            txt(&r["summary"]), txt(&r["scope"]), txt(&r["data"]), txt(&r["tolerance"]), txt(&r["run_day"])
        ));
        let c = &r["control"];
        h.push_str(&format!(
            "<p>Planted-difference control: {}</p>\n",
            if c["found_the_planted_difference"] == true {
                "passed — a difference planted in a compared table was found".to_string()
            } else {
                format!("not passed ({})", txt(&c["why"]))
            }
        ));
        let ms = &r["mutation_score"];
        if !ms.is_null() {
            h.push_str(&format!(
                "<p>Mutation check: {} of {} mutants killed over {} models; {} surviving without a person's reason.</p>\n",
                ms["killed"], ms["scored"], ms["models"], ms["unexplained"]
            ));
        }
        for (label, rows) in [
            ("Run 1", &r["results"]),
            ("Run 2 (incremental)", &r["second_run"]["models"]),
        ] {
            let rows = rows.as_array().cloned().unwrap_or_default();
            if rows.is_empty() {
                continue;
            }
            h.push_str(&format!("<table><tr><th colspan=\"6\">{label}</th></tr><tr><th>Model</th><th>Table</th><th>Result</th><th>Rows legacy / dbt</th><th>Left out of the comparison</th><th>Mutants killed</th></tr>\n"));
            for m in &rows {
                let res = s(&m["result"]);
                let cls = match res {
                    "equal" => "proven",
                    "differs" => "not-migrated",
                    // EKOS RFC 0289: order-dependent and not compared are both "not proven".
                    _ => "migrated-not-proven",
                };
                let rows_txt = if m["legacy_rows"].is_null() && m["rows"].is_null() {
                    String::new()
                } else if !m["rows"].is_null() {
                    format!("{} / {}", m["rows"], m["rows"])
                } else {
                    format!("{} / {}", m["legacy_rows"], m["dbt_rows"])
                };
                let mut detail = txt(&m["reason"]);
                if res == "order_dependent" {
                    detail = format!(
                        "equal except for {} key(s) repeated in one load with no stated order; columns: {}",
                        m["undecided_keys"],
                        m["order_columns"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(txt)
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                if res == "differs" {
                    detail = format!(
                        "only legacy {}, only dbt {}; columns: {}{}",
                        m["only_legacy_count"],
                        m["only_dbt_count"],
                        m["differs_in"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|c| txt(&c["column"]))
                            .collect::<Vec<_>>()
                            .join(", "),
                        if m["job_error_lines"].is_null() {
                            String::new()
                        } else {
                            format!(
                                "; the legacy job wrote {} error line(s)",
                                m["job_error_lines"]
                            )
                        }
                    );
                }
                let excluded = m["excluded"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|e| format!("{} ({})", txt(&e[0]), txt(&e[1])))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mutation = if m["mutation"].is_null() {
                    String::new()
                } else {
                    format!("{} / {}", m["mutation"]["killed"], m["mutation"]["scored"])
                };
                h.push_str(&format!(
                    "<tr class=\"{cls}\"><td><code>{}</code></td><td>{}</td><td>{}{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                    txt(&m["model"]), txt(&m["table"]), if res == "not_verified" { "not compared" } else { res },
                    if detail.is_empty() { String::new() } else { format!("<br><span class=\"muted\">{detail}</span>") },
                    rows_txt, excluded, mutation
                ));
            }
            h.push_str("</table>\n");
        }
        let ne = r["coverage"]["not_exercised"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !ne.is_empty() {
            h.push_str(&format!(
                "<p>Paths not exercised by the test data: {}</p>\n",
                ne.iter()
                    .map(|n| format!("{} / {}", txt(&n["transformation"]), txt(&n["step"])))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    // 7
    h.push_str("<h2 id=\"guarantees\">7. Ongoing guarantees</h2>\n");
    let tests = d["guarantees"]["tests"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if tests.is_empty() {
        h.push_str("<p>The dbt project ships no test for these models.</p>\n");
    } else {
        h.push_str(&format!(
            "<p>{} dbt tests ship with the models and run on every build.{}</p><table><tr><th>Model</th><th>Test</th><th>Last result</th></tr>\n",
            tests.len(),
            if d["guarantees"]["results_given"] == true { "" } else { " No run result was given: «not run yet»." }
        ));
        for t in &tests {
            h.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td></tr>\n",
                txt(&t["model"]),
                txt(&t["test"]),
                if t["last"].is_null() {
                    "not run yet".into()
                } else {
                    txt(&t["last"])
                }
            ));
        }
        h.push_str("</table>\n");
    }

    // 8
    h.push_str("<h2 id=\"findings\">8. Findings in the legacy jobs</h2>\n");
    let fs = d["findings"].as_array().cloned().unwrap_or_default();
    if fs.is_empty() {
        h.push_str("<p>No finding is recorded for this project.</p>\n");
    } else {
        h.push_str("<p class=\"muted\">What the legacy jobs did that looks wrong or unused — hypotheses for a person to confirm, kept as the old system did unless a question's answer says otherwise.</p><table><tr><th>Rule</th><th>Class</th><th>Subject</th><th>Finding</th></tr>\n");
        for f in &fs {
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                txt(&f["rule"]),
                txt(&f["class"]),
                txt(&f["subject"]),
                txt(&f["message"])
            ));
        }
        h.push_str("</table>\n");
    }

    // 9
    h.push_str("<h2 id=\"reproduce\">9. Reproduce</h2>\n");
    h.push_str(&format!(
        "<p>Tools: <code>{}</code></p>\n",
        txt(&d["tools"])
    ));
    for r in d["reproduce"].as_array().into_iter().flatten() {
        h.push_str(&format!(
            "<h3>Run {}</h3><p>Manifest SHA-256 <code>{}</code>, translation <code>{}</code>, tools <code>{}</code></p><pre>{}</pre>\n",
            txt(&r["run"]), txt(&r["manifest_sha256"]), txt(&r["translation"]), txt(&r["tools"]),
            r["commands"].as_array().into_iter().flatten().map(|c| esc(s(c))).collect::<Vec<_>>().join("\n")
        ));
        for (label, key) in [("Inputs", "inputs"), ("Legacy outputs", "legacy_outputs")] {
            let rows = r[key].as_array().cloned().unwrap_or_default();
            h.push_str(&format!("<details><summary>{label}: {} files</summary><table><tr><th>File</th><th>SHA-256</th></tr>\n", rows.len()));
            for x in &rows {
                h.push_str(&format!(
                    "<tr><td>{}</td><td><code>{}</code></td></tr>\n",
                    txt(&x["path"]),
                    txt(&x["sha256"])
                ));
            }
            h.push_str("</table></details>\n");
        }
        let rows = r["dbt_outputs"].as_array().cloned().unwrap_or_default();
        h.push_str(&format!("<details><summary>dbt outputs: {} models</summary><table><tr><th>Model</th><th>Rows</th><th>SHA-256 of the compared rows</th></tr>\n", rows.len()));
        for x in &rows {
            h.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td><code>{}</code></td></tr>\n",
                txt(&x["model"]),
                x["rows"],
                txt(&x["sha256"])
            ));
        }
        h.push_str("</table></details>\n");
    }

    // 10
    h.push_str("<h2 id=\"signoff\">10. Sign-off</h2>\n");
    let mut any = false;
    h.push_str(
        "<table><tr><th>Job</th><th>Name</th><th>Role</th><th>Date</th><th>State</th></tr>\n",
    );
    for v in d["verdicts"].as_array().into_iter().flatten() {
        for x in v["sign_offs"].as_array().into_iter().flatten() {
            any = true;
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                txt(&v["job"]),
                txt(&x["by"]),
                txt(&x["role"]),
                txt(&x["at"]),
                if x["valid"] == true {
                    "valid"
                } else {
                    "stale — the job was translated or verified again after it was signed"
                }
            ));
        }
    }
    if !any {
        h.push_str("<tr><td colspan=\"5\">No job is signed off yet.</td></tr>\n");
    }
    h.push_str("</table>\n");
    h.push_str(&format!(
        "<p class=\"muted\">Written by {} from ledger facts only; the same ledger writes the same file. Facts SHA-256 {}.</p>\n</body></html>\n",
        esc(brand),
        txt(&d["facts_sha256"])
    ));
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_kir::KirId;

    fn obj(kind: &str, seed: &str, props: Value) -> KirObject {
        let mut o = KirObject::new(seed.to_string(), ObjectKind::Custom(kind.into()));
        o.id = KirId(uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_URL,
            seed.as_bytes(),
        ));
        o.created_at = chrono::DateTime::from_timestamp(1_700_000_000, 0).expect("time");
        if let Value::Object(m) = props {
            o.properties.extend(m);
        }
        o
    }

    fn translation() -> KirObject {
        obj(
            crate::migration_facts::TALEND_TRANSLATION_KIND,
            "t",
            json!({
                "record": "project", "project": "P", "translation": "h1",
                "report": {
                    "project": "P", "jobs": ["jA", "jB", "jC"],
                    "components": [
                        {"id": "jA:out", "job": "jA", "component": "out", "component_type": "tDBOutput", "fidelity": "exact", "notes": [], "gap": null, "models": ["m_a"]},
                        {"id": "jC:x", "job": "jC", "component": "x", "component_type": "tRESTClient", "fidelity": "gap", "notes": [], "gap": "a web call", "models": []}
                    ],
                    "models": [
                        {"name": "m_a", "layer": "gold", "job": "jA", "target": "A", "enabled": true, "fidelity": "exact", "gaps": [], "rule": "reload"},
                        {"name": "m_b", "layer": "gold", "job": "jB", "target": "B", "enabled": true, "fidelity": "rewritten", "gaps": [], "rule": "reload"}
                    ],
                    "questions": [{"job": "jB", "component": "out", "kind": "append", "question": "Is it?"}],
                    "skipped": [], "files": []
                }
            }),
        )
    }

    fn run(result_b: &str, control: bool) -> KirObject {
        obj(
            crate::migration_facts::VERIFICATION_KIND,
            &format!("run-{result_b}-{control}"),
            json!({
                "engine": "talend", "project": "P", "run": "r1", "translation": "h1",
                "results": [
                    {"model": "m_a", "table": "A", "result": "equal", "rows": 3},
                    {"model": "m_b", "table": "B", "result": result_b, "legacy_rows": 2, "dbt_rows": 3}
                ],
                "second_run": null,
                "control": {"ran": control, "found_the_planted_difference": control},
            }),
        )
    }

    fn input() -> Input<'static> {
        Input {
            engine: "talend",
            project: "P",
            brand: "EKOS",
            with_source_text: false,
            dbt_results: None,
        }
    }

    #[test]
    fn verified_only_with_a_passing_run_and_control() {
        let d = build(&[translation(), run("differs", true)], &input()).unwrap();
        let st: Vec<(&str, &str)> = d["verdicts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| (s(&v["job"]), s(&v["status"])))
            .collect();
        assert_eq!(
            st,
            [
                ("jA", "proven"),
                ("jB", "migrated-not-proven"),
                ("jC", "not-migrated")
            ]
        );
        assert_eq!(d["summary"]["proven"], 1);
        // The control did not pass: nothing is proven.
        let d = build(&[translation(), run("equal", false)], &input()).unwrap();
        assert_eq!(d["summary"]["proven"], 0);
        // No run at all.
        let d = build(&[translation()], &input()).unwrap();
        assert_eq!(d["summary"]["proven"], 0);
        assert!(render_html(&d).contains("No verification run is recorded"));
        let d = build(&[translation(), run("equal", true)], &input()).unwrap();
        assert_eq!(d["summary"]["proven"], 2);
        assert_eq!(d["inventory"]["third_party"][0]["type"], "tRESTClient");
    }

    /// EKOS RFC 0289: equal up to the arrival order of repeated keys is never proof.
    #[test]
    fn an_order_dependent_table_is_not_proof() {
        let d = build(&[translation(), run("order_dependent", true)], &input()).unwrap();
        assert_eq!(d["summary"]["proven"], 1);
        let jb = d["verdicts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| s(&v["job"]) == "jB")
            .unwrap();
        assert_eq!(s(&jb["status"]), "migrated-not-proven");
        assert!(s(&jb["why"]).contains("no stated order"), "{jb}");
    }

    #[test]
    fn the_same_ledger_writes_the_same_bytes_and_no_external_asset() {
        let mut objects = vec![translation(), run("equal", true)];
        let a = render_html(&build(&objects, &input()).unwrap());
        objects.reverse();
        let b = render_html(&build(&objects, &input()).unwrap());
        assert_eq!(a, b);
        assert!(
            !a.contains("http://") && !a.contains("https://") && !a.contains("<script"),
            "external reference"
        );
    }

    #[test]
    fn a_sign_off_goes_stale_when_the_runs_change() {
        let r = run("equal", true);
        let signed = |runs: Vec<String>| {
            obj(
                crate::migration_facts::APPROVAL_KIND,
                &format!("so-{}", runs.len()),
                json!({"record": "sign-off", "engine": "talend", "project": "P", "job": "jA", "role": "data owner",
                       "by": "Ana", "at": "2026-12-09T10:00:00Z", "translation": "h1", "verifications": runs}),
            )
        };
        let d = build(
            &[translation(), r.clone(), signed(vec![r.id.0.to_string()])],
            &input(),
        )
        .unwrap();
        assert_eq!(d["verdicts"][0]["sign_offs"][0]["valid"], true);
        let d = build(&[translation(), r, signed(vec![])], &input()).unwrap();
        assert_eq!(d["verdicts"][0]["sign_offs"][0]["valid"], false);
        assert!(render_html(&d).contains("stale"));
    }

    #[test]
    fn an_answer_closes_its_question() {
        let a = obj(
            crate::migration_facts::APPROVAL_KIND,
            "ans",
            json!({"record": "answer", "engine": "talend", "project": "P", "job": "jB", "component": "out",
                   "kind": "append", "answer": "Yes: append only", "by": "Ana", "at": "2026-12-09T10:00:00Z"}),
        );
        let d = build(&[translation(), a], &input()).unwrap();
        assert_eq!(d["questions"][0]["answer"], "Yes: append only");
        assert_eq!(d["summary"]["answered"], 1);
    }
}
