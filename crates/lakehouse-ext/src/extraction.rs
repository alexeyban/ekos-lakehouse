//! EKOS RFC 0226: step 5 — the extraction plan with step 3's decisions in, the operator's
//! changes per table, and the approval the build is held to.
//!
//! State, under `<state>/lakehouse/extraction/`: `proposed.json` (written by the commands that
//! read the source: `plan`, `generate`, `sync`), `changes.json` and `approved.json`. The approval
//! is also a ledger fact, `LakehouseApproval`, one id per project whose versions are the
//! approvals; `generate` under `require-plan-approval` compares against it.

use crate::plan_cmd::sha256;
use ekos_lakehouse_bronze::extraction::{Applied, TableChange, apply_all};
use ekos_lakehouse_bronze::{Cadence, LoadMode, Lossiness, Plan, WriteFacts};
use ekos_lakehouse_silver::MaskMethod;
use ekos_semantic::review::{Item, SignState, Subject};
use ekos_semantic::workflow::{Step, StepState, SubjectStatus};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The step 3 subjects the plan reads.
const SUBJECTS: [Subject; 3] = [Subject::Scope, Subject::Pii, Subject::WriteBehaviour];

/// Whether a step 3 subject's decisions were used, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectUse {
    pub subject: String,
    pub used: bool,
    pub why: String,
    /// The signed digest the decisions came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

/// Step 3's decisions as the plan applies them; only from subjects with a valid sign-off.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step3 {
    pub subjects: Vec<SubjectUse>,
    /// Lowercase table names (the review's keys).
    out_of_scope: BTreeSet<String>,
    /// Lowercase `table.column` → the mask; `None` is a confirmed column left unmasked.
    masks: BTreeMap<String, Option<MaskMethod>>,
    /// Lowercase table → the overridden write-behaviour fields.
    overrides: BTreeMap<String, serde_json::Map<String, Value>>,
    /// The scope subject's sign-off: `Some(true)` valid, `Some(false)` stale or revoked, `None`
    /// never signed.
    scope_signed: Option<bool>,
    /// Every table the signed scope decided on, in or out (lowercase review keys).
    reviewed: BTreeSet<String>,
    /// Under a stale scope sign-off: the tables the current decisions put out, used only when
    /// there is no deployed plan to hold to.
    stale_out: BTreeSet<String>,
}

/// A table step 3 put out of scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excluded {
    pub table: String,
    pub reason: String,
}

fn text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

/// The review's keys for a table: its name, or `schema.table`, lowercase.
fn keys(schema: &str, table: &str) -> [String; 2] {
    [
        table.to_ascii_lowercase(),
        format!("{schema}.{table}").to_ascii_lowercase(),
    ]
}

/// Pure: step 3 from the review's statuses and items.
pub fn step3(statuses: &[SubjectStatus], items: &BTreeMap<String, Vec<Item>>) -> Step3 {
    let mut out = Step3::default();
    for s in SUBJECTS {
        let name = s.as_str();
        let status = statuses.iter().find(|x| x.subject == name);
        let (used, why) = match status.map(|x| &x.signoff) {
            Some(SignState::Valid {
                signed_by,
                signed_at,
            }) => (true, format!("signed off by {signed_by} at {signed_at}")),
            Some(SignState::Stale { .. }) => (
                false,
                "its sign-off no longer matches the facts: sign it off again".into(),
            ),
            Some(SignState::Revoked { .. }) => (false, "its sign-off was revoked".into()),
            Some(SignState::None) | None => (false, "not signed off".into()),
        };
        let stale = matches!(
            status.map(|x| &x.signoff),
            Some(SignState::Stale { .. } | SignState::Revoked { .. })
        );
        let why = if s == Subject::Scope && stale {
            format!("{why}; until then the plan keeps the deployed plan's tables")
        } else {
            why
        };
        out.subjects.push(SubjectUse {
            subject: name.into(),
            used,
            why,
            digest: status.filter(|_| used).map(|x| x.digest.clone()),
        });
        if s == Subject::Scope {
            out.scope_signed = if used {
                Some(true)
            } else {
                stale.then_some(false)
            };
            if stale {
                for i in items.get(name).map(Vec::as_slice).unwrap_or(&[]) {
                    let scope = i
                        .decision
                        .as_ref()
                        .and_then(|d| text(d, "scope"))
                        .or(i.proposed.as_deref());
                    if scope == Some("out")
                        && let Some(t) = i.facts.get("table").and_then(Value::as_str)
                    {
                        out.stale_out.insert(t.to_ascii_lowercase());
                    }
                }
            }
        }
        if !used {
            continue;
        }
        for i in items.get(name).map(Vec::as_slice).unwrap_or(&[]) {
            let table = i
                .facts
                .get("table")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_ascii_lowercase();
            let decision = i.decision.as_ref();
            match s {
                Subject::Scope => {
                    out.reviewed.insert(table.clone());
                    let scope = decision
                        .and_then(|d| text(d, "scope"))
                        .or(i.proposed.as_deref());
                    if scope == Some("out") {
                        out.out_of_scope.insert(table);
                    }
                }
                Subject::Pii => {
                    let Some(d) = decision.filter(|d| text(d, "pii") == Some("confirm")) else {
                        continue;
                    };
                    let column = i
                        .facts
                        .get("column")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let mask = match text(d, "mask") {
                        Some("hash") => Some(MaskMethod::Hmac),
                        Some("none") => None,
                        _ => Some(MaskMethod::Null),
                    };
                    out.masks.insert(format!("{table}.{column}"), mask);
                }
                Subject::WriteBehaviour => {
                    if let Some(f) = decision
                        .filter(|d| text(d, "behaviour") == Some("override"))
                        .and_then(|d| d.get("fields"))
                        .and_then(Value::as_object)
                    {
                        out.overrides.insert(table, f.clone());
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn classes(v: &Value) -> Option<Vec<String>> {
    match v {
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
        ),
        Value::String(s) => Some(
            s.split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
        ),
        _ => None,
    }
}

impl Step3 {
    /// Step 3 when there is no review to read.
    pub fn unavailable(why: &str) -> Self {
        Self {
            subjects: SUBJECTS
                .iter()
                .map(|s| SubjectUse {
                    subject: s.as_str().into(),
                    used: false,
                    why: why.into(),
                    digest: None,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn override_for(&self, schema: &str, table: &str) -> Option<&serde_json::Map<String, Value>> {
        keys(schema, table)
            .iter()
            .find_map(|k| self.overrides.get(k))
    }

    fn is_out(&self, schema: &str, table: &str) -> bool {
        keys(schema, table)
            .iter()
            .any(|k| self.out_of_scope.contains(k))
    }

    /// The overridden write-behaviour fields in place, before the plan is chosen from them.
    pub fn apply_facts(&self, facts: &mut BTreeMap<String, WriteFacts>) {
        for (q, f) in facts.iter_mut() {
            let (schema, table) = q.split_once('.').unwrap_or(("", q));
            let Some(o) = self.override_for(schema, table) else {
                continue;
            };
            if let Some(u) = o.get("update_class").and_then(Value::as_str) {
                f.update_class = u.to_string();
            }
            if let Some(d) = o.get("delete_classes").and_then(classes) {
                f.delete_classes = d;
            }
        }
    }

    /// Out-of-scope tables leave the plan; an override is named in its table's evidence.
    pub fn apply_plan(&self, plan: &mut Plan) -> Vec<Excluded> {
        let mut excluded = vec![];
        let reason = "out of scope (step 3)".to_string();
        plan.tables.retain(|t| {
            let out = self.is_out(&t.schema, &t.table);
            if out {
                excluded.push(Excluded {
                    table: format!("{}.{}", t.schema, t.table),
                    reason: reason.clone(),
                });
            }
            !out
        });
        plan.refused.retain(|t| {
            let out = self.is_out(&t.schema, &t.table);
            if out {
                excluded.push(Excluded {
                    table: format!("{}.{}", t.schema, t.table),
                    reason: reason.clone(),
                });
            }
            !out
        });
        excluded.sort_by(|a, b| a.table.cmp(&b.table));
        for t in &mut plan.tables {
            if let Some(o) = self.override_for(&t.schema, &t.table) {
                let fields: Vec<String> = o.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                t.decision.evidence.push(format!(
                    "write behaviour overridden in the review (step 3): {}",
                    fields.join(", ")
                ));
            }
        }
        excluded
    }

    /// EKOS RFC 0260 demo (gaps 3 and 4): what the signed scope does not cover waits.
    ///
    /// - Scope signed: a table the review never saw (a customization's new table, before EKOS
    ///   compiled it) and the deployed plan does not have is not in the signed scope, so it
    ///   waits for a review instead of joining the plan, and the build, at once.
    /// - Scope sign-off stale or revoked: the deployed plan's tables are kept and nothing else
    ///   is planned; without a deployed plan, the current decisions apply. Before, a stale
    ///   sign-off meant no scope at all: every table of the source was planned.
    pub fn hold_unsigned(&self, plan: &mut Plan, deployed: Option<&Plan>) -> Vec<Excluded> {
        let in_deployed = |schema: &str, table: &str, oid: u32| {
            deployed.is_some_and(|d| {
                d.tables
                    .iter()
                    .any(|t| (oid != 0 && t.oid == oid) || (t.schema == schema && t.table == table))
            })
        };
        enum Hold {
            Unreviewed,
            NotDeployed,
            DecidedOut,
        }
        let (hold, reason) = match self.scope_signed {
            Some(true) if !self.reviewed.is_empty() => (
                Hold::Unreviewed,
                "not in step 3's signed scope (new since the review): compile it, decide its \
                 scope and sign the scope off again",
            ),
            Some(false) if deployed.is_some() => (
                Hold::NotDeployed,
                "waiting for step 3's scope to be signed off again (its sign-off is stale); \
                 the deployed plan's tables are kept",
            ),
            Some(false) => (
                Hold::DecidedOut,
                "out of scope (step 3, decided since its last sign-off)",
            ),
            _ => return vec![],
        };
        let held = |s: &str, t: &str, oid: u32| match hold {
            Hold::Unreviewed => {
                !in_deployed(s, t, oid) && !keys(s, t).iter().any(|k| self.reviewed.contains(k))
            }
            Hold::NotDeployed => !in_deployed(s, t, oid),
            Hold::DecidedOut => keys(s, t).iter().any(|k| self.stale_out.contains(k)),
        };
        let mut excluded = vec![];
        plan.tables.retain(|t| {
            let out = held(&t.schema, &t.table, t.oid);
            if out {
                excluded.push(Excluded {
                    table: format!("{}.{}", t.schema, t.table),
                    reason: reason.to_string(),
                });
            }
            !out
        });
        // A refused table is never built; it stays listed with its reason (a table the source
        // user may not read says so).
        excluded
    }

    /// `schema.table.column` (the plan's spelling) → mask, for the plan's columns.
    pub fn masks_for(&self, plan: &Plan) -> BTreeMap<String, MaskMethod> {
        let mut out = BTreeMap::new();
        for t in &plan.tables {
            for c in &t.columns {
                let found = keys(&t.schema, &t.table).iter().find_map(|k| {
                    self.masks
                        .get(&format!("{k}.{}", c.column.to_ascii_lowercase()))
                });
                if let Some(Some(m)) = found {
                    out.insert(format!("{}.{}.{}", t.schema, t.table, c.column), *m);
                }
            }
        }
        out
    }
}

/// What `lakehouse plan` proposes: the plan with step 3 in, before any operator change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub at: String,
    pub plan: Plan,
    /// The write-behaviour facts the plan was chosen from (overrides applied), by `OWNER.TABLE`.
    pub facts: BTreeMap<String, WriteFacts>,
    /// Step 3's masks.
    pub masks: BTreeMap<String, MaskMethod>,
    pub excluded: Vec<Excluded>,
    pub step3: Vec<SubjectUse>,
    /// EKOS RFC 0256: the current interaction findings that warn, as the plan read them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writer_findings: Vec<crate::writer_warnings::WriterFinding>,
    /// The source's row estimates by `schema.table`, for the warnings' advice.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rows: BTreeMap<String, i64>,
}

/// The plan as it would be built: the proposal with the changes, and its digest.
#[derive(Debug, Clone, PartialEq)]
pub struct Final {
    pub plan: Plan,
    /// `ekos.toml`'s masks, then step 3's for the columns it does not name.
    pub masks: BTreeMap<String, MaskMethod>,
    pub excluded: Vec<Excluded>,
    pub applied: Vec<Applied>,
    pub digest: String,
    /// `schema.table` → its part of the digest.
    pub tables: BTreeMap<String, String>,
    pub notes: Vec<String>,
    /// EKOS RFC 0256 §3.6: tables something outside the code writes, against the proposal's
    /// modes, each answered or open. Advice only: none of it is in the plan or the digest.
    pub warnings: Vec<crate::writer_warnings::WriterWarning>,
}

impl Final {
    pub fn stale(&self) -> Vec<&Applied> {
        self.applied.iter().filter(|a| a.stale.is_some()).collect()
    }
}

/// Pure: the digest over what a build depends on (RFC 0226 §2.4) — evidence text and notes
/// left out, since they carry row estimates.
pub fn digest(
    plan: &Plan,
    masks: &BTreeMap<String, MaskMethod>,
    excluded: &[Excluded],
) -> (String, BTreeMap<String, String>) {
    let mut tables = BTreeMap::new();
    for t in &plan.tables {
        let mut t = t.clone();
        t.decision.evidence.clear();
        t.decision.notes.clear();
        let body = serde_json::to_string(&t).unwrap_or_default();
        tables.insert(format!("{}.{}", t.schema, t.table), sha256(&body));
    }
    let whole = json!({
        "format": plan.format,
        "settings": plan.settings,
        "tables": tables,
        "refused": plan.refused,
        "excluded": excluded,
        "masks": masks,
    });
    (sha256(&whole.to_string()), tables)
}

/// Pure: the proposal with `changes` applied and `configured` (`ekos.toml`) masks first.
pub fn finalize(
    engines: &crate::engines::Engines,
    p: &Proposal,
    changes: &[TableChange],
    configured: &BTreeMap<String, MaskMethod>,
) -> Final {
    let mut plan = p.plan.clone();
    // The plan's own engine decides which columns can order a watermark; one this build lacks
    // applies no change, and says why (RFC 0255 §3.1).
    let applied = match engines.spec(&plan.settings.source_engine) {
        Ok(spec) => apply_all(spec.as_ref(), &mut plan, &p.facts, changes),
        Err(e) => changes
            .iter()
            .map(|c| ekos_lakehouse_bronze::extraction::Applied {
                change: c.clone(),
                stale: Some(e.to_string()),
            })
            .collect(),
    };
    let mut masks = configured.clone();
    let mut notes = vec![];
    for (k, m) in &p.masks {
        match configured.iter().find(|(c, _)| c.eq_ignore_ascii_case(k)) {
            Some((c, cm)) if cm != m => notes.push(format!(
                "{c}: ekos.toml's mask ({cm:?}) wins over step 3's ({m:?})"
            )),
            Some(_) => {}
            None => {
                masks.insert(k.clone(), *m);
            }
        }
    }
    let (digest, tables) = digest(&plan, &masks, &p.excluded);
    let warnings = crate::writer_warnings::warnings(&p.plan, &p.writer_findings, &p.rows, changes);
    Final {
        plan,
        masks,
        excluded: p.excluded.clone(),
        applied,
        digest,
        tables,
        notes,
        warnings,
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The counts an approval records and the page shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub incremental_every_run: usize,
    pub incremental_audited: usize,
    /// Incremental without a delete plan (a trigger-proven watermark with a key-set diff).
    pub incremental_other: usize,
    pub full: usize,
    /// EKOS RFC 0303: streamed by ekos-cdc. Omitted when zero, so an approval of a plan without
    /// CDC tables records what it always did.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cdc: usize,
    pub refused: usize,
    pub excluded: usize,
    pub masked_columns: usize,
}

pub fn counts(f: &Final) -> Counts {
    let mut c = Counts {
        refused: f.plan.refused.len(),
        excluded: f.excluded.len(),
        masked_columns: f.masks.len(),
        ..Default::default()
    };
    for t in &f.plan.tables {
        match (
            &t.decision.mode,
            t.decision.deletes.as_ref().map(|d| d.cadence),
        ) {
            (LoadMode::Full, _) => c.full += 1,
            (LoadMode::Cdc, _) => c.cdc += 1,
            (_, Some(Cadence::Run)) => c.incremental_every_run += 1,
            (_, Some(Cadence::Audit { .. })) => c.incremental_audited += 1,
            (_, None) => c.incremental_other += 1,
        }
    }
    c
}

/// An approval: who agreed to which plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Approval {
    pub by: String,
    pub at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub digest: String,
    pub proposed_at: String,
    pub counts: Counts,
    pub changes: Vec<TableChange>,
    pub step3: Vec<SubjectUse>,
    /// Per-table digests, to name what changed later (kept in the state file only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tables: BTreeMap<String, String>,
    /// EKOS RFC 0260 X5: the digest of the plan's format and settings, which a per-table approval
    /// cannot change. Absent in approvals recorded before it: those are whole-plan only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
    /// The tables a per-table approval approved (empty for a whole-plan approval).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
}

/// The digest of what a per-table approval leaves as it was: the plan's format and settings.
pub fn settings_digest(plan: &Plan) -> String {
    sha256(&json!({"format": plan.format, "settings": plan.settings}).to_string())
}

/// Pure, EKOS RFC 0260 X5: the last approval with `names` approved as they are in `f` now; the
/// other tables keep what was approved before. Refused when the plan's settings changed (they
/// apply to every table: approve the whole plan), or a name is no table of either.
pub fn approve_tables(
    prev: &Approval,
    f: &Final,
    names: &[String],
    by: &str,
    at: &str,
    note: Option<String>,
) -> anyhow::Result<Approval> {
    let Some(settings) = prev.settings.as_ref().filter(|_| !prev.tables.is_empty()) else {
        anyhow::bail!(
            "the last approval was recorded before per-table approvals: approve the whole plan"
        );
    };
    anyhow::ensure!(
        *settings == settings_digest(&f.plan),
        "the plan's settings changed since the last approval (they apply to every table): approve \
         the whole plan"
    );
    let stale: Vec<&str> = f
        .stale()
        .iter()
        .filter(|a| {
            names
                .iter()
                .any(|n| n.eq_ignore_ascii_case(&a.change.table))
        })
        .map(|a| a.change.table.as_str())
        .collect();
    anyhow::ensure!(
        stale.is_empty(),
        "these changes no longer fit the plan; undo or redo them first: {}",
        stale.join(", ")
    );
    let mut tables = prev.tables.clone();
    let mut only = vec![];
    for n in names {
        let key = f
            .tables
            .keys()
            .chain(prev.tables.keys())
            .find(|k| k.eq_ignore_ascii_case(n))
            .cloned()
            .ok_or_else(|| {
                anyhow::anyhow!("{n} is no table of the plan or of the last approval")
            })?;
        match f.tables.get(&key) {
            Some(d) => tables.insert(key.clone(), d.clone()),
            None => tables.remove(&key),
        };
        only.push(key);
    }
    Ok(Approval {
        by: by.into(),
        at: at.into(),
        note,
        digest: sha256(&json!({"settings": settings, "tables": tables}).to_string()),
        proposed_at: prev.proposed_at.clone(),
        counts: counts(f),
        changes: prev.changes.clone(),
        step3: prev.step3.clone(),
        tables,
        settings: Some(settings.clone()),
        only,
    })
}

/// Pure, EKOS RFC 0260 X5: the plan `generate` builds under an approval. The whole plan when the
/// approval is of it; else, when the approval has per-table digests and the same settings, every
/// table whose digest is approved, the deployed version of a table whose change is not, and
/// no unapproved new table — each held one named. `None`: neither, the plan is not approved.
pub fn buildable(f: &Final, a: &Approval, deployed: Option<&Plan>) -> Option<(Plan, Vec<String>)> {
    if a.digest == f.digest {
        return Some((f.plan.clone(), vec![]));
    }
    if a.tables.is_empty() || a.settings.as_deref() != Some(settings_digest(&f.plan).as_str()) {
        return None;
    }
    let mut plan = f.plan.clone();
    let mut held = vec![];
    let mut kept = vec![];
    for t in &plan.tables {
        let key = format!("{}.{}", t.schema, t.table);
        if a.tables.get(&key) == f.tables.get(&key) {
            kept.push(t.clone());
            continue;
        }
        match deployed.and_then(|d| {
            d.tables.iter().find(|x| {
                x.oid == t.oid && x.oid != 0 || (x.schema == t.schema && x.table == t.table)
            })
        }) {
            Some(old) if a.tables.contains_key(&key) => {
                held.push(format!(
                    "{key}: its change is not approved; the deployed version is kept"
                ));
                kept.push(old.clone());
            }
            _ => held.push(format!("{key}: not approved yet; not built")),
        }
    }
    plan.tables = kept;
    Some((plan, held))
}

/// Pure: the approval of `f`, or why it cannot be approved.
pub fn approve(
    p: &Proposal,
    f: &Final,
    changes: &[TableChange],
    by: &str,
    at: &str,
    note: Option<String>,
) -> anyhow::Result<Approval> {
    let stale = f.stale();
    if !stale.is_empty() {
        let list: Vec<String> = stale
            .iter()
            .map(|a| {
                format!(
                    "{} ({}): {}",
                    a.change.table,
                    a.change.change.describe(),
                    a.stale.as_deref().unwrap_or_default()
                )
            })
            .collect();
        anyhow::bail!(
            "these changes no longer fit the plan; undo or redo them first: {}",
            list.join("; ")
        );
    }
    Ok(Approval {
        by: by.into(),
        at: at.into(),
        note,
        digest: f.digest.clone(),
        proposed_at: p.at.clone(),
        counts: counts(f),
        changes: changes.to_vec(),
        step3: p.step3.clone(),
        tables: f.tables.clone(),
        settings: Some(settings_digest(&f.plan)),
        only: vec![],
    })
}

/// Pure: which tables differ between an approval's digests and a plan's.
pub fn differences(approved: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> String {
    let mut changed = vec![];
    let mut added = vec![];
    let mut removed = vec![];
    for (t, d) in now {
        match approved.get(t) {
            Some(a) if a == d => {}
            Some(_) => changed.push(t.as_str()),
            None => added.push(t.as_str()),
        }
    }
    for t in approved.keys() {
        if !now.contains_key(t) {
            removed.push(t.as_str());
        }
    }
    let list = |what: &str, v: &[&str]| {
        let shown: Vec<&str> = v.iter().take(10).copied().collect();
        let more = if v.len() > 10 {
            format!(" and {} more", v.len() - 10)
        } else {
            String::new()
        };
        format!("{what} {}{more}", shown.join(", "))
    };
    let mut parts = vec![];
    if !changed.is_empty() {
        parts.push(list("changed:", &changed));
    }
    if !added.is_empty() {
        parts.push(list("new:", &added));
    }
    if !removed.is_empty() {
        parts.push(list("gone:", &removed));
    }
    if parts.is_empty() {
        "no table differs: the settings, masks, refused or excluded tables do".into()
    } else {
        parts.join("; ")
    }
}

// ---- state files ----

pub fn state_dir(config: &ekos_compiler_core::EkosConfig, cwd: &Path) -> PathBuf {
    config.ekos_dir(cwd).join("lakehouse").join("extraction")
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> anyhow::Result<Option<T>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b).map_err(|e| {
            anyhow::anyhow!("{} is not readable: {e}", path.display())
        })?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> anyhow::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(v)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn read_proposal(dir: &Path) -> anyhow::Result<Option<Proposal>> {
    read_json(&dir.join("proposed.json"))
}

pub fn write_proposal(dir: &Path, p: &Proposal) -> anyhow::Result<()> {
    write_json(&dir.join("proposed.json"), p)
}

pub fn read_changes(dir: &Path) -> anyhow::Result<Vec<TableChange>> {
    Ok(read_json(&dir.join("changes.json"))?.unwrap_or_default())
}

pub fn write_changes(dir: &Path, c: &[TableChange]) -> anyhow::Result<()> {
    write_json(&dir.join("changes.json"), &c)
}

pub fn read_approved(dir: &Path) -> anyhow::Result<Option<Approval>> {
    read_json(&dir.join("approved.json"))
}

pub fn write_approved(dir: &Path, a: &Approval) -> anyhow::Result<()> {
    write_json(&dir.join("approved.json"), a)
}

// ---- where step 5 stands ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NoProposal,
    NotApproved,
    /// Approved, but the plan as it would be built now differs.
    ChangedSinceApproval,
    Approved,
}

impl State {
    pub fn of(f: Option<&Final>, a: Option<&Approval>) -> Self {
        match (f, a) {
            (None, _) => State::NoProposal,
            (Some(_), None) => State::NotApproved,
            (Some(f), Some(a)) if f.digest == a.digest => State::Approved,
            (Some(_), Some(_)) => State::ChangedSinceApproval,
        }
    }

    pub fn words(&self) -> &'static str {
        match self {
            State::NoProposal => "no plan yet",
            State::NotApproved => "not approved",
            State::ChangedSinceApproval => "changed since the approval",
            State::Approved => "approved",
        }
    }
}

fn plan_words(c: &Counts) -> String {
    let cdc = if c.cdc > 0 {
        format!("{} cdc, ", c.cdc)
    } else {
        String::new()
    };
    format!(
        "{cdc}{} incremental, {} full, {} refused, {} out of scope",
        c.incremental_every_run + c.incremental_audited + c.incremental_other,
        c.full,
        c.refused,
        c.excluded
    )
}

/// Pure: workflow step 5 (RFC 0226 §2.7).
pub fn step(p: Option<&Proposal>, f: Option<&Final>, a: Option<&Approval>) -> Step {
    match (State::of(f, a), p, f, a) {
        (State::Approved, _, Some(f), Some(a)) => Step::new(
            5,
            StepState::Done,
            format!(
                "plan approved by {} at {}: {}",
                a.by,
                a.at,
                plan_words(&counts(f))
            ),
        ),
        (State::ChangedSinceApproval, _, _, Some(a)) => Step::new(
            5,
            StepState::Partial,
            format!(
                "approved by {} at {}, but the plan changed since: review and approve it again",
                a.by, a.at
            ),
        ),
        (State::NotApproved, Some(p), Some(f), _) => Step::new(
            5,
            StepState::Partial,
            format!(
                "planned at {}: {}; not approved yet",
                p.at,
                plan_words(&counts(f))
            ),
        ),
        _ => Step::new(
            5,
            StepState::Todo,
            "plan the extraction (`lakehouse plan`), then review and approve it",
        ),
    }
}

// ---- the page's JSON ----

fn mode_words(t: &ekos_lakehouse_bronze::TablePlan) -> (&'static str, Option<String>) {
    match &t.decision.mode {
        LoadMode::Full => ("full", None),
        LoadMode::Incremental { watermark, .. } => ("incremental", Some(watermark.clone())),
        LoadMode::Cdc => ("cdc", None),
    }
}

fn cadence_words(c: Cadence) -> String {
    match c {
        Cadence::Run => "every run".into(),
        Cadence::Audit { days } => format!("every {days} days (audit)"),
    }
}

fn bullets(out: &mut String, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    out.push_str(&format!("### {title}\n\n"));
    for i in items {
        out.push_str(&format!("- {i}\n"));
    }
    out.push('\n');
}

/// Pure: `lakehouse extraction show --json`.
pub fn show(
    p: Option<&Proposal>,
    f: Option<&Final>,
    a: Option<&Approval>,
    selected: Option<&str>,
) -> Value {
    let state = State::of(f, a);
    let (Some(p), Some(f)) = (p, f) else {
        return json!({
            "proposed": false,
            "summary": {"state": state.words()},
            "step3": [], "tables": [], "refused": [], "excluded": [], "changes": [], "warnings": [],
        });
    };
    let c = counts(f);
    let since: Option<&BTreeMap<String, String>> = a.map(|a| &a.tables).filter(|t| !t.is_empty());
    let changes_of = |table: &str| -> Vec<&Applied> {
        f.applied
            .iter()
            .filter(|x| x.change.table == table)
            .collect()
    };
    let tables: Vec<Value> = f
        .plan
        .tables
        .iter()
        .map(|t| {
            let q = format!("{}.{}", t.schema, t.table);
            let (mode, watermark) = mode_words(t);
            let d = t.decision.deletes.as_ref();
            let masked = f
                .masks
                .keys()
                .filter(|k| k.starts_with(&format!("{q}.")))
                .count();
            let change: Vec<String> = changes_of(&q)
                .iter()
                .map(|x| {
                    let mut s = x.change.change.describe();
                    if x.stale.is_some() {
                        s.push_str(" (stale)");
                    }
                    s
                })
                .collect();
            let since_approval = match since {
                None => "",
                Some(m) => match m.get(&q) {
                    None => "new",
                    Some(h) if Some(h) != f.tables.get(&q) => "changed",
                    Some(_) => "",
                },
            };
            json!({
                "table": q,
                "mode": mode,
                "watermark": watermark,
                "deletes": d.map(|d| cadence_words(d.cadence)),
                "kind": d.map(|d| d.kind.clone()),
                "purge_policy": d.and_then(|d| d.purge_policy),
                "contradicts_code": d.is_some_and(|d| d.contradicts_code).then_some("yes"),
                "not_exact": t.columns.iter().filter(|m| m.lossiness != Lossiness::Exact).count(),
                "masked": masked,
                "change": change.join("; "),
                "since_approval": since_approval,
                "writer_warning": warning_state(f, &q),
            })
        })
        .collect();
    let selected = selected.and_then(|s| {
        f.plan
            .tables
            .iter()
            .find(|t| format!("{}.{}", t.schema, t.table).eq_ignore_ascii_case(s))
    });
    let selected = selected.map(|t| {
        let q = format!("{}.{}", t.schema, t.table);
        let mut md = format!("## {q}\n\n");
        bullets(&mut md, "Why it loads this way", &t.decision.evidence);
        bullets(&mut md, "Worth knowing", &t.decision.notes);
        let ws: Vec<&crate::writer_warnings::WriterWarning> =
            f.warnings.iter().filter(|w| w.table == q).collect();
        md.push_str(&crate::writer_warnings::markdown(&ws));
        let ch: Vec<String> = changes_of(&q)
            .iter()
            .map(|x| {
                format!(
                    "{} — by {} at {}{}{}",
                    x.change.change.describe(),
                    x.change.by,
                    x.change.at,
                    x.change
                        .reason
                        .as_deref()
                        .map(|r| format!(": {r}"))
                        .unwrap_or_default(),
                    x.stale
                        .as_deref()
                        .map(|s| format!(" — **not applied**: {s}"))
                        .unwrap_or_default()
                )
            })
            .collect();
        bullets(&mut md, "Changes", &ch);
        let columns: Vec<Value> = t
            .columns
            .iter()
            .map(|m| {
                json!({
                    "column": m.column,
                    "source": m.pg_type,
                    "iceberg": m.iceberg_type,
                    "lossiness": format!("{:?}", m.lossiness).to_lowercase(),
                    "rule": m.rule,
                    "mask": f.masks.get(&format!("{q}.{}", m.column))
                        .map(|m| format!("{m:?}").to_lowercase()),
                })
            })
            .collect();
        json!({"table": q, "markdown": md, "columns": columns})
    });
    let step3: Vec<Value> = p
        .step3
        .iter()
        .map(|s| json!({"subject": s.subject, "used": if s.used {"used"} else {"ignored"}, "why": s.why}))
        .collect();
    let changes: Vec<Value> = f
        .applied
        .iter()
        .map(|x| {
            json!({
                "table": x.change.table,
                "change": x.change.change.describe(),
                "reason": x.change.reason,
                "by": x.change.by,
                "at": x.change.at,
                "state": if x.stale.is_some() {"stale"} else {"applied"},
                "why_stale": x.stale,
            })
        })
        .collect();
    let refused: Vec<Value> = f
        .plan
        .refused
        .iter()
        .map(|r| json!({"table": format!("{}.{}", r.schema, r.table), "reasons": r.reasons.join("; ")}))
        .collect();
    json!({
        "proposed": true,
        "summary": {
            "state": state.words(),
            "planned_at": p.at,
            "approved_by": a.map(|a| a.by.clone()),
            "approved_at": a.map(|a| a.at.clone()),
            "digest": &f.digest[..f.digest.len().min(16)],
            "incremental_every_run": c.incremental_every_run,
            "incremental_audited": c.incremental_audited,
            "incremental_other": c.incremental_other,
            "full": c.full,
            "cdc": c.cdc,
            "refused": c.refused,
            "excluded": c.excluded,
            "masked_columns": c.masked_columns,
            "changes": f.applied.len(),
            "stale_changes": f.stale().len(),
            "writer_warnings_open": f.warnings.iter().filter(|w| w.is_open()).count(),
            "writer_warnings_answered": f.warnings.iter().filter(|w| !w.is_open()).count(),
            "notes": f.notes.join("; "),
        },
        "step3": step3,
        "tables": tables,
        "selected": selected,
        "refused": refused,
        "excluded": f.excluded,
        "changes": changes,
        "warnings": warning_rows(f),
    })
}

/// A table's writer warnings in one word: `open` when any is, else `answered`, else nothing.
fn warning_state(f: &Final, table: &str) -> Option<&'static str> {
    let mut on = f.warnings.iter().filter(|w| w.table == table).peekable();
    on.peek()?;
    Some(if on.any(|w| w.is_open()) {
        "open"
    } else {
        "answered"
    })
}

fn warning_rows(f: &Final) -> Vec<Value> {
    f.warnings
        .iter()
        .map(|w| {
            json!({
                "table": w.table,
                "state": w.state(),
                "finding": w.finding,
                "role": w.role,
                "operations": w.operations.join(", "),
                "window": w.window,
                "advice": w.advice.words,
                "reason": w.advice.reason,
                "cost": w.advice.cost,
                "answered": w.answered_by.as_ref().map(|c| format!(
                    "{} — by {} at {}", c.change.describe(), c.by, c.at)),
                "evidence": w.evidence,
            })
        })
        .collect()
}

/// Pure: the text form of [`show`].
pub fn render(v: &Value) -> String {
    let s = &v["summary"];
    let mut out = format!("extraction plan: {}\n", s["state"].as_str().unwrap_or("?"));
    if v["proposed"] != true {
        out.push_str("run `lakehouse plan` first\n");
        return out;
    }
    if let Some(by) = s["approved_by"].as_str() {
        out.push_str(&format!(
            "approved by {by} at {}\n",
            s["approved_at"].as_str().unwrap_or("?")
        ));
    }
    out.push_str(&format!(
        "planned at {}, digest {}\n  incremental: {} deletes every run, {} audited, {} other\n  \
         full: {}   refused: {}   out of scope: {}   masked columns: {}\n  changes: {} ({} stale)\n",
        s["planned_at"].as_str().unwrap_or("?"),
        s["digest"].as_str().unwrap_or("?"),
        s["incremental_every_run"],
        s["incremental_audited"],
        s["incremental_other"],
        s["full"],
        s["refused"],
        s["excluded"],
        s["masked_columns"],
        s["changes"],
        s["stale_changes"],
    ));
    for x in v["step3"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "  step 3 {}: {} ({})\n",
            x["subject"].as_str().unwrap_or("?"),
            x["used"].as_str().unwrap_or("?"),
            x["why"].as_str().unwrap_or("?")
        ));
    }
    for x in v["changes"].as_array().into_iter().flatten() {
        out.push_str(&format!(
            "  change {}: {} by {} ({}){}\n",
            x["table"].as_str().unwrap_or("?"),
            x["change"].as_str().unwrap_or("?"),
            x["by"].as_str().unwrap_or("?"),
            x["state"].as_str().unwrap_or("?"),
            x["reason"]
                .as_str()
                .map(|r| format!(" — {r}"))
                .unwrap_or_default()
        ));
    }
    if let Some(n) = s["notes"].as_str().filter(|n| !n.is_empty()) {
        out.push_str(&format!("  note: {n}\n"));
    }
    for x in v["warnings"].as_array().into_iter().flatten() {
        let who = x["role"]
            .as_str()
            .map(|r| format!("role {r}"))
            .unwrap_or_else(|| "unattributed writes".into());
        out.push_str(&format!(
            "  WARNING ({}) {}: written outside the code — {who}, {} ({})\n    advice: {} — {}\n",
            x["state"].as_str().unwrap_or("?"),
            x["table"].as_str().unwrap_or("?"),
            x["operations"].as_str().unwrap_or("?"),
            x["window"].as_str().unwrap_or("?"),
            x["advice"].as_str().unwrap_or("?"),
            x["cost"].as_str().unwrap_or("?"),
        ));
        if let Some(a) = x["answered"].as_str() {
            out.push_str(&format!("    answered: {a}\n"));
        }
    }
    if let Some(t) = v["selected"].as_object() {
        out.push('\n');
        out.push_str(t["markdown"].as_str().unwrap_or_default());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_lakehouse_bronze::ModeSettings;
    use ekos_lakehouse_bronze::extraction::{Change, ModeChoice};
    use ekos_lakehouse_bronze::model::{SourceColumn, SourceEngine, SourceTable, TypeKind};
    use ekos_lakehouse_bronze::plan::{PlanSettings, plan_with};

    fn item(id: &str, facts: Value, proposed: Option<&str>, decision: Option<Value>) -> Item {
        Item {
            id: id.into(),
            label: id.into(),
            facts: serde_json::from_value(facts).unwrap(),
            info: Default::default(),
            proposed: proposed.map(Into::into),
            decision,
            outdated: false,
            blocking: false,
        }
    }

    fn status(subject: &str, signoff: SignState) -> SubjectStatus {
        SubjectStatus {
            subject: subject.into(),
            items: 0,
            decided: 0,
            outdated: 0,
            blocking: 0,
            digest: format!("d-{subject}"),
            signoff,
        }
    }

    fn valid() -> SignState {
        SignState::Valid {
            signed_by: "ana".into(),
            signed_at: "2026-10-25T10:00:00Z".into(),
        }
    }

    fn review() -> BTreeMap<String, Vec<Item>> {
        [
            (
                "scope".to_string(),
                vec![
                    item("table:t_temp", json!({"table":"t_temp"}), Some("out"), None),
                    item("table:a", json!({"table":"a"}), Some("in"), None),
                    item("table:b", json!({"table":"b"}), Some("in"), Some(json!({"scope":"out"}))),
                    item("table:c", json!({"table":"c"}), Some("in"), None),
                ],
            ),
            (
                "pii".to_string(),
                vec![
                    item("c1", json!({"table":"a","column":"email"}), None, Some(json!({"pii":"confirm","mask":"hash"}))),
                    item("c2", json!({"table":"a","column":"phone"}), None, Some(json!({"pii":"reject"}))),
                    item("c3", json!({"table":"a","column":"name"}), None, Some(json!({"pii":"confirm","mask":"none"}))),
                    item("c4", json!({"table":"a","column":"note"}), None, None),
                ],
            ),
            (
                "write-behaviour".to_string(),
                vec![item(
                    "w",
                    json!({"table":"a"}),
                    None,
                    Some(json!({"behaviour":"override","fields":{"update_class":"raw_sql_skips_updated"}})),
                )],
            ),
        ]
        .into()
    }

    fn col(name: &str, ty: &str, trino: &str) -> SourceColumn {
        SourceColumn {
            name: name.into(),
            pg_type: ty.into(),
            kind: TypeKind::Base,
            not_null: true,
            trino_type: Some(trino.into()),
            numeric_used: None,
            comment: None,
            enum_labels: vec![],
            pii_candidate: None,
            infinite_values: None,
            attnum: 0,
            has_default: false,
        }
    }

    fn source(name: &str, rows: i64) -> SourceTable {
        SourceTable {
            schema: "ADEMPIERE".into(),
            name: name.into(),
            oid: 0,
            columns: vec![
                col("ID", "NUMBER(10,0)", "decimal(10,0)"),
                col("UPDATED", "DATE", "timestamp(0)"),
                col("EMAIL", "VARCHAR2(60 CHAR)", "varchar(60)"),
                col("NAME", "VARCHAR2(60 CHAR)", "varchar(60)"),
            ],
            primary_key: vec!["ID".into()],
            row_estimate: rows,
            update_triggers: vec![],
            foreign_keys: vec![],
            comment: None,
        }
    }

    fn proposal(statuses: &[SubjectStatus], rows: i64) -> Proposal {
        let s3 = step3(statuses, &review());
        let settings = PlanSettings {
            source_engine: SourceEngine::ORACLE,
            modes: ModeSettings {
                application_watermark: Some("UPDATED".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut facts: BTreeMap<String, WriteFacts> = ["A", "B", "C", "T_TEMP"]
            .iter()
            .map(|t| {
                (
                    format!("ADEMPIERE.{t}"),
                    WriteFacts {
                        update_class: "po_only".into(),
                        delete_classes: vec!["deleted_by_users".into()],
                        change_log: None,
                    },
                )
            })
            .collect();
        s3.apply_facts(&mut facts);
        let mut plan = plan_with(
            &[
                source("A", rows),
                source("B", rows),
                source("C", rows),
                source("T_TEMP", rows),
            ],
            &settings,
            &facts,
        );
        let excluded = s3.apply_plan(&mut plan);
        let masks = s3.masks_for(&plan);
        Proposal {
            at: "2026-10-26T00:00:00Z".into(),
            plan,
            facts,
            masks,
            excluded,
            step3: s3.subjects,
            writer_findings: vec![],
            rows: BTreeMap::new(),
        }
    }

    fn signed() -> Vec<SubjectStatus> {
        vec![
            status("scope", valid()),
            status("pii", valid()),
            status("write-behaviour", valid()),
        ]
    }

    #[test]
    fn signed_subjects_shape_the_plan() {
        let p = proposal(&signed(), 10);
        let names: Vec<&str> = p.plan.tables.iter().map(|t| t.table.as_str()).collect();
        assert_eq!(
            names,
            ["A", "C"],
            "scope out (proposed and decided) leaves the plan"
        );
        assert_eq!(
            p.excluded
                .iter()
                .map(|e| e.table.as_str())
                .collect::<Vec<_>>(),
            ["ADEMPIERE.B", "ADEMPIERE.T_TEMP"]
        );
        // Only the confirmed, masked column; `none` and undecided ones are not masked.
        assert_eq!(
            p.masks,
            [("ADEMPIERE.A.EMAIL".to_string(), MaskMethod::Hmac)].into()
        );
        // The override keeps A in full; C, without one, is incremental.
        let a = &p.plan.tables[0];
        assert_eq!(a.decision.mode, LoadMode::Full);
        assert!(
            a.decision
                .evidence
                .iter()
                .any(|e| e.contains("overridden in the review"))
        );
        assert!(matches!(
            p.plan.tables[1].decision.mode,
            LoadMode::Incremental { .. }
        ));
        assert!(p.step3.iter().all(|s| s.used && s.digest.is_some()));
    }

    #[test]
    fn an_unsigned_or_stale_subject_is_ignored_whole() {
        let statuses = vec![
            status("scope", SignState::None),
            status(
                "pii",
                SignState::Stale {
                    signed_by: "ana".into(),
                    signed_at: "x".into(),
                    added: vec![],
                    removed: vec![],
                    changed: vec![],
                },
            ),
            status("write-behaviour", valid()),
        ];
        let p = proposal(&statuses, 10);
        assert_eq!(p.plan.tables.len(), 4);
        assert!(p.excluded.is_empty() && p.masks.is_empty());
        assert_eq!(p.step3[0].why, "not signed off");
        assert!(p.step3[1].why.contains("no longer matches"));
        assert!(p.step3[2].used);
        let none = Step3::unavailable("no ledger");
        assert!(
            none.subjects
                .iter()
                .all(|s| !s.used && s.why == "no ledger")
        );
    }

    fn planned(p: &Plan) -> Vec<&str> {
        p.tables.iter().map(|t| t.table.as_str()).collect()
    }

    /// EKOS RFC 0260 demo, gap 4: a table the signed review never saw waits, unless it is
    /// already deployed.
    #[test]
    fn a_table_the_signed_scope_never_saw_waits() {
        let s3 = step3(&signed(), &review());
        let mut plan = proposal(&signed(), 10).plan;
        let mut new = plan.tables[0].clone();
        new.table = "XX_LOYALTY_TXN".into();
        new.oid = 77;
        plan.tables.push(new);
        let mut held = plan.clone();
        let out = s3.hold_unsigned(&mut held, None);
        assert_eq!(planned(&held), ["A", "C"]);
        assert_eq!(out[0].table, "ADEMPIERE.XX_LOYALTY_TXN");
        assert!(out[0].reason.contains("not in step 3's signed scope"));
        // Already deployed: kept.
        let mut kept = plan.clone();
        assert!(s3.hold_unsigned(&mut kept, Some(&plan)).is_empty());
        assert_eq!(kept.tables.len(), 3);
    }

    /// EKOS RFC 0260 demo, gap 3: a stale scope sign-off keeps the deployed plan's tables; it
    /// used to mean no scope at all, and every table of the source was planned.
    #[test]
    fn a_stale_scope_keeps_the_deployed_tables() {
        let stale = vec![status(
            "scope",
            SignState::Stale {
                signed_by: "ana".into(),
                signed_at: "x".into(),
                added: vec![],
                removed: vec![],
                changed: vec![],
            },
        )];
        let s3 = step3(&stale, &review());
        assert!(
            s3.subjects[0]
                .why
                .contains("keeps the deployed plan's tables")
        );
        let mut everything = proposal(&stale, 10).plan;
        assert_eq!(
            everything.tables.len(),
            4,
            "the stale scope is not applied alone"
        );
        let mut deployed = everything.clone();
        deployed.tables.retain(|t| t.table == "A" || t.table == "C");
        let mut held = everything.clone();
        let out = s3.hold_unsigned(&mut held, Some(&deployed));
        assert_eq!(planned(&held), ["A", "C"]);
        assert_eq!(out.len(), 2);
        assert!(out[0].reason.contains("signed off again"));
        // No deployed plan: the current decisions (B decided out, T_TEMP proposed out).
        s3.hold_unsigned(&mut everything, None);
        assert_eq!(planned(&everything), ["A", "C"]);
    }

    /// RFC 0256 §3.6: a writer outside the code warns on an incremental table; keeping the mode
    /// answers it without changing the plan's digest, and a new writer opens it again.
    #[test]
    fn a_writer_warning_is_advice_and_keeping_the_mode_answers_it() {
        use crate::writer_warnings::WriterFinding;
        let engines = crate::engines::Engines::builtin();
        let mut p = proposal(&signed(), 10);
        let t = p
            .plan
            .tables
            .iter()
            .find(|t| matches!(t.decision.mode, LoadMode::Incremental { .. }))
            .expect("an incremental table");
        let q = format!("{}.{}", t.schema, t.table);
        let finding = |role: &str| WriterFinding {
            finding: "unexplained_writer".into(),
            table: t.table.to_lowercase(),
            actor: Some(format!("db_role:{role}")),
            operations: vec!["update".into()],
            detail: json!({"calls": 2, "window_end": "2026-11-11T00:00:00Z"}),
        };
        p.writer_findings = vec![finding("etl_nightly")];
        let none = BTreeMap::new();
        let before = finalize(&engines, &p, &[], &none);
        assert_eq!(before.warnings.len(), 1);
        assert!(before.warnings[0].is_open());
        let v = show(Some(&p), Some(&before), None, Some(&q));
        assert_eq!(v["summary"]["writer_warnings_open"], 1);
        assert_eq!(v["warnings"][0]["role"], "etl_nightly");
        assert!(
            v["tables"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["writer_warning"] == "open")
        );
        assert!(
            v["selected"]["markdown"]
                .as_str()
                .unwrap()
                .contains("Written outside the code")
        );
        // Nothing changed by the warning itself: the mode is the proposal's.
        assert_eq!(before.plan, {
            let mut plain = p.clone();
            plain.writer_findings.clear();
            finalize(&engines, &plain, &[], &none).plan
        });
        // Keeping the mode needs a warning to answer.
        let mut keep = change("X", Change::Keep, Some("known nightly job"));
        keep.table = q.clone();
        let refused = finalize(&engines, &p, std::slice::from_ref(&keep), &none);
        assert!(refused.applied[0].stale.is_some());
        keep.answers = crate::writer_warnings::evidence_on(&before.warnings, &q);
        let kept = finalize(&engines, &p, std::slice::from_ref(&keep), &none);
        assert!(kept.stale().is_empty());
        assert!(!kept.warnings[0].is_open());
        assert_eq!(
            kept.digest, before.digest,
            "keeping is a decision, not a plan change"
        );
        // Another role writing is new evidence.
        p.writer_findings.push(finding("loader"));
        let again = finalize(&engines, &p, std::slice::from_ref(&keep), &none);
        assert_eq!(again.warnings.iter().filter(|w| w.is_open()).count(), 1);
    }

    fn change(table: &str, c: Change, reason: Option<&str>) -> TableChange {
        TableChange {
            table: format!("ADEMPIERE.{table}"),
            change: c,
            reason: reason.map(Into::into),
            by: "ana".into(),
            at: "t".into(),
            answers: vec![],
        }
    }

    #[test]
    fn the_digest_ignores_row_estimates_and_follows_decisions() {
        let base = finalize(
            &crate::engines::Engines::builtin(),
            &proposal(&signed(), 10),
            &[],
            &BTreeMap::new(),
        );
        let grown = finalize(
            &crate::engines::Engines::builtin(),
            &proposal(&signed(), 99_000),
            &[],
            &BTreeMap::new(),
        );
        assert_eq!(
            base.digest, grown.digest,
            "evidence text carries the estimate"
        );
        let p = proposal(&signed(), 10);
        let full = finalize(
            &crate::engines::Engines::builtin(),
            &p,
            &[change("C", Change::Mode(ModeChoice::Full), None)],
            &BTreeMap::new(),
        );
        assert_ne!(base.digest, full.digest);
        assert_eq!(
            differences(&base.tables, &full.tables),
            "changed: ADEMPIERE.C"
        );
        // ekos.toml's mask wins, and says so.
        let configured = [("adempiere.a.email".to_string(), MaskMethod::Null)].into();
        let f = finalize(&crate::engines::Engines::builtin(), &p, &[], &configured);
        assert_eq!(f.masks.len(), 1);
        assert!(f.notes[0].contains("wins over step 3"));
        assert_ne!(f.digest, base.digest);
    }

    /// EKOS RFC 0260 X5: approving single tables builds those; a table whose change is not
    /// approved keeps its deployed version, a new one waits; a settings change needs the whole plan.
    #[test]
    fn per_table_approval_builds_only_what_was_approved() {
        let engines = crate::engines::Engines::builtin();
        let p0 = proposal(&signed(), 10);
        let f0 = finalize(&engines, &p0, &[], &BTreeMap::new());
        let a0 = approve(&p0, &f0, &[], "ana", "t0", None).unwrap();
        let deployed = f0.plan.clone();
        // Later: a new table, and a change on C.
        let mut p1 = p0.clone();
        let mut new = p1.plan.tables[0].clone();
        new.table = "XX_LOYALTY_TXN".into();
        new.oid = 77;
        p1.plan.tables.push(new);
        let full_c = vec![change("C", Change::Mode(ModeChoice::Full), None)];
        let f1 = finalize(&engines, &p1, &full_c, &BTreeMap::new());
        let names = |p: &Plan| p.tables.iter().map(|t| t.table.clone()).collect::<Vec<_>>();
        let mode_of_c = |p: &Plan| {
            p.tables
                .iter()
                .find(|t| t.table == "C")
                .unwrap()
                .decision
                .mode
                .clone()
        };

        let (built, held) = buildable(&f1, &a0, Some(&deployed)).unwrap();
        assert_eq!(names(&built), ["A", "C"]);
        assert_eq!(mode_of_c(&built), mode_of_c(&deployed), "C's change waits");
        assert_eq!(held.len(), 2);

        let a1 = approve_tables(
            &a0,
            &f1,
            &["adempiere.xx_loyalty_txn".into()],
            "ana",
            "t1",
            None,
        )
        .unwrap();
        assert_eq!(a1.only, ["ADEMPIERE.XX_LOYALTY_TXN"]);
        let (built, held) = buildable(&f1, &a1, Some(&deployed)).unwrap();
        assert_eq!(names(&built), ["A", "C", "XX_LOYALTY_TXN"]);
        assert_eq!(mode_of_c(&built), mode_of_c(&deployed));
        assert_eq!(held.len(), 1);
        assert!(held[0].contains("ADEMPIERE.C"));

        let a2 = approve_tables(&a1, &f1, &["ADEMPIERE.C".into()], "ana", "t2", None).unwrap();
        let (built, held) = buildable(&f1, &a2, Some(&deployed)).unwrap();
        assert!(held.is_empty());
        assert_eq!(mode_of_c(&built), LoadMode::Full);

        assert!(approve_tables(&a0, &f1, &["NOPE".into()], "ana", "t", None).is_err());
        let mut other = f1.clone();
        other.plan.settings.namespace_prefix = "elsewhere_".into();
        let e = approve_tables(&a0, &other, &["ADEMPIERE.C".into()], "ana", "t", None)
            .unwrap_err()
            .to_string();
        assert!(e.contains("settings changed"), "{e}");
        assert!(buildable(&other, &a0, Some(&deployed)).is_none());
    }

    #[test]
    fn approval_refuses_stale_changes_and_step_5_follows_the_digest() {
        let p = proposal(&signed(), 10);
        let bad = vec![change("B", Change::Mode(ModeChoice::Full), None)];
        let f = finalize(
            &crate::engines::Engines::builtin(),
            &p,
            &bad,
            &BTreeMap::new(),
        );
        let e = approve(&p, &f, &bad, "ana", "now", None)
            .unwrap_err()
            .to_string();
        assert!(e.contains("ADEMPIERE.B"), "{e}");
        let ok = vec![change("C", Change::Mode(ModeChoice::Full), None)];
        let f = finalize(
            &crate::engines::Engines::builtin(),
            &p,
            &ok,
            &BTreeMap::new(),
        );
        let a = approve(&p, &f, &ok, "ana", "now", Some("first".into())).unwrap();
        assert_eq!(a.counts.full, 2);
        assert_eq!(step(Some(&p), Some(&f), Some(&a)).state, StepState::Done);
        let undone = finalize(
            &crate::engines::Engines::builtin(),
            &p,
            &[],
            &BTreeMap::new(),
        );
        let s = step(Some(&p), Some(&undone), Some(&a));
        assert_eq!(s.state, StepState::Partial);
        assert!(s.detail.contains("changed since"));
        assert_eq!(
            step(Some(&p), Some(&undone), None).state,
            StepState::Partial
        );
        assert_eq!(step(None, None, None).state, StepState::Todo);
        let v = show(Some(&p), Some(&undone), Some(&a), Some("adempiere.c"));
        assert_eq!(v["summary"]["state"], "changed since the approval");
        let c = v["tables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["table"] == "ADEMPIERE.C")
            .unwrap();
        assert_eq!(c["since_approval"], "changed");
        assert_eq!(v["selected"]["table"], "ADEMPIERE.C");
        assert!(
            v["selected"]["markdown"]
                .as_str()
                .unwrap()
                .contains("### Why it loads this way")
        );
        let a_row = v["tables"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["table"] == "ADEMPIERE.A")
            .unwrap();
        assert_eq!(a_row["masked"], 1);
        assert!(render(&v).contains("step 3 scope: used"));
    }

    #[test]
    fn the_state_files_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("x");
        assert!(read_proposal(&d).unwrap().is_none());
        assert!(read_changes(&d).unwrap().is_empty());
        let p = proposal(&signed(), 10);
        write_proposal(&d, &p).unwrap();
        assert_eq!(read_proposal(&d).unwrap().unwrap(), p);
        let c = vec![change("C", Change::Mode(ModeChoice::Full), Some("small"))];
        write_changes(&d, &c).unwrap();
        assert_eq!(read_changes(&d).unwrap(), c);
    }
}
