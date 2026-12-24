//! EKOS RFC 0326: `lakehouse trace` — one measure from a chart to the mart, silver, bronze, the
//! source column, the code that writes it and the migration scripts that changed it.
//!
//! Pure over what the command reads: the bundle chart (if any), the mart's resolved terms, the
//! deployed plan, the reconciliation facts and the ledger's objects. Nothing is guessed: a link
//! that is expected and not recorded is a hop with status `missing`; a statement that writes the
//! table without naming the column is listed as "table only", never as a writer of the column.

use crate::marts::Reconciliation as MartReconciliation;
use ekos_kir::{KirObject, ObjectKind};
use ekos_lakehouse_bronze::mode::LoadMode;
use ekos_lakehouse_bronze::plan::{Plan, TablePlan};
use ekos_lakehouse_gold::dashboard::BundleChart;
use ekos_lakehouse_gold::{Resolved, Term};
use ekos_lakehouse_health::ReconFact;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// At most this many writers and schema changes are listed; the totals are always given.
pub const MAX_LISTED: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// A recorded check says so.
    Verified,
    /// A file or the ledger says so; nothing checked it.
    Stated,
    /// Expected and not recorded.
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hop {
    pub layer: &'static str,
    /// What this hop is: `gold_doli.sales_by_product_month.sales`.
    pub name: String,
    pub status: Status,
    /// Facts about it, one line each.
    pub detail: Vec<String>,
    /// Where each fact comes from.
    pub evidence: Vec<String>,
    /// Listed items (writers, changes), each an object.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Value>,
    /// How many items there are in all (`items` holds at most [`MAX_LISTED`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<usize>,
}

impl Hop {
    fn new(layer: &'static str, name: impl Into<String>, status: Status) -> Self {
        Hop {
            layer,
            name: name.into(),
            status,
            detail: vec![],
            evidence: vec![],
            items: vec![],
            total: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Trace {
    pub mart: String,
    pub measure: String,
    /// The source table and column the measure is computed from (column `None`: over rows).
    pub source_table: Option<String>,
    pub source_column: Option<String>,
    pub hops: Vec<Hop>,
}

/// A chart the trace starts from.
pub struct ChartRef<'a> {
    pub dashboard: &'a str,
    pub chart: &'a BundleChart,
}

pub struct Input<'a> {
    pub mart: &'a str,
    pub measure: &'a str,
    /// The schema the mart is built in (`gold_doli`).
    pub gold_schema: &'a str,
    /// The mart's model file in the pipeline repository.
    pub model_path: &'a str,
    pub resolved: &'a [Resolved],
    pub plan: &'a Plan,
    pub chart: Option<ChartRef<'a>>,
    pub mart_reconciliation: Option<&'a MartReconciliation>,
    pub bronze_reconciliations: &'a [ReconFact],
    pub objects: &'a [KirObject],
    /// The file a script-defined object was read from (its evidence), when known.
    pub file_of: &'a dyn Fn(&KirObject) -> Option<String>,
}

/// The source (table, column) a measure term reads.
pub fn source_of(r: &Resolved) -> Option<(String, Option<String>)> {
    match r.resolution.as_ref().ok()? {
        Term::Aggregate { arg, table, .. } => Some(match arg {
            Some(c) => (c.table.clone(), Some(c.column.clone())),
            None => (table.clone(), None),
        }),
        Term::Column(c) => Some((c.table.clone(), Some(c.column.clone()))),
        Term::TimeGrain { col, .. } | Term::Predicate { col, .. } => {
            Some((col.table.clone(), Some(col.column.clone())))
        }
        Term::Table(t) => Some((t.clone(), None)),
        Term::Prose { .. } => None,
    }
}

fn custom(o: &KirObject, kind: &str) -> bool {
    matches!(&o.kind, ObjectKind::Custom(k) if k == kind)
}

fn prop<'a>(o: &'a KirObject, k: &str) -> Option<&'a str> {
    o.properties.get(k).and_then(Value::as_str)
}

fn same(a: &str, b: &str) -> bool {
    a.trim_matches('"')
        .eq_ignore_ascii_case(b.trim_matches('"'))
}

/// The last dotted part of a name, unquoted.
fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name).trim_matches('"')
}

/// A Superset chart the trace starts from (RFC 0319 P7.9): the mart it reads and the measures it
/// shows, from `lakehouse dashboards sync`'s record. `marts` is every mart the pipeline repository
/// describes with its measure names. The mart is the one table the chart reads that is a mart; the
/// measures are the mart's measures the chart's SQL names. Nothing is guessed: a chart that reads
/// no mart, or two, or names none of its measures, is an error saying so.
pub fn chart_target(
    chart: &ekos_lakehouse_health::dashboard::ChartRecord,
    marts: &[(String, Vec<String>)],
) -> Result<(String, Vec<String>), String> {
    let read: Vec<&(String, Vec<String>)> = marts
        .iter()
        .filter(|(m, _)| chart.reads.iter().any(|r| same(last(r), m)))
        .collect();
    let (mart, measures) = match read.as_slice() {
        [one] => *one,
        [] => {
            return Err(format!(
                "chart {} ({}) reads no gold mart: {}",
                chart.chart_id,
                chart.name,
                if chart.reads.is_empty() {
                    chart
                        .unreadable
                        .clone()
                        .unwrap_or_else(|| "no table recorded".into())
                } else {
                    chart.reads.join(", ")
                }
            ));
        }
        _ => {
            return Err(format!(
                "chart {} ({}) reads several marts: {}",
                chart.chart_id,
                chart.name,
                read.iter()
                    .map(|(m, _)| m.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    };
    let shown: Vec<String> = measures
        .iter()
        .filter(|m| chart.columns.iter().any(|c| same(c, m)))
        .cloned()
        .collect();
    if shown.is_empty() {
        return Err(format!(
            "chart {} ({}) names none of {mart}'s measures ({}){}",
            chart.chart_id,
            chart.name,
            measures.join(", "),
            if chart.columns.is_empty() {
                " — its columns were not recorded: run `lakehouse dashboards sync`"
            } else {
                ""
            }
        ));
    }
    Ok((mart.clone(), shown))
}

/// One row per recorded chart (dashboards not removed): what its trace follows, or why it cannot.
pub fn chart_rows(
    records: &[ekos_lakehouse_health::dashboard::DashboardRecord],
    marts: &[(String, Vec<String>)],
) -> Vec<Value> {
    let mut rows = vec![];
    for d in records.iter().filter(|d| !d.removed) {
        for c in &d.charts {
            let (mart, measures, why) = match chart_target(c, marts) {
                Ok((m, ms)) => (Some(m), ms.join(", "), None),
                Err(e) => (None, String::new(), Some(e)),
            };
            rows.push(json!({
                "chart_id": c.chart_id, "name": c.name, "dashboard_id": d.dashboard_id,
                "dashboard": d.title, "mart": mart, "measures": measures,
                "traceable": why.is_none(), "why_not": why,
            }));
        }
    }
    rows.sort_by_key(|r| (r["dashboard_id"].as_i64(), r["chart_id"].as_i64()));
    rows
}

pub fn trace(i: &Input) -> anyhow::Result<Trace> {
    let r = i
        .resolved
        .iter()
        .find(|r| r.section == "measures" && r.term == i.measure)
        .ok_or_else(|| {
            let known: Vec<&str> = i
                .resolved
                .iter()
                .filter(|r| r.section == "measures")
                .map(|r| r.term.as_str())
                .collect();
            anyhow::anyhow!(
                "{} has no measure {} (its measures: {})",
                i.mart,
                i.measure,
                known.join(", ")
            )
        })?;
    let source = source_of(r);
    let mut hops = vec![];
    if let Some(c) = &i.chart {
        hops.push(chart_hop(c, i.measure));
    }
    hops.push(mart_hop(i, r));
    let (table, column) = match &source {
        Some((t, c)) => (Some(t.clone()), c.clone()),
        None => (None, None),
    };
    let planned = table
        .as_deref()
        .and_then(|t| i.plan.tables.iter().find(|p| same(&p.table, t)));
    match (table.as_deref(), planned) {
        (Some(t), Some(p)) => {
            let col = column.as_deref();
            hops.push(silver_hop(p, col, i.objects));
            hops.push(bronze_hop(p, col, i.bronze_reconciliations));
            hops.push(source_hop(t, col, i.objects, i.file_of));
            hops.push(writers_hop(t, col, i.objects));
            hops.push(history_hop(t, col, i.objects));
        }
        (Some(t), None) => {
            let mut h = Hop::new("silver", t, Status::Missing);
            h.detail.push(format!(
                "{t} is not in the deployed plan (lakehouse.lock.json)"
            ));
            hops.push(h);
        }
        (None, _) => {
            let mut h = Hop::new("source", i.measure, Status::Missing);
            h.detail.push(
                "the measure is prose a model drafted: it names no source column to follow".into(),
            );
            hops.push(h);
        }
    }
    Ok(Trace {
        mart: i.mart.to_string(),
        measure: i.measure.to_string(),
        source_table: table,
        source_column: column,
        hops,
    })
}

fn chart_hop(c: &ChartRef, measure: &str) -> Hop {
    let ch = c.chart;
    let mut h = Hop::new(
        "chart",
        format!("{} / {}", c.dashboard, ch.presentation.title),
        Status::Stated,
    );
    h.evidence.push(format!(
        "{} (chart {})",
        ekos_lakehouse_gold::dashboard::Bundle::path(c.dashboard),
        ch.key
    ));
    if let Some(s) = &ch.superset {
        h.detail.push(format!(
            "Superset chart {} over dataset {} (id {})",
            s.chart_id, s.dataset, s.dataset_id
        ));
    }
    for t in ch.terms.iter().filter(|t| t.section == "measures") {
        h.detail.push(format!(
            "measure {} = \"{}\", served by {}",
            t.name, t.written, t.served_by
        ));
    }
    if let Some(rec) = &ch.reconciled {
        let m: Vec<String> = rec
            .measures
            .iter()
            .filter(|m| m.measure == measure || rec.measures.len() == 1)
            .map(|m| {
                format!(
                    "chart total {} vs silver {} — {}",
                    m.chart_total,
                    m.silver_total,
                    if m.equal { "equal" } else { "differs" }
                )
            })
            .collect();
        h.detail.extend(m);
        h.detail
            .push(format!("reconciled with silver at {}", rec.at));
        h.status = if rec.ok {
            Status::Verified
        } else {
            Status::Missing
        };
    }
    h
}

fn mart_hop(i: &Input, r: &Resolved) -> Hop {
    let mut h = Hop::new(
        "mart",
        format!("{}.{}.{}", i.gold_schema, i.mart, i.measure),
        Status::Stated,
    );
    h.detail
        .push(format!("written \"{}\", resolved as {}", r.written, r.how));
    for f in i.resolved.iter().filter(|r| r.section == "filters") {
        h.detail
            .push(format!("filter \"{}\" ({})", f.written, f.how));
    }
    h.evidence.push(crate::marts::description_path(i.mart));
    h.evidence.push(i.model_path.to_string());
    if let Some(rec) = i.mart_reconciliation
        && let Some(m) = rec.measures.iter().find(|m| m.measure == i.measure)
    {
        h.detail.push(format!(
            "mart total {} vs silver {} — {} (reconciled {})",
            m.mart_total,
            m.silver_total,
            if m.equal { "equal" } else { "differs" },
            rec.at
        ));
        h.status = if m.equal {
            Status::Verified
        } else {
            Status::Missing
        };
    }
    h
}

fn silver_hop(p: &TablePlan, column: Option<&str>, objects: &[KirObject]) -> Hop {
    let model = ekos_lakehouse_silver::model_name(p);
    let schema = ekos_lakehouse_silver::silver_schema(p);
    let name = match column {
        Some(c) => format!("{schema}.{model}.{c}"),
        None => format!("{schema}.{model}"),
    };
    let found = objects.iter().find(|o| {
        o.name == model
            && prop(o, "source_path")
                .is_some_and(|s| s.starts_with("models/silver/") || s.contains("/models/silver/"))
    });
    let Some(o) = found else {
        let mut h = Hop::new("silver", name, Status::Missing);
        h.detail.push(format!(
            "model {model} is not in the ledger: compile the pipeline repository"
        ));
        return h;
    };
    let mut h = Hop::new("silver", name, Status::Stated);
    h.evidence.push(format!(
        "{} (EKOS dbt analyzer, ledger object {})",
        prop(o, "source_path").unwrap_or_default(),
        o.id.0
    ));
    if let Some(c) = column {
        match o
            .properties
            .get("column_lineage")
            .and_then(|l| l.get(c))
            .and_then(Value::as_array)
        {
            Some(pair) => {
                let parts: Vec<&str> = pair.iter().filter_map(Value::as_str).collect();
                h.detail
                    .push(format!("column lineage: {c} ← {}", parts.join(".")));
            }
            None => {
                h.status = Status::Missing;
                h.detail.push(format!("no column lineage recorded for {c}"));
            }
        }
    }
    h
}

fn mode_name(m: &LoadMode) -> String {
    match m {
        LoadMode::Full => "full (the whole table every run)".into(),
        LoadMode::Incremental { watermark, .. } => format!("incremental on {watermark}"),
        LoadMode::Cdc => "cdc (ekos-cdc streams the source's log)".into(),
    }
}

fn bronze_hop(p: &TablePlan, column: Option<&str>, recons: &[ReconFact]) -> Hop {
    let table = format!(
        "{}.{}",
        p.namespace,
        ekos_lakehouse_bronze::plan::iceberg_name(&p.table)
    );
    let name = match column {
        Some(c) => format!("{table}.{c}"),
        None => table,
    };
    let mut h = Hop::new("bronze", name, Status::Stated);
    h.detail
        .push(format!("load mode: {}", mode_name(&p.decision.mode)));
    if let Some(c) = column {
        match p.columns.iter().find(|m| same(&m.column, c)) {
            Some(m) => {
                h.detail.push(format!(
                    "{} {} → Iceberg {} ({}; {:?})",
                    m.column, m.pg_type, m.iceberg_type, m.rule, m.lossiness
                ));
                if m.compare.is_none() {
                    h.detail.push(format!(
                        "{} is not compared by value at reconciliation (no canonical rule for {})",
                        m.column, m.pg_type
                    ));
                }
            }
            None => {
                h.status = Status::Missing;
                h.detail.push(format!("{c} is not in the plan's columns"));
            }
        }
    }
    h.evidence.push("lakehouse.lock.json".into());
    let unit = format!("{}.{}", p.schema, p.table);
    if let Some(r) = recons
        .iter()
        .filter(|r| r.table == unit)
        .max_by_key(|r| (r.at, r.run_id.clone()))
    {
        h.detail.push(format!(
            "reconciled with the source: {}{} (run {})",
            r.verdict,
            match r.control_fired {
                Some(true) => ", the planted control fired",
                Some(false) => ", the planted control did NOT fire",
                None => ", no rows to plant a control in",
            },
            r.run_id
        ));
        h.evidence.push(format!(
            "LakehouseMetric reconciliation {unit} {}",
            r.run_id
        ));
        if h.status == Status::Stated && r.verdict == "green" && r.control_fired != Some(false) {
            h.status = Status::Verified;
        }
    }
    h
}

/// The column's entry in a table object's `columns` (a list of objects or of names).
fn column_entry<'a>(o: &'a KirObject, column: &str) -> Option<&'a Value> {
    o.properties.get("columns")?.as_array()?.iter().find(|c| {
        c.get("name")
            .and_then(Value::as_str)
            .or_else(|| c.as_str())
            .is_some_and(|n| same(n, column))
    })
}

fn describe_column(c: &Value) -> String {
    let get = |k: &str| {
        c.get(k)
            .map(|v| v.as_str().map_or(v.to_string(), str::to_string))
    };
    let mut parts = vec![];
    for k in ["data_type", "type", "sql_type"] {
        if let Some(t) = get(k) {
            parts.push(t);
            break;
        }
    }
    match c.get("nullable").and_then(Value::as_bool) {
        Some(true) => parts.push("nullable".into()),
        Some(false) => parts.push("not null".into()),
        None => {
            if c.get("not_null").and_then(Value::as_bool) == Some(true) {
                parts.push("not null".into());
            }
        }
    }
    if let Some(d) = get("default") {
        parts.push(format!("default {d}"));
    }
    if let Some(d) = get("description").or_else(|| get("comment")) {
        parts.push(format!("\"{d}\""));
    }
    parts.join(", ")
}

fn source_hop(
    table: &str,
    column: Option<&str>,
    objects: &[KirObject],
    file_of: &dyn Fn(&KirObject) -> Option<String>,
) -> Hop {
    let mut tables: Vec<&KirObject> = objects
        .iter()
        .filter(|o| o.kind == ObjectKind::Table && same(last(&o.name), table))
        // A dbt `source` declaration names the bronze table; it does not define the source's.
        .filter(|o| prop(o, "dbt_kind") != Some("source"))
        .collect();
    tables.sort_by_key(|o| (prop(o, "origin") != Some("live"), o.id.0));
    let name = match column {
        Some(c) => format!("{table}.{c}"),
        None => table.to_string(),
    };
    if tables.is_empty() {
        let mut h = Hop::new("source", name, Status::Missing);
        h.detail.push(format!("no compiled table {table}"));
        return h;
    }
    let mut h = Hop::new("source", name, Status::Stated);
    for o in tables {
        let live = prop(o, "origin") == Some("live");
        let whence = if live {
            format!(
                "live catalog of {}",
                prop(o, "database").unwrap_or("the source")
            )
        } else {
            file_of(o).unwrap_or_else(|| "a script".into())
        };
        h.evidence
            .push(format!("{whence} (ledger object {})", o.id.0));
        match column {
            Some(c) => match column_entry(o, c) {
                Some(e) => h
                    .detail
                    .push(format!("{whence}: {c} {}", describe_column(e))),
                None if live => {
                    h.status = Status::Missing;
                    h.detail.push(format!("{whence}: no column {c}"));
                }
                None => h.detail.push(format!("{whence}: does not define {c}")),
            },
            None => h.detail.push(format!("{whence}: table {}", o.name)),
        }
    }
    h
}

/// How a statement writes the table: `None` when it does not.
fn writes_column(stmt: &Value, table: &str, column: Option<&str>) -> Option<&'static str> {
    let names = |k: &str| -> Vec<String> {
        stmt.get(k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect()
    };
    let has = |k: &str| names(k).iter().any(|t| same(t, table));
    let text = stmt.get("text").and_then(Value::as_str).unwrap_or_default();
    if has("updates") {
        let set: Vec<String> = stmt
            .get("update_sets")
            .and_then(|s| {
                s.as_object()?
                    .iter()
                    .find(|(t, _)| same(t, table))
                    .map(|(_, v)| v.clone())
            })
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        return Some(match column {
            Some(c) if set.iter().any(|s| same(s, c)) => "sets the column",
            Some(_) if set.is_empty() => "updates the table; the columns set are not recorded",
            Some(_) => return None, // an UPDATE of other columns does not write this one
            None => "updates rows",
        });
    }
    if has("inserts") {
        return Some(match column {
            Some(c) if names_word(text, c) => "inserts the column",
            Some(_) => "inserts rows; the column is not named in the statement (table only)",
            None => "inserts rows",
        });
    }
    if has("deletes") {
        return Some("deletes rows");
    }
    None
}

/// `word` appears in `text` as a whole identifier (case-insensitive).
fn names_word(text: &str, word: &str) -> bool {
    let t = text.to_ascii_lowercase();
    let w = word.to_ascii_lowercase();
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    t.match_indices(&w).any(|(at, _)| {
        let before = t[..at].chars().next_back();
        let after = t[at + w.len()..].chars().next();
        !before.is_some_and(ident) && !after.is_some_and(ident)
    })
}

/// Writers first by how directly they write the column: 0 sets or inserts it by name, 1 deletes
/// rows, 2 writes the table without naming it.
fn rank(how: &str) -> u8 {
    if how.contains("table only") || how.contains("not recorded") {
        2
    } else if how.starts_with("deletes") {
        1
    } else {
        0
    }
}

/// A call site: (rank, file, line, symbol, how).
type SiteKey = (u8, String, u64, String, String);

fn writers_hop(table: &str, column: Option<&str>, objects: &[KirObject]) -> Hop {
    // One entry per (file, line, symbol, how): a call site whose SQL is built in several ways
    // records one statement per variant.
    let mut found: std::collections::BTreeMap<SiteKey, (Value, usize)> = Default::default();
    for o in objects {
        let Some(stmts) = o.properties.get("sql").and_then(Value::as_array) else {
            continue;
        };
        let path = prop(o, "source_path").unwrap_or_default();
        let kind = match &o.kind {
            ObjectKind::Custom(k) => k.as_str(),
            _ => "code",
        };
        for s in stmts {
            let Some(how) = writes_column(s, table, column) else {
                continue;
            };
            let line = s.get("line").and_then(Value::as_u64).unwrap_or(0);
            let key = (
                rank(how),
                path.to_string(),
                line,
                o.name.clone(),
                how.to_string(),
            );
            let entry = found.entry(key).or_insert_with(|| {
                (
                    json!({
                        "kind": kind,
                        "symbol": o.name,
                        "file": path,
                        "line": line,
                        "how": how,
                        "statement": s.get("text").and_then(Value::as_str).map(|t| {
                            let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
                            t.chars().take(160).collect::<String>()
                        }),
                    }),
                    0,
                )
            });
            entry.1 += 1;
        }
    }
    let total = found.len();
    let count = |r: u8| found.keys().filter(|k| k.0 == r).count();
    let name = match column {
        Some(c) => format!("writers of {table}.{c}"),
        None => format!("writers of {table}"),
    };
    let status = if total == 0 {
        Status::Missing
    } else {
        Status::Stated
    };
    let mut h = Hop::new("code", name, status);
    h.detail.push(match column {
        Some(_) => format!(
            "{} call site(s) write the column by name, {} delete rows, {} write the table without \
             naming it",
            count(0),
            count(1),
            count(2)
        ),
        None => format!("{total} call site(s) write the table"),
    });
    if total == 0 {
        h.detail
            .push("no recorded statement writes the table".into());
    }
    h.evidence
        .push("the SQL each code object runs, as recover recorded it (`sql`)".into());
    h.items = found
        .into_values()
        .take(MAX_LISTED)
        .map(|(mut v, n)| {
            if n > 1 {
                v["variants"] = json!(n);
            }
            v
        })
        .collect();
    h.total = Some(total);
    h
}

/// A migration script's release from its file name (`3.2.0-3.3.0.sql` → `3.3.0`), as numbers.
fn release_key(path: &str) -> Vec<u64> {
    let stem = path.rsplit('/').next().unwrap_or(path);
    let stem = stem.strip_suffix(".sql").unwrap_or(stem);
    let to = stem.rsplit('-').next().unwrap_or(stem);
    to.split('.').filter_map(|n| n.parse().ok()).collect()
}

fn change_column(o: &KirObject) -> Option<String> {
    let c = o.properties.get("column")?;
    c.get("name")
        .and_then(Value::as_str)
        .or_else(|| c.as_str())
        .map(str::to_string)
}

/// A `rename_column` change keeps the new name in `name` and the old one in `column`.
fn renamed_to(o: &KirObject) -> Option<&str> {
    (prop(o, "operation") == Some("rename_column"))
        .then(|| prop(o, "name"))
        .flatten()
}

fn names_column(o: &KirObject, column: &str) -> bool {
    change_column(o).is_some_and(|c| same(&c, column))
        || renamed_to(o).is_some_and(|n| same(n, column))
        || o.properties
            .get("columns")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|c| {
                c.get("name")
                    .and_then(Value::as_str)
                    .or_else(|| c.as_str())
                    .is_some_and(|n| same(n, column))
            })
}

fn history_hop(table: &str, column: Option<&str>, objects: &[KirObject]) -> Hop {
    let mut changes: Vec<&KirObject> = objects
        .iter()
        .filter(|o| custom(o, "SchemaChange"))
        .filter(|o| prop(o, "table").is_some_and(|t| same(last(t), table)))
        .filter(|o| column.is_none_or(|c| names_column(o, c)))
        .collect();
    changes.sort_by(|a, b| {
        let key = |o: &KirObject| {
            (
                release_key(prop(o, "source_path").unwrap_or_default()),
                o.properties.get("line").and_then(Value::as_u64),
                o.id.0,
            )
        };
        key(a).cmp(&key(b))
    });
    let name = match column {
        Some(c) => format!("schema history of {table}.{c}"),
        None => format!("schema history of {table}"),
    };
    let mut h = Hop::new("history", name, Status::Stated);
    h.total = Some(changes.len());
    h.detail.push(format!(
        "{} DDL change(s) in migration scripts",
        changes.len()
    ));
    if changes.is_empty() {
        h.detail.push(
            "no migration script's DDL changes it: as the install script creates it (their \
                 data statements are counted per script, not per column)"
                .into(),
        );
    }
    h.evidence
        .push("SchemaChange objects (EKOS RFC 0210), linked to the table at commit".into());
    h.items = changes
        .iter()
        .take(MAX_LISTED)
        .map(|o| {
            let path = prop(o, "source_path").unwrap_or_default();
            json!({
                "operation": prop(o, "operation"),
                "release": release_key(path).iter().map(u64::to_string).collect::<Vec<_>>().join("."),
                "file": path.rsplit("/htdocs/").next().unwrap_or(path),
                "line": o.properties.get("line"),
                "column": o.properties.get("column"),
                "renamed_to": renamed_to(o),
            })
        })
        .collect();
    h
}

// ─────────────────────────────── rendering ───────────────────────────────

fn status_word(s: Status) -> &'static str {
    match s {
        Status::Verified => "verified",
        Status::Stated => "stated",
        Status::Missing => "MISSING",
    }
}

fn item_line(v: &Value) -> String {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    if v.get("operation").is_some() {
        let col = v
            .get("column")
            .and_then(|c| c.get("data_type"))
            .and_then(Value::as_str)
            .map(|t| format!(" ({t})"))
            .unwrap_or_default();
        let renamed = match (v.get("renamed_to").and_then(Value::as_str), v.get("column")) {
            (Some(to), Some(c)) => format!(
                " {} → {to}",
                c.get("name").and_then(Value::as_str).unwrap_or_default()
            ),
            _ => String::new(),
        };
        return format!(
            "{} {}{renamed}{col} — {}:{}",
            s("release"),
            s("operation"),
            s("file"),
            v.get("line").map(Value::to_string).unwrap_or_default()
        );
    }
    let variants = v
        .get("variants")
        .and_then(Value::as_u64)
        .map(|n| format!(" ({n} variants of the statement)"))
        .unwrap_or_default();
    format!(
        "{} {} — {}:{} — {}{variants}",
        s("kind"),
        s("symbol"),
        s("file"),
        v.get("line").map(Value::to_string).unwrap_or_default(),
        s("how")
    )
}

pub fn render(t: &Trace) -> String {
    let mut out = format!("Trace of {}.{}", t.mart, t.measure);
    if let Some(tb) = &t.source_table {
        out.push_str(&format!(
            " ← {tb}{}",
            t.source_column
                .as_ref()
                .map(|c| format!(".{c}"))
                .unwrap_or_default()
        ));
    }
    out.push_str("\n\n");
    for (n, h) in t.hops.iter().enumerate() {
        out.push_str(&format!(
            "{}. {:<8} {}  [{}]\n",
            n + 1,
            h.layer,
            h.name,
            status_word(h.status)
        ));
        for d in &h.detail {
            out.push_str(&format!("     {d}\n"));
        }
        for i in &h.items {
            out.push_str(&format!("     - {}\n", item_line(i)));
        }
        if let Some(total) = h.total
            && total > h.items.len()
        {
            out.push_str(&format!("     … {} more\n", total - h.items.len()));
        }
        for e in &h.evidence {
            out.push_str(&format!("     from: {e}\n"));
        }
        out.push('\n');
    }
    let missing: BTreeSet<&str> = t
        .hops
        .iter()
        .filter(|h| h.status == Status::Missing)
        .map(|h| h.layer)
        .collect();
    if !missing.is_empty() {
        out.push_str(&format!(
            "Missing links: {} — shown as found, nothing filled in.\n",
            missing.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_superset_chart_names_its_mart_and_measures() {
        use ekos_lakehouse_health::dashboard::ChartRecord;
        let marts = vec![
            (
                "sales_by_product_month".to_string(),
                vec!["sales".to_string(), "lines".to_string()],
            ),
            (
                "receivables_by_customer".to_string(),
                vec!["open_total".to_string()],
            ),
        ];
        let chart = |reads: &[&str], columns: &[&str]| ChartRecord {
            chart_id: 1,
            name: "Sales Per Month".into(),
            reads: reads.iter().map(|s| s.to_string()).collect(),
            columns: columns.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let c = chart(&["gold_doli.sales_by_product_month"], &["month", "sales"]);
        assert_eq!(
            chart_target(&c, &marts).unwrap(),
            (
                "sales_by_product_month".to_string(),
                vec!["sales".to_string()]
            )
        );
        let none = chart(&["silver.orders"], &["sales"]);
        assert!(
            chart_target(&none, &marts)
                .unwrap_err()
                .contains("reads no gold mart")
        );
        let two = chart(
            &[
                "gold_doli.sales_by_product_month",
                "gold_doli.receivables_by_customer",
            ],
            &["sales"],
        );
        assert!(
            chart_target(&two, &marts)
                .unwrap_err()
                .contains("several marts")
        );
        let old = chart(&["gold_doli.sales_by_product_month"], &[]);
        assert!(
            chart_target(&old, &marts)
                .unwrap_err()
                .contains("dashboards sync")
        );
    }

    use super::*;
    use serde_json::json;

    fn obj(name: &str, kind: ObjectKind, props: Value) -> KirObject {
        let mut o = KirObject::new(name, kind);
        if let Value::Object(m) = props {
            o.properties.extend(m);
        }
        o
    }

    #[test]
    fn an_update_writes_a_column_only_when_its_set_names_it() {
        let s = json!({"updates": ["llx_facturedet"], "update_sets": {"llx_facturedet": ["total_ht", "qty"]}});
        assert_eq!(
            writes_column(&s, "llx_facturedet", Some("total_ht")),
            Some("sets the column")
        );
        assert_eq!(writes_column(&s, "llx_facturedet", Some("label")), None);
        assert_eq!(writes_column(&s, "llx_facture", Some("total_ht")), None);
    }

    #[test]
    fn an_insert_that_does_not_name_the_column_is_table_only() {
        let named = json!({"inserts": ["llx_facturedet"], "text": "INSERT INTO llx_facturedet (fk_facture, total_ht) VALUES (?, ?)"});
        let unnamed = json!({"inserts": ["llx_facturedet"], "text": "INSERT INTO llx_facturedet SELECT * FROM t"});
        let prefix = json!({"inserts": ["llx_facturedet"], "text": "INSERT INTO llx_facturedet (total_ht_x) VALUES (1)"});
        assert_eq!(
            writes_column(&named, "llx_facturedet", Some("total_ht")),
            Some("inserts the column")
        );
        for s in [unnamed, prefix] {
            assert!(
                writes_column(&s, "llx_facturedet", Some("total_ht"))
                    .unwrap()
                    .contains("table only")
            );
        }
    }

    #[test]
    fn history_is_ordered_by_release_and_filtered_by_column() {
        let ch = |op: &str, col: &str, path: &str| {
            obj(
                op,
                ObjectKind::Custom("SchemaChange".into()),
                json!({"operation": op, "table": "llx_facturedet", "column": {"name": col}, "source_path": path, "line": 1}),
            )
        };
        let mut rename = ch(
            "rename_column",
            "total",
            "/x/htdocs/install/mysql/migration/13.0.0-14.0.0.sql",
        );
        rename.properties.insert("name".into(), json!("total_ht"));
        let objects = vec![
            rename,
            ch(
                "modify_column",
                "total_ht",
                "/x/htdocs/install/mysql/migration/14.0.0-15.0.0.sql",
            ),
            ch(
                "add_column",
                "total_ht",
                "/x/htdocs/install/mysql/migration/3.2.0-3.3.0.sql",
            ),
            ch(
                "add_column",
                "qty",
                "/x/htdocs/install/mysql/migration/2.0.0-3.0.0.sql",
            ),
        ];
        let h = history_hop("llx_facturedet", Some("total_ht"), &objects);
        assert_eq!(h.total, Some(3));
        assert_eq!(h.items[0]["release"], "3.3.0");
        assert_eq!(h.items[1]["release"], "14.0.0");
        assert_eq!(h.items[1]["renamed_to"], "total_ht");
        assert!(item_line(&h.items[1]).contains("rename_column total → total_ht"));
        assert_eq!(h.items[2]["release"], "15.0.0");
        assert_eq!(
            h.items[0]["file"],
            "install/mysql/migration/3.2.0-3.3.0.sql"
        );
    }

    #[test]
    fn a_missing_live_column_is_a_missing_link_never_filled_in() {
        let live = obj(
            "dolibarr.llx_facturedet",
            ObjectKind::Table,
            json!({"origin": "live", "database": "dolibarr_db", "columns": [{"name": "qty", "data_type": "real"}]}),
        );
        let h = source_hop("llx_facturedet", Some("total_ht"), &[live], &|_| None);
        assert_eq!(h.status, Status::Missing);
        let live = obj(
            "llx_facturedet",
            ObjectKind::Table,
            json!({"origin": "live", "columns": [{"name": "total_ht", "data_type": "double(24,8)", "nullable": true}]}),
        );
        let h = source_hop("llx_facturedet", Some("total_ht"), &[live], &|_| None);
        assert_eq!(h.status, Status::Stated);
        assert!(
            h.detail[0].contains("double(24,8), nullable"),
            "{:?}",
            h.detail
        );
    }

    #[test]
    fn writers_name_the_column_first_and_count_the_rest() {
        let php = obj(
            "update",
            ObjectKind::Custom("PhpSymbol".into()),
            json!({"source_path": "compta/facture/class/facture.class.php", "sql": [
                {"line": 10, "text": "INSERT INTO llx_facturedet SELECT * FROM x", "inserts": ["llx_facturedet"]},
                {"line": 20, "text": "UPDATE llx_facturedet SET total_ht = 1", "updates": ["llx_facturedet"], "update_sets": {"llx_facturedet": ["total_ht"]}},
                {"line": 30, "text": "SELECT 1", "reads": ["llx_facturedet"]}
            ]}),
        );
        let h = writers_hop("llx_facturedet", Some("total_ht"), &[php]);
        assert_eq!(h.total, Some(2));
        assert_eq!(h.items[0]["how"], "sets the column");
        assert_eq!(h.items[0]["line"], 20);
        assert!(
            h.detail[0].starts_with("1 call site(s) write the column by name, 0 delete rows, 1"),
            "{:?}",
            h.detail
        );
    }

    #[test]
    fn names_word_matches_whole_identifiers_only() {
        assert!(names_word("SET total_ht=1", "total_ht"));
        assert!(names_word("(fk, TOTAL_HT)", "total_ht"));
        assert!(!names_word("multicurrency_total_ht", "total_ht"));
        assert!(!names_word("total_htx", "total_ht"));
    }
}
