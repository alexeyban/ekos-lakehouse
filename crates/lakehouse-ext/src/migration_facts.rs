//! EKOS RFC 0287: the facts a migration's evidence pack reads — Talend translations, verification
//! runs, engineers' answers and sign-offs. Counts, hashes, column names and reasons; never a row
//! value (the RFC 0192 rule for lakehouse facts): a verification report's sample rows and a job's
//! error lines are left out.

use ekos_kir::{KirId, KirObject, ObjectKind};
use ekos_ledger::provenance::WriteContext;
use ekos_ledger::{KnowledgeReader, KnowledgeStore};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use uuid::Uuid;

use crate::evidence::prop;

pub const TALEND_TRANSLATION_KIND: &str = "TalendTranslation";
pub const VERIFICATION_KIND: &str = "VerificationRun";
/// Answers and sign-offs are `LakehouseApproval` records (`record`: `answer` / `sign-off`).
pub const APPROVAL_KIND: &str = crate::facts::APPROVAL_KIND;

fn det_id(seed: &str) -> KirId {
    KirId(Uuid::new_v5(&Uuid::NAMESPACE_URL, seed.as_bytes()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn with_context<T>(
    store: &dyn KnowledgeStore,
    run: &str,
    stage: &str,
    f: impl FnOnce() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    store.set_write_context(Some(WriteContext {
        run_id: run.to_string(),
        stage: format!("lakehouse:{stage}"),
        source_artifact_id: None,
    }));
    let out = f();
    store.set_write_context(None);
    out
}

/// The tool versions a fact records.
pub fn tools() -> Value {
    json!({
        "ekos_lakehouse": env!("CARGO_PKG_VERSION"),
        "ekos_lakehouse_commit": env!("EKOS_LH_COMMIT"),
        "ekos": env!("EKOS_LH_EKOS_VERSION"),
        "ekos_rev": env!("EKOS_LH_EKOS_REV"),
    })
}

/// A translation's hash: of its report and the files it wrote.
pub fn translation_hash(report: &Value, files: &BTreeMap<String, String>) -> String {
    let text = format!(
        "{}{}",
        report,
        serde_json::to_string(files).unwrap_or_default()
    );
    sha256_hex(text.as_bytes())[..16].to_string()
}

/// Records a Talend translation as `PentahoTranslation` records a Pentaho one (RFC 0204): one fact
/// per model (with its SQL) and one with the whole report. Returns the translation's hash.
pub fn record_talend_translation(
    store: &dyn KnowledgeStore,
    t: &ekos_lakehouse_talend_dbt::Translation,
) -> anyhow::Result<String> {
    let report = serde_json::to_value(&t.report)?;
    let hash = translation_hash(&report, &t.files);
    let project = t.report.project.clone();
    with_context(store, &hash, "talend-translate", || {
        for m in &t.report.models {
            let mut obj = KirObject::new(
                format!("{} → {} ({})", m.job, m.name, m.fidelity.as_str()),
                ObjectKind::Custom(TALEND_TRANSLATION_KIND.into()),
            );
            obj.id = det_id(&format!("talend-translation:{project}:{}:{hash}", m.name));
            let Value::Object(map) = serde_json::to_value(m)? else {
                unreachable!("a struct serializes to an object")
            };
            obj.properties.extend(map);
            obj.properties.insert("record".into(), json!("model"));
            obj.properties.insert("project".into(), json!(project));
            obj.properties.insert("translation".into(), json!(hash));
            if let Some(sql) = t.files.get(&m.path) {
                obj.properties.insert("sql".into(), json!(sql));
            }
            store.append_object(&obj)?;
        }
        let mut obj = KirObject::new(
            format!("Talend project {project} translation"),
            ObjectKind::Custom(TALEND_TRANSLATION_KIND.into()),
        );
        obj.id = det_id(&format!("talend-translation:{project}:{hash}"));
        obj.properties.insert("record".into(), json!("project"));
        obj.properties.insert("project".into(), json!(project));
        obj.properties.insert("translation".into(), json!(hash));
        obj.properties.insert("report".into(), report.clone());
        // The dbt files besides the models (tests, sources, the orchestration manifest).
        let others: BTreeMap<&String, &String> = t
            .files
            .iter()
            .filter(|(p, _)| p.ends_with(".yml"))
            .collect();
        obj.properties.insert("yml".into(), json!(others));
        obj.properties.insert("tools".into(), tools());
        store.append_object(&obj)?;
        Ok(hash.clone())
    })
}

/// A model's verification result without row values: result, counts, the columns compared, left
/// out and differing, the reason, the mutation check; job errors only as a count.
pub fn sanitized_check(m: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for k in [
        "model",
        "table",
        "result",
        "reason",
        "rows",
        "dbt_rows",
        "legacy_rows",
        "only_dbt_count",
        "only_legacy_count",
        "columns",
        "excluded",
        "tolerance_applied",
        "mutation",
        // EKOS RFC 0289: how many keys, and which columns, no stated order decides.
        "undecided_keys",
        "order_columns",
    ] {
        if let Some(v) = m.get(k) {
            out.insert(k.into(), v.clone());
        }
    }
    if let Some(cols) = m["by_column"]["columns"].as_array() {
        let differing: Vec<Value> = cols
            .iter()
            .map(|c| {
                json!({
                    "column": c["column"],
                    "only_dbt": c["only_dbt_count"],
                    "only_legacy": c["only_legacy_count"],
                })
            })
            .collect();
        out.insert("differs_in".into(), json!(differing));
    }
    if let Some(e) = m["job_errors"].as_array().filter(|e| !e.is_empty()) {
        out.insert("job_error_lines".into(), json!(e.len()));
    }
    Value::Object(out)
}

/// Each file under `dir`, relative path → SHA-256, sorted.
pub fn hashes_under(dir: &Path) -> Vec<(String, String)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(bytes) = std::fs::read(&p) {
                let rel = p.strip_prefix(base).unwrap_or(&p).display().to_string();
                out.push((rel, sha256_hex(&bytes)));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

/// What a verification command hands over.
pub struct Verification<'a> {
    pub engine: &'a str,
    pub project: &'a str,
    pub run_dir: &'a Path,
    pub report: &'a Value,
    pub outputs: &'a BTreeMap<String, (usize, String)>,
    pub translation: &'a str,
    /// The jobs (Talend) or transformations (Pentaho) the run ran.
    pub jobs: Vec<String>,
}

/// The `VerificationRun` id: engine, project and the run's manifest, so recording the same run
/// again writes the same fact.
pub fn verification_id(engine: &str, project: &str, manifest_sha256: &str) -> KirId {
    det_id(&format!(
        "verification-run:{engine}:{project}:{manifest_sha256}"
    ))
}

pub fn record_verification(
    store: &dyn KnowledgeStore,
    v: &Verification<'_>,
) -> anyhow::Result<KirId> {
    let manifest = std::fs::read(v.run_dir.join("out").join("manifest.json")).unwrap_or_default();
    let manifest_sha256 = sha256_hex(&manifest);
    let run = v
        .run_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut inputs: Vec<(String, String)> = Vec::new();
    for d in ["inputs", "inputs-r2"] {
        inputs.extend(
            hashes_under(&v.run_dir.join(d))
                .into_iter()
                .map(|(p, h)| (format!("{d}/{p}"), h)),
        );
    }
    let legacy: Vec<(String, String)> = hashes_under(&v.run_dir.join("out").join("dumps"));
    let checks = |r: &Value| -> Vec<Value> {
        r["models"]
            .as_array()
            .into_iter()
            .flatten()
            .map(sanitized_check)
            .collect()
    };
    let second = (!v.report["second_run"].is_null()).then(|| {
        json!({
            "models": checks(&v.report["second_run"]),
            "summary": v.report["second_run"]["summary"],
        })
    });
    let id = verification_id(v.engine, v.project, &manifest_sha256);
    with_context(store, &manifest_sha256[..12], "verify", || {
        let mut obj = KirObject::new(
            format!("{} {} verification run {run}", v.engine, v.project),
            ObjectKind::Custom(VERIFICATION_KIND.into()),
        );
        obj.id = id;
        let p = &mut obj.properties;
        p.insert("engine".into(), json!(v.engine));
        p.insert("project".into(), json!(v.project));
        p.insert("run".into(), json!(run));
        p.insert("manifest_sha256".into(), json!(manifest_sha256));
        p.insert("run_day".into(), v.report["run_day"].clone());
        p.insert("jobs".into(), json!(v.jobs));
        p.insert(
            "inputs".into(),
            json!(
                inputs
                    .iter()
                    .map(|(a, b)| json!({"path": a, "sha256": b}))
                    .collect::<Vec<_>>()
            ),
        );
        p.insert(
            "legacy_outputs".into(),
            json!(
                legacy
                    .iter()
                    .map(|(a, b)| json!({"path": a, "sha256": b}))
                    .collect::<Vec<_>>()
            ),
        );
        p.insert(
            "dbt_outputs".into(),
            json!(
                v.outputs
                    .iter()
                    .map(|(m, (rows, h))| json!({"model": m, "rows": rows, "sha256": h}))
                    .collect::<Vec<_>>()
            ),
        );
        p.insert("results".into(), json!(checks(v.report)));
        p.insert("second_run".into(), second.clone().unwrap_or(Value::Null));
        for k in [
            "control",
            "mutation_score",
            "scope",
            "data",
            "tolerance_in_words",
            "summary",
            "coverage",
        ] {
            p.insert(k.into(), v.report[k].clone());
        }
        p.insert("translation".into(), json!(v.translation));
        p.insert("tools".into(), tools());
        store.append_object(&obj)?;
        Ok(id)
    })
}

/// The newest object of `kind` per id (the ledger keeps every version).
fn latest(reader: &dyn KnowledgeReader, kind: &str) -> anyhow::Result<Vec<KirObject>> {
    let want = ObjectKind::Custom(kind.into());
    let mut by_id: BTreeMap<String, KirObject> = BTreeMap::new();
    for o in reader.all_objects()? {
        if o.kind != want {
            continue;
        }
        let key = o.id.0.to_string();
        if by_id
            .get(&key)
            .is_none_or(|old| o.created_at >= old.created_at)
        {
            by_id.insert(key, o);
        }
    }
    Ok(by_id.into_values().collect())
}

/// The verification runs of a project, oldest run first (by run name, then id).
pub fn verifications(
    reader: &dyn KnowledgeReader,
    engine: &str,
    project: &str,
) -> anyhow::Result<Vec<KirObject>> {
    let mut out: Vec<KirObject> = latest(reader, VERIFICATION_KIND)?
        .into_iter()
        .filter(|o| prop(o, "engine") == engine && prop(o, "project") == project)
        .collect();
    out.sort_by(|a, b| (prop(a, "run").as_str(), a.id.0).cmp(&(prop(b, "run").as_str(), b.id.0)));
    Ok(out)
}

/// Answers and sign-offs of a project (`LakehouseApproval` records), sorted by id.
pub fn approvals(
    reader: &dyn KnowledgeReader,
    engine: &str,
    project: &str,
    record: &str,
) -> anyhow::Result<Vec<KirObject>> {
    Ok(latest(reader, APPROVAL_KIND)?
        .into_iter()
        .filter(|o| {
            prop(o, "record") == record
                && prop(o, "engine") == engine
                && prop(o, "project") == project
        })
        .collect())
}

/// An engineer's answer to a translation's question (human-only: catalogue class `review`).
pub struct Answer<'a> {
    pub engine: &'a str,
    pub project: &'a str,
    pub job: &'a str,
    pub component: &'a str,
    pub kind: &'a str,
    pub question: &'a str,
    pub text: &'a str,
    pub by: &'a str,
    pub at: &'a str,
}

pub fn record_answer(store: &dyn KnowledgeStore, a: &Answer<'_>) -> anyhow::Result<KirId> {
    let id = det_id(&format!(
        "migration-answer:{}:{}:{}:{}:{}",
        a.engine, a.project, a.job, a.component, a.kind
    ));
    with_context(store, a.at, "migration-answer", || {
        let mut obj = KirObject::new(
            format!("answer: {}:{} ({})", a.job, a.component, a.kind),
            ObjectKind::Custom(APPROVAL_KIND.into()),
        );
        obj.id = id;
        let p = &mut obj.properties;
        for (k, v) in [
            ("record", "answer"),
            ("engine", a.engine),
            ("project", a.project),
            ("job", a.job),
            ("component", a.component),
            ("kind", a.kind),
            ("question", a.question),
            ("answer", a.text),
            ("by", a.by),
            ("at", a.at),
        ] {
            p.insert(k.into(), json!(v));
        }
        store.append_object(&obj)?;
        Ok(id)
    })
}

/// A person's sign-off on a job: what it signs is the job's verification runs and translation,
/// so a later run or translation makes it stale (computed on read).
pub struct SignOff<'a> {
    pub engine: &'a str,
    pub project: &'a str,
    pub job: &'a str,
    pub role: &'a str,
    pub by: &'a str,
    pub at: &'a str,
    pub verifications: Vec<String>,
    pub translation: &'a str,
}

pub fn record_signoff(store: &dyn KnowledgeStore, s: &SignOff<'_>) -> anyhow::Result<KirId> {
    let id = det_id(&format!(
        "migration-signoff:{}:{}:{}:{}:{}",
        s.engine, s.project, s.job, s.role, s.by
    ));
    with_context(store, s.at, "migration-sign-off", || {
        let mut obj = KirObject::new(
            format!("sign-off: {} ({}, {})", s.job, s.role, s.by),
            ObjectKind::Custom(APPROVAL_KIND.into()),
        );
        obj.id = id;
        let p = &mut obj.properties;
        for (k, v) in [
            ("record", "sign-off"),
            ("engine", s.engine),
            ("project", s.project),
            ("job", s.job),
            ("role", s.role),
            ("by", s.by),
            ("at", s.at),
            ("translation", s.translation),
        ] {
            p.insert(k.into(), json!(v));
        }
        p.insert("verifications".into(), json!(s.verifications));
        store.append_object(&obj)?;
        Ok(id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_keeps_no_row_value() {
        let m = json!({
            "model": "m", "table": "T", "result": "differs", "dbt_rows": 5, "legacy_rows": 3,
            "only_dbt": [["SECRET-VALUE-1", "x"]], "only_legacy": [["SECRET-VALUE-2"]],
            "only_dbt_count": 1, "only_legacy_count": 1,
            "by_column": {"basis": "column", "columns": [
                {"column": "LB", "only_dbt": ["SECRET-VALUE-3"], "only_dbt_count": 1}]},
            "job_errors": ["Batch entry 0 UPDATE t SET a = 'SECRET-VALUE-4'"],
            "columns": ["LB"], "excluded": [["DT", "clock"]]
        });
        let s = sanitized_check(&m).to_string();
        assert!(!s.contains("SECRET-VALUE"), "{s}");
        assert!(
            s.contains("\"differs_in\"")
                && s.contains("\"LB\"")
                && s.contains("\"job_error_lines\":1"),
            "{s}"
        );
    }

    #[test]
    fn rows_hash_ignores_row_order_and_names_columns() {
        let header = vec!["A".to_string(), "B".to_string()];
        let rows = vec![
            vec![Some("1".to_string()), None],
            vec![Some("2".to_string()), Some("x".to_string())],
        ];
        let mut rev = rows.clone();
        rev.reverse();
        let cols = vec!["a".to_string(), "b".to_string()];
        assert_eq!(
            crate::verify_run::rows_sha256(&cols, &header, &rows),
            crate::verify_run::rows_sha256(&cols, &header, &rev)
        );
        assert_ne!(
            crate::verify_run::rows_sha256(&cols[..1], &header, &rows),
            crate::verify_run::rows_sha256(&cols, &header, &rows)
        );
    }
}
