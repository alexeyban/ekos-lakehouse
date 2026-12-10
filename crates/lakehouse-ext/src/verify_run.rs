//! The differential run's harness, shared by `talend verify` and `pentaho verify` (EKOS RFC 0282 §4,
//! moved from `talend_cmd`, RFC 0268 phase 3): land the inputs in a throwaway Trino `memory`
//! catalog, build every enabled model in ref order, compare each gold table with what the legacy
//! run left, plant the control, run the mutation check (RFC 0281) and, when the run has one, do it
//! all again for run 2 on the tables run 1 left.
//!
//! What differs per engine is small: the nodes to build and the targets to compare (each engine's
//! report says them its own way), and how inputs are landed ([`Lander`]).

use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A table as read: its header and rows.
pub type Table = (Vec<String>, Vec<Vec<Option<String>>>);

/// The model the comparer's control plants a difference in: its columns, and both sides.
type ControlRows = (Vec<String>, Table, Table);

/// Where each model is built: `(schema, table)` by model name.
pub type Locations = BTreeMap<String, (String, String)>;

/// How a run compares (RFC 0281): the tolerance, the mutation check and its reasons, the data.
pub struct Checking<'a> {
    pub tolerance: &'a ekos_lakehouse_etl_verify::Tolerance,
    pub reasons: &'a BTreeMap<String, String>,
    pub mutants: bool,
    pub data: ekos_lakehouse_etl_verify::DataOrigin,
}

/// How a node is built on its first run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeLayer {
    Silver,
    Gold,
    /// A dbt snapshot: its first build adds dbt's version columns.
    Snapshot,
}

/// One model or snapshot to build.
#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub layer: NodeLayer,
    /// The file's text, config line included.
    pub sql: String,
    pub enabled: bool,
    /// `table`, `view`, `incremental …`, `snapshot`.
    pub materialization: String,
    /// `(schema, table)` it is built as.
    pub location: (String, String),
}

/// A gold model that writes a table the legacy run also wrote.
#[derive(Debug, Clone)]
pub struct Target {
    pub model: String,
    pub table: String,
    pub enabled: bool,
    /// Why it is disabled (the first gap).
    pub disabled: String,
    /// The legacy jobs (or transformations) that write it; each must have run to its end.
    pub jobs: Vec<String>,
    /// Columns set from the clock, left out by name.
    pub clock: Vec<String>,
    /// The model's file text (for its `unique_key` and the mutation check).
    pub sql: String,
    /// EKOS RFC 0289: a Kettle dimension's arrival order, for its undecided keys.
    pub arrival: Option<ekos_lakehouse_pentaho_dbt::arrival::ArrivalReport>,
}

/// How one engine lands its inputs.
pub trait Lander {
    /// Lands each source from `inputs` (`(host copy, the directory the legacy run read it from)`),
    /// replacing what an earlier run landed when `replace`. Returns one JSON line per source.
    fn land(
        &self,
        h: &Harness<'_>,
        inputs: &[(PathBuf, String)],
        replace: bool,
    ) -> anyhow::Result<Vec<serde_json::Value>>;
}

/// What every step of a verification shares.
pub struct Harness<'a> {
    pub nodes: &'a [Node],
    pub targets: &'a [Target],
    /// Surrogate key columns of every model, lower case: assigned by the database, left out.
    pub surrogates: &'a BTreeSet<String>,
    /// The `source()` name file inputs are landed under (`talend_files`, `pentaho_files`).
    pub files_source: &'a str,
    pub plan: &'a ekos_lakehouse_bronze::plan::Plan,
    pub exec: &'a dyn Fn(&str) -> Result<ekos_lakehouse_trino::QueryResult, String>,
    pub schema: &'a dyn Fn(&str) -> String,
    pub prefix: &'a str,
    pub checking: &'a Checking<'a>,
    pub lander: &'a dyn Lander,
    /// EKOS RFC 0287: each compared model's rows as dbt built them — count and the SHA-256 of
    /// the compared columns, rows sorted — keyed `model` (run 1) or `model@r2`.
    pub outputs: &'a std::cell::RefCell<BTreeMap<String, (usize, String)>>,
}

/// The SHA-256 of rows over `cols` of `header`: each row's values (null as `\u{1}`) joined by
/// `\u{1f}`, rows sorted, joined by `\n`. What a `VerificationRun` records of dbt's output.
pub fn rows_sha256(cols: &[String], header: &[String], rows: &[Vec<Option<String>>]) -> String {
    use sha2::{Digest, Sha256};
    let idx: Vec<Option<usize>> = cols
        .iter()
        .map(|c| header.iter().position(|h| h.eq_ignore_ascii_case(c)))
        .collect();
    let mut lines: Vec<String> = rows
        .iter()
        .map(|r| {
            idx.iter()
                .map(|i| {
                    i.and_then(|i| r.get(i).cloned().flatten())
                        .unwrap_or_else(|| "\u{1}".to_string())
                })
                .collect::<Vec<_>>()
                .join("\u{1f}")
        })
        .collect();
    lines.sort();
    format!("{:x}", Sha256::digest(lines.join("\n").as_bytes()))
}

/// A value from Trino as text (`None` for null).
pub fn trino_text(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

pub fn sql_str(v: &str) -> String {
    format!("'{}'", v.replace('\'', "''"))
}

pub fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// `name='value'` in a model's config line.
pub fn config_value(sql: &str, name: &str) -> Option<String> {
    let at = sql.find(&format!("{name}="))? + name.len() + 1;
    let rest = &sql[at..];
    if let Some(r) = rest.strip_prefix('\'') {
        return Some(r[..r.find('\'')?].to_string());
    }
    let r = rest.strip_prefix('[')?;
    Some(r[..r.find(']')?].to_string())
}

/// A config list (`unique_key`, `check_cols`) as names.
fn config_list(sql: &str, name: &str) -> Vec<String> {
    config_value(sql, name)
        .unwrap_or_default()
        .split(',')
        .map(|k| k.trim().trim_matches('\'').to_string())
        .filter(|k| !k.is_empty())
        .collect()
}

pub fn trino_type_name(t: ekos_lakehouse_etl_expr::KType) -> &'static str {
    use ekos_lakehouse_etl_expr::KType;
    match t {
        KType::Integer => "bigint",
        KType::Number => "double",
        KType::BigNumber => "decimal(38,10)",
        KType::Timestamp => "timestamp(6)",
        KType::Date => "date",
        KType::Boolean => "boolean",
        _ => "varchar",
    }
}

pub fn refs_in(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = sql;
    while let Some(i) = rest.find("{{ ref('") {
        let after = &rest[i + 8..];
        let Some(j) = after.find("') }}") else { break };
        out.push(after[..j].to_string());
        rest = &after[j..];
    }
    out
}

/// A model's incremental run: each inline `{% if is_incremental() %}A{% else %}B{% endif %}` is A,
/// and `{{ this }}` is the model's table from the run before (the ref `__this__`).
fn incremental_branch(sql: &str) -> String {
    let mut out = String::new();
    let mut rest = sql;
    let (open, els, end) = ("{% if is_incremental() %}", "{% else %}", "{% endif %}");
    while let Some(i) = rest.find(open) {
        out.push_str(&rest[..i]);
        let after = &rest[i + open.len()..];
        let (Some(e), Some(f)) = (after.find(els), after.find(end)) else {
            out.push_str(&rest[i..]);
            rest = "";
            break;
        };
        out.push_str(&after[..e.min(f)]);
        rest = &after[f + end.len()..];
    }
    out.push_str(rest);
    out.replace("{{ this }}", "{{ ref('__this__') }}")
}

impl Harness<'_> {
    pub fn sql_with(&self, sql: &str, locations: &Locations) -> String {
        ekos_lakehouse_etl_dbt::engine_sql(
            &ekos_lakehouse_etl_dbt::sources_as_tables(sql),
            locations,
            self.plan,
        )
        .replace(
            &format!("\"{}\".\"", self.files_source),
            &format!("{}.\"", (self.schema)(self.files_source)),
        )
        .replace("\"iceberg\".\"", &format!("\"memory\".\"{}", self.prefix))
        .replace(
            "\"run_sources\".",
            &format!("{}.", (self.schema)("run_sources")),
        )
    }

    pub fn table(&self, loc: &(String, String)) -> String {
        format!("{}.{}", (self.schema)(&loc.0), q(&loc.1))
    }

    pub fn run(&self, sql: &str) -> Result<ekos_lakehouse_trino::QueryResult, String> {
        (self.exec)(sql)
    }

    /// Creates `target` with `columns` (name, Trino type) and inserts `rows`, each value cast to
    /// its column's type (trailing spaces kept out, as a landed text value has none).
    pub fn insert_rows(
        &self,
        target: &str,
        columns: &[(String, &str)],
        rows: &[Vec<Option<String>>],
        what: &str,
    ) -> anyhow::Result<()> {
        let cols: Vec<String> = columns
            .iter()
            .map(|(c, ty)| format!("{} {ty}", q(c)))
            .collect();
        self.run(&format!("CREATE TABLE {target} ({})", cols.join(", ")))
            .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
        // Statements of about 256 KiB rather than a fixed row count: an Iceberg catalog commits
        // once per INSERT (EKOS RFC 0285, landing a 20 000-row file through Dagster).
        let mut batches: Vec<&[Vec<Option<String>>]> = Vec::new();
        let (mut start, mut size) = (0, 0);
        for (i, r) in rows.iter().enumerate() {
            size += r
                .iter()
                .map(|x| x.as_ref().map_or(4, |s| s.len() + 24))
                .sum::<usize>();
            if size > 256 * 1024 {
                batches.push(&rows[start..=i]);
                start = i + 1;
                size = 0;
            }
        }
        if start < rows.len() {
            batches.push(&rows[start..]);
        }
        for chunk in batches {
            let values: Vec<String> = chunk
                .iter()
                .map(|r| {
                    let vals: Vec<String> = r
                        .iter()
                        .zip(columns)
                        .map(|(x, (_, ty))| match x {
                            None => format!("CAST(NULL AS {ty})"),
                            Some(s) => format!("CAST({} AS {ty})", sql_str(s.trim_end())),
                        })
                        .collect();
                    format!("({})", vals.join(", "))
                })
                .collect();
            self.run(&format!(
                "INSERT INTO {target} VALUES {}",
                values.join(", ")
            ))
            .map_err(|e| anyhow::anyhow!("Trino, landing {what}: {e}"))?;
        }
        Ok(())
    }

    /// Builds every enabled node in ref order with `build` (node, its SQL); a node reading one
    /// that did not build does not build either.
    fn build_all(
        &self,
        build: &dyn Fn(&Node, &str) -> Result<(), String>,
    ) -> (BTreeSet<String>, BTreeMap<String, String>) {
        let mut built = BTreeSet::new();
        let mut failed = BTreeMap::new();
        let pending: Vec<&Node> = self.nodes.iter().filter(|m| m.enabled).collect();
        // A ref that is not a node is a landed source table (a silver model of the plan).
        let names: BTreeSet<&str> = self.nodes.iter().map(|n| n.name.as_str()).collect();
        loop {
            let mut progress = false;
            for m in &pending {
                if built.contains(&m.name) || failed.contains_key(&m.name) {
                    continue;
                }
                let deps: Vec<String> = refs_in(&m.sql)
                    .into_iter()
                    .filter(|d| names.contains(d.as_str()))
                    .collect();
                if let Some(d) = deps.iter().find(|d| failed.contains_key(*d)) {
                    failed.insert(m.name.clone(), format!("reads `{d}`, which did not build"));
                    progress = true;
                    continue;
                }
                if !deps.iter().all(|d| built.contains(d)) {
                    continue;
                }
                match build(m, &m.sql) {
                    Ok(()) => {
                        built.insert(m.name.clone());
                    }
                    Err(e) => {
                        failed.insert(m.name.clone(), format!("Trino: {e}"));
                    }
                }
                progress = true;
            }
            if !progress {
                break;
            }
        }
        // A node still waiting reads a disabled node: it never builds.
        for m in &pending {
            if built.contains(&m.name) || failed.contains_key(&m.name) {
                continue;
            }
            let why = match refs_in(&m.sql)
                .into_iter()
                .find(|d| names.contains(d.as_str()) && !built.contains(d))
            {
                Some(d) => format!("reads `{d}`, which is disabled"),
                None => "waits on a model that never built".to_string(),
            };
            failed.insert(m.name.clone(), why);
        }
        (built, failed)
    }

    /// EKOS RFC 0289: the keys of a dimension whose last repeat its stage does not decide: the
    /// type 1 tuples ranked first by the stated order (every tuple when there is none), for the
    /// keys with more than one.
    fn undecided(
        &self,
        a: &ekos_lakehouse_pentaho_dbt::arrival::ArrivalReport,
        stage: &str,
    ) -> Result<ekos_lakehouse_etl_verify::Undecided, String> {
        let mut out = ekos_lakehouse_etl_verify::Undecided {
            key: a.keys.clone(),
            columns: a.columns.clone(),
            candidates: BTreeMap::new(),
        };
        if a.columns.is_empty() || a.keys.is_empty() {
            return Ok(out);
        }
        let cols = a
            .keys
            .iter()
            .chain(&a.columns)
            .map(|c| q(c))
            .collect::<Vec<_>>()
            .join(", ");
        let inner = if a.order.is_empty() {
            format!("SELECT {cols} FROM {stage}")
        } else {
            let keys = a.keys.iter().map(|c| q(c)).collect::<Vec<_>>().join(", ");
            format!(
                "SELECT {cols} FROM (SELECT {cols}, rank() OVER (PARTITION BY {keys} ORDER BY {}) AS ekos_rank FROM {stage}) AS r WHERE ekos_rank = 1",
                a.order.join(", ")
            )
        };
        let (_, rows) = self.read_back(&format!("(SELECT DISTINCT * FROM ({inner}) AS i) AS d"))?;
        let n = a.keys.len();
        let mut by_key: BTreeMap<Vec<Option<String>>, Vec<Vec<Option<String>>>> = BTreeMap::new();
        // A null key is never collapsed (Kettle never matches it): not undecided.
        for r in rows
            .into_iter()
            .filter(|r| r[..n].iter().all(Option::is_some))
        {
            by_key
                .entry(r[..n].to_vec())
                .or_default()
                .push(r[n..].to_vec());
        }
        out.candidates = by_key.into_iter().filter(|(_, t)| t.len() > 1).collect();
        Ok(out)
    }

    /// Reads a built table back as text.
    fn read_back(&self, table: &str) -> Result<Table, String> {
        let r = self.run(&format!("SELECT * FROM {table}"))?;
        let header: Vec<String> = r.columns.iter().map(|c| c.name.clone()).collect();
        let rows = r
            .rows
            .iter()
            .map(|row| row.iter().map(trino_text).collect())
            .collect();
        Ok((header, rows))
    }

    /// Compares each target with the table the legacy run left in `dumps`.
    fn compare(
        &self,
        locations: &Locations,
        failed: &BTreeMap<String, String>,
        dumps: &[PathBuf],
        jobs_ran: &BTreeMap<String, bool>,
        job_errors: &BTreeMap<String, Vec<String>>,
        mutate: bool,
    ) -> anyhow::Result<(
        Vec<ekos_lakehouse_etl_verify::ModelCheck>,
        Option<ControlRows>,
    )> {
        use ekos_lakehouse_etl_verify as v;
        let mut checks = Vec::new();
        let mut control_rows = None;
        for m in self.targets {
            let table = m.table.clone();
            let not = |reason: String| v::ModelCheck::not_verified(&m.model, &table, reason);
            if !m.enabled {
                checks.push(not(format!("disabled: {}", m.disabled)));
                continue;
            }
            if let Some(why) = failed.get(&m.model) {
                checks.push(not(why.clone()));
                continue;
            }
            // Another writer of the same table that the translation left disabled (EKOS RFC 0284:
            // oVirt's ConfigurationSync writes each configuration table from two outputs): the
            // run's table holds that writer's rows too, which this model does not stand for.
            if let Some(other) = self
                .targets
                .iter()
                .find(|o| o.model != m.model && !o.enabled && o.table.eq_ignore_ascii_case(&table))
            {
                checks.push(not(format!(
                    "the table is also written by `{}`, which is disabled ({}): the run's table holds that writer's rows",
                    other.model,
                    other.disabled.chars().take(160).collect::<String>()
                )));
                continue;
            }
            if let Some(j) = m
                .jobs
                .iter()
                .find(|j| !jobs_ran.get(j.as_str()).copied().unwrap_or(false))
            {
                checks.push(not(format!(
                    "the job {j} did not run to its end in the sandbox"
                )));
                continue;
            }
            let Some(dump) = dumps.iter().find(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.to_lowercase()
                        .ends_with(&format!(".{}.csv", table.to_lowercase()))
                })
            }) else {
                checks.push(not(format!("the run dumped no table `{table}`")));
                continue;
            };
            let (th, trows) = v::parse_pg_csv(&std::fs::read_to_string(dump)?);
            let (dh, drows) = self
                .read_back(&self.table(&locations[&m.model]))
                .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
            let (cols, excluded) = v::columns_to_compare(&th, &dh, &m.clock, self.surrogates);
            {
                let mut out = self.outputs.borrow_mut();
                let key = if out.contains_key(&m.model) {
                    format!("{}@r2", m.model)
                } else {
                    m.model.clone()
                };
                out.insert(key, (drows.len(), rows_sha256(&cols, &dh, &drows)));
            }
            let undecided = match m
                .arrival
                .as_ref()
                .and_then(|a| Some((a, locations.get(&a.stage)?)))
            {
                Some((a, loc)) => Some(
                    self.undecided(a, &self.table(loc))
                        .map_err(|e| anyhow::anyhow!("Trino: {e}"))?,
                ),
                None => None,
            };
            let options = v::CompareOptions {
                key: config_list(&m.sql, "unique_key"),
                tolerance: self.checking.tolerance.clone(),
                undecided,
            };
            let (outcome, tolerance_applied) =
                match v::compare_with(&cols, (&th, &trows), (&dh, &drows), &options) {
                    Ok(c) => (c.outcome, c.tolerance_applied),
                    Err(e) => (v::Outcome::NotVerified { reason: e }, 0),
                };
            let mutation = (mutate
                && self.checking.mutants
                && matches!(outcome, v::Outcome::Equal { rows } if rows > 0))
            .then(|| {
                let body = self.sql_with(&m.sql, locations);
                let loc = &locations[&m.model];
                let scratch = self.table(&(loc.0.clone(), format!("{}__mutant", loc.1)));
                let mut run = |candidate: &str| -> Result<v::Outcome, String> {
                    self.run(&format!("CREATE TABLE {scratch} AS {candidate}"))?;
                    let read = self.read_back(&scratch);
                    let _ = self.run(&format!("DROP TABLE {scratch}"));
                    let (mh, mrows) = read?;
                    v::compare_with(&cols, (&th, &trows), (&mh, &mrows), &options)
                        .map(|c| c.outcome)
                };
                v::mutate::check(
                    &m.model,
                    &body,
                    v::mutate::MAX_MUTANTS,
                    &[self.prefix],
                    self.checking.reasons,
                    &mut run,
                )
            });
            if control_rows.is_none() && matches!(outcome, v::Outcome::Equal { rows } if rows > 0) {
                control_rows = Some((
                    cols.clone(),
                    (th.clone(), trows.clone()),
                    (dh.clone(), drows.clone()),
                ));
            }
            let job_errors: Vec<String> = m
                .jobs
                .iter()
                .flat_map(|j| job_errors.get(j).cloned().unwrap_or_default())
                .collect();
            checks.push(v::ModelCheck {
                model: m.model.clone(),
                table,
                columns: cols,
                excluded,
                outcome,
                job_errors,
                tolerance_applied,
                mutation,
            });
        }
        Ok((checks, control_rows))
    }
}

/// The run's dumps after its last job: the latest step directory of run `run` (`r1_…`), or of
/// any step for a run made before runs were named.
fn last_dumps(out_dir: &Path, run: &str) -> anyhow::Result<Option<Vec<PathBuf>>> {
    let steps: Vec<PathBuf> = std::fs::read_dir(out_dir.join("dumps"))?
        .flatten()
        .map(|e| e.path())
        .collect();
    let named = steps.iter().any(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("r1_"))
    });
    let last = steps
        .iter()
        .filter(|p| {
            !named
                || p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&format!("{run}_")))
        })
        .max();
    Ok(match last {
        Some(d) => Some(std::fs::read_dir(d)?.flatten().map(|e| e.path()).collect()),
        None => None,
    })
}

fn checks_summary(
    checks: &[ekos_lakehouse_etl_verify::ModelCheck],
    built: usize,
    failed: usize,
) -> String {
    let count = |r: &str| checks.iter().filter(|c| c.result() == r).count();
    let mut s = format!(
        "{} equal, {} differ, {} not verified; {built} models built, {failed} failed to build",
        count("equal"),
        count("differs"),
        count("not_verified")
    );
    if count("order_dependent") > 0 {
        s.push_str(&format!("; {} order-dependent", count("order_dependent")));
    }
    s
}

/// What the run directory says: its plan, the runner's manifest, where its files are.
pub struct RunDir<'a> {
    pub run: &'a Path,
    pub out_dir: &'a Path,
    pub manifest: &'a serde_json::Value,
    pub plan_doc: &'a serde_json::Value,
    /// Turns the manifest's `to` into the path form the legacy run saw (Windows: backslashes).
    pub legacy_dir: &'a dyn Fn(&str) -> String,
    /// The report's `project`, and the words of its `scope` for one run and for two.
    pub project: &'a str,
    pub scope_one: &'a str,
    pub scope_two: &'a str,
}

impl RunDir<'_> {
    fn inputs_of(&self, dir: &str) -> Vec<(PathBuf, String)> {
        self.plan_doc["inputs"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(
                self.manifest["sandbox_settings"]["inputs"]
                    .as_array()
                    .into_iter()
                    .flatten(),
            )
            .map(|(p, m)| {
                (
                    self.run
                        .join(dir)
                        .join(p["from"].as_str().unwrap_or_default()),
                    (self.legacy_dir)(m["to"].as_str().unwrap_or_default()),
                )
            })
            .collect()
    }

    fn jobs_of(&self, name: &str) -> impl Iterator<Item = &serde_json::Value> {
        self.manifest["jobs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(move |j| j["run"].as_str().is_none_or(|r| r == name))
    }

    fn jobs_ran(&self, name: &str) -> BTreeMap<String, bool> {
        self.jobs_of(name)
            .map(|j| {
                (
                    j["job"].as_str().unwrap_or_default().to_string(),
                    j["exit"] == json!(0),
                )
            })
            .collect()
    }

    /// The lines a job wrote to its error output on a run (the runner keeps the first three).
    fn job_errors(&self, name: &str) -> BTreeMap<String, Vec<String>> {
        self.jobs_of(name)
            .map(|j| {
                (
                    j["job"].as_str().unwrap_or_default().to_string(),
                    j["exception"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.as_str().map(|t| t.chars().take(400).collect()))
                        .collect(),
                )
            })
            .collect()
    }
}

/// Lands, builds and compares, for the first run and, when the run has one, the second; returns
/// the report.
pub fn verify_in(h: &Harness<'_>, rd: &RunDir<'_>) -> anyhow::Result<serde_json::Value> {
    use ekos_lakehouse_etl_verify as v;
    let locations: Locations = h
        .nodes
        .iter()
        .map(|m| (m.name.clone(), m.location.clone()))
        .collect();

    // Run 1: each model's first build.
    let landed = h.lander.land(h, &rd.inputs_of("inputs"), false)?;
    let (built, failed) = h.build_all(&|m, sql| {
        let body = h.sql_with(sql, &locations);
        let body = if m.layer == NodeLayer::Snapshot {
            // dbt's first version: from now, open, with a version id over the key and its start.
            let key: Vec<String> = config_list(sql, "unique_key")
                .iter()
                .map(|k| format!("CAST(b.{} AS varchar)", q(k)))
                .collect();
            format!(
                "SELECT b.*, CAST(current_timestamp AS timestamp(6)) AS dbt_valid_from, CAST(NULL AS timestamp(6)) AS dbt_valid_to, to_hex(md5(to_utf8(concat_ws('|', {}, CAST(current_timestamp AS varchar))))) AS dbt_scd_id FROM (\n{body}\n) AS b",
                key.join(", ")
            )
        } else {
            body
        };
        h.run(&format!("CREATE TABLE {} AS {body}", h.table(&locations[&m.name])))
            .map(|_| ())
    });
    let dumps =
        last_dumps(rd.out_dir, "r1")?.ok_or_else(|| anyhow::anyhow!("the run has no dumps"))?;
    let (checks, control_rows) = h.compare(
        &locations,
        &failed,
        &dumps,
        &rd.jobs_ran("r1"),
        &rd.job_errors("r1"),
        true,
    )?;
    // The comparer's control: one dbt row removed must be found.
    let control = match &control_rows {
        Some((cols, (th, trows), (dh, drows))) => v::Control::plant(cols, (th, trows), (dh, drows)),
        None => v::Control::not_run("no model compared equal with rows to plant a difference in"),
    };
    let report = v::Report::new(
        checks,
        control,
        h.checking.tolerance.clone(),
        h.checking.data,
    );
    let summary = report.summary(built.len(), failed.len());

    // Run 2: the jobs again on the tables run 1 left, the models as dbt's second run builds them.
    let second = if rd.run.join("inputs-r2").is_dir() {
        Some(second_run(h, rd, &locations, &built)?)
    } else {
        None
    };
    Ok(json!({
        "project": rd.project,
        "run": rd.run.display().to_string(),
        "run_day": rd.manifest["run_day"],
        "scope": if second.is_some() { rd.scope_two } else { rd.scope_one },
        "data": report.data,
        "tolerance": report.tolerance,
        "tolerance_in_words": report.tolerance_in_words,
        "landed": landed,
        "build_failures": failed,
        "models": report.models,
        "control": report.control,
        "mutation_score": report.mutation_score,
        "summary": summary,
        "second_run": second,
    }))
}

/// The directory of a run's inputs as the runner's plan names them: `inputs` for run 1,
/// `inputs-r2` for run 2, with the directory the legacy run read each from.
pub fn run_inputs(rd: &RunDir<'_>, run: &str) -> Vec<(PathBuf, String)> {
    rd.inputs_of(if run == "r1" { "inputs" } else { "inputs-r2" })
}

/// EKOS RFC 0285: the tables dbt itself built (a Dagster partition run, not this harness)
/// compared with the tables the legacy run left after run `run` (`r1`, `r2`). Nothing is built
/// and there is no mutation check: what is checked is where the orchestrator put the rows.
pub fn compare_built(
    h: &Harness<'_>,
    rd: &RunDir<'_>,
    run: &str,
) -> anyhow::Result<serde_json::Value> {
    use ekos_lakehouse_etl_verify as v;
    let locations: Locations = h
        .nodes
        .iter()
        .map(|m| (m.name.clone(), m.location.clone()))
        .collect();
    let dumps = last_dumps(rd.out_dir, run)?
        .ok_or_else(|| anyhow::anyhow!("the run has no dumps for {run}"))?;
    // A target dbt did not build (its build failed, or an upstream one did) is not verified,
    // with why; the rest are compared (EKOS RFC 0291: a Pentaho package builds only in part).
    let not_built: BTreeMap<String, String> = h
        .targets
        .iter()
        .filter(|t| t.enabled)
        .filter_map(|t| {
            let loc = locations.get(&t.model)?;
            h.run(&format!("SELECT * FROM {} WHERE false", h.table(loc)))
                .err()
                .map(|e| {
                    (
                        t.model.clone(),
                        format!(
                            "dbt did not build it in the lakehouse ({})",
                            short_error(&e)
                        ),
                    )
                })
        })
        .collect();
    let (checks, control_rows) = h.compare(
        &locations,
        &not_built,
        &dumps,
        &rd.jobs_ran(run),
        &rd.job_errors(run),
        false,
    )?;
    let control = match &control_rows {
        Some((cols, (th, trows), (dh, drows))) => v::Control::plant(cols, (th, trows), (dh, drows)),
        None => v::Control::not_run("no model compared equal with rows to plant a difference in"),
    };
    let report = v::Report::new(
        checks,
        control,
        h.checking.tolerance.clone(),
        h.checking.data,
    );
    let count = |r: &str| report.models.iter().filter(|c| c.result() == r).count();
    let mut summary = format!(
        "{} equal, {} differ, {} not verified (tables dbt built); comparer control: {}",
        count("equal"),
        count("differs"),
        count("not_verified"),
        report.control.word()
    );
    if count("order_dependent") > 0 {
        summary.push_str(&format!("; {} order-dependent", count("order_dependent")));
    }
    Ok(json!({
        "project": rd.project,
        "run": rd.run.display().to_string(),
        "legacy_run": run,
        "scope": "the tables dbt built in the lakehouse, compared with the tables the legacy run left",
        "models": report.models,
        "control": report.control,
        "summary": summary,
    }))
}

/// Run 2: re-land the run-2 inputs, build each model as dbt's incremental run would on run 1's
/// tables, and compare with the tables after the legacy second run. Every table is new (`…__r2`):
/// Trino's memory catalog has no MERGE.
fn second_run(
    h: &Harness<'_>,
    rd: &RunDir<'_>,
    first: &Locations,
    built_first: &BTreeSet<String>,
) -> anyhow::Result<serde_json::Value> {
    let landed = h.lander.land(h, &rd.inputs_of("inputs-r2"), true)?;
    let second: Locations = first
        .iter()
        .map(|(k, (s, a))| (k.clone(), (s.clone(), format!("{a}__r2"))))
        .collect();
    let (built, mut failed) = h.build_all(&|m, sql| {
        if !built_first.contains(&m.name) {
            return Err("it did not build on run 1".into());
        }
        build_second(h, m, sql, first, &second)
    });
    for m in h
        .nodes
        .iter()
        .filter(|m| m.enabled && !built.contains(&m.name))
    {
        failed
            .entry(m.name.clone())
            .or_insert_with(|| "not built".into());
    }
    let dumps = last_dumps(rd.out_dir, "r2")?
        .ok_or_else(|| anyhow::anyhow!("the run has no run-2 dumps"))?;
    let (checks, _) = h.compare(
        &second,
        &failed,
        &dumps,
        &rd.jobs_ran("r2"),
        &rd.job_errors("r2"),
        false,
    )?;
    let summary = checks_summary(&checks, built.len(), failed.len());
    Ok(json!({ "landed": landed, "build_failures": failed, "models": checks, "summary": summary }))
}

/// One node's second build into `second`, reading run 1's tables in `first`.
fn build_second(
    h: &Harness<'_>,
    m: &Node,
    sql: &str,
    first: &Locations,
    second: &Locations,
) -> Result<(), String> {
    let old = h.table(&first[&m.name]);
    let new = h.table(&second[&m.name]);
    let mut locs = second.clone();
    locs.insert("__this__".into(), first[&m.name].clone());
    let keys = config_list(sql, "unique_key");
    let same = |a: &str, b: &str| {
        keys.iter()
            .map(|k| format!("{a}.{} = {b}.{}", q(k), q(k)))
            .collect::<Vec<_>>()
            .join(" AND ")
    };
    if m.layer == NodeLayer::Snapshot {
        // dbt's check strategy: close the current version of a key whose compared columns changed,
        // insert the new versions and new keys; keys gone from the source are left as they are.
        let src = format!(
            "{}.{}",
            (h.schema)(&first[&m.name].0),
            q(&format!("{}__src", first[&m.name].1))
        );
        h.run(&format!("CREATE TABLE {src} AS {}", h.sql_with(sql, &locs)))?;
        let cols: Vec<String> = h
            .run(&format!("SELECT * FROM {src} WHERE false"))?
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        let check = config_list(sql, "check_cols");
        let changed = |a: &str, b: &str| {
            check
                .iter()
                .map(|c| format!("{a}.{} IS DISTINCT FROM {b}.{}", q(c), q(c)))
                .collect::<Vec<_>>()
                .join(" OR ")
        };
        let key_text: Vec<String> = keys
            .iter()
            .map(|k| format!("CAST(s.{} AS varchar)", q(k)))
            .collect();
        let o_cols: Vec<String> = cols.iter().map(|c| format!("o.{}", q(c))).collect();
        let s_cols: Vec<String> = cols.iter().map(|c| format!("s.{}", q(c))).collect();
        let sql2 = format!(
            "SELECT {oc}, o.dbt_valid_from, CASE WHEN o.dbt_valid_to IS NULL AND EXISTS (SELECT 1 FROM {src} s WHERE {k} AND ({ch})) THEN CAST(current_timestamp AS timestamp(6)) ELSE o.dbt_valid_to END AS dbt_valid_to, o.dbt_scd_id FROM {old} o \
             UNION ALL \
             SELECT {sc}, CAST(current_timestamp AS timestamp(6)), CAST(NULL AS timestamp(6)), to_hex(md5(to_utf8(concat_ws('|', {kt}, CAST(current_timestamp AS varchar))))) FROM {src} s \
             WHERE NOT EXISTS (SELECT 1 FROM {old} o WHERE o.dbt_valid_to IS NULL AND {k}) \
                OR EXISTS (SELECT 1 FROM {old} o WHERE o.dbt_valid_to IS NULL AND {k} AND ({ch}))",
            oc = o_cols.join(", "),
            sc = s_cols.join(", "),
            k = same("o", "s"),
            ch = changed("o", "s"),
            kt = key_text.join(", "),
        );
        return h.run(&format!("CREATE TABLE {new} AS {sql2}")).map(|_| ());
    }
    let materialization = m.materialization.as_str();
    if !materialization.starts_with("incremental") {
        // A table or a view: built again.
        return h
            .run(&format!("CREATE TABLE {new} AS {}", h.sql_with(sql, &locs)))
            .map(|_| ());
    }
    let inc = h.sql_with(&incremental_branch(sql), &locs);
    if materialization.contains("append") {
        return h
            .run(&format!(
                "CREATE TABLE {new} AS SELECT * FROM {old} UNION ALL SELECT * FROM (\n{inc}\n) AS n"
            ))
            .map(|_| ());
    }
    // A merge: the incremental rows replace the rows with their keys.
    let tmp = format!(
        "{}.{}",
        (h.schema)(&second[&m.name].0),
        q(&format!("{}__inc", first[&m.name].1))
    );
    h.run(&format!("CREATE TABLE {tmp} AS {inc}"))?;
    h.run(&format!(
        "CREATE TABLE {new} AS SELECT * FROM {old} o WHERE NOT EXISTS (SELECT 1 FROM {tmp} n WHERE {}) UNION ALL SELECT * FROM {tmp}",
        same("o", "n")
    ))
    .map(|_| ())
}

/// Every schema in `created` emptied and dropped: what a verification made goes, whatever happened.
pub fn drop_schemas(client: &ekos_lakehouse_trino::Client, created: &[String]) {
    for sc in created {
        if let Ok(r) = client.execute(&format!("SHOW TABLES FROM {sc}")) {
            for row in r.rows {
                if let Some(tname) = row.first().and_then(|x| x.as_str()) {
                    let _ = client.execute(&format!("DROP TABLE {sc}.\"{tname}\""));
                }
            }
        }
        let _ = client.execute(&format!("DROP SCHEMA {sc}"));
    }
}

/// The report on the terminal: one line per model, the details under it, the summaries.
pub fn print_report(report: &serde_json::Value) {
    for c in report["models"].as_array().into_iter().flatten() {
        println!(
            "{:<12} {} → {}{}",
            c["result"].as_str().unwrap_or_default(),
            c["model"].as_str().unwrap_or_default(),
            c["table"].as_str().unwrap_or_default(),
            c["reason"]
                .as_str()
                .map(|r| format!(": {r}"))
                .unwrap_or_default()
        );
    }
    print_details(
        report["models"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default(),
    );
    println!("run 1: {}", report["summary"].as_str().unwrap_or_default());
    if let Some(second) = report["second_run"].as_object() {
        for c in second["models"].as_array().into_iter().flatten() {
            if c["result"] == "not_verified" {
                continue;
            }
            println!(
                "run 2: {:<12} {} → {}",
                c["result"].as_str().unwrap_or_default(),
                c["model"].as_str().unwrap_or_default(),
                c["table"].as_str().unwrap_or_default()
            );
        }
        println!("run 2: {}", second["summary"].as_str().unwrap_or_default());
    }
}

/// Under the per-model lines: where each difference is, and each model's mutation check.
fn print_details(models: &[serde_json::Value]) {
    for c in models {
        let name = c["model"].as_str().unwrap_or_default();
        if let Some(cols) = c["by_column"]["columns"].as_array() {
            let named: Vec<&str> = cols.iter().filter_map(|x| x["column"].as_str()).collect();
            println!(
                "  {name}: differs in {} (by {})",
                if named.is_empty() {
                    "no single column".to_string()
                } else {
                    named.join(", ")
                },
                c["by_column"]["basis"].as_str().unwrap_or_default()
            );
        }
        let m = &c["mutation"];
        if let Some(why) = m["not_run"].as_str().filter(|_| m["scored"] == json!(0)) {
            println!("  {name}: mutation check not run: {why}");
        } else if m.is_object() {
            println!("  {name}: mutants {}/{} killed", m["killed"], m["scored"]);
            for x in m["mutants"].as_array().into_iter().flatten() {
                if x["status"] == "killed" {
                    continue;
                }
                println!(
                    "    {} {}: {} → {}{}",
                    x["status"].as_str().unwrap_or_default(),
                    x["id"].as_str().unwrap_or_default(),
                    x["before"].as_str().unwrap_or_default(),
                    x["after"].as_str().unwrap_or_default(),
                    x["reason"]
                        .as_str()
                        .or(x["why"].as_str())
                        .map(|r| format!(" ({r})"))
                        .unwrap_or_default()
                );
            }
        }
    }
}

/// A person's reasons for surviving mutants, `<state>/<pkg>.mutation-reasons.json`; the tool
/// never writes this file.
pub fn read_reasons(path: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
        }
        Err(_) => Ok(Default::default()),
    }
}

/// The first line of an engine error, without the query id Trino puts in front.
fn short_error(e: &str) -> String {
    let line = e.lines().next().unwrap_or_default();
    let line = line.strip_prefix("Trino query failed: ").unwrap_or(line);
    line.chars().take(160).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_engine_error_is_shortened_to_its_first_line() {
        assert_eq!(
            super::short_error("Trino query failed: TABLE_NOT_FOUND: no table\nat …"),
            "TABLE_NOT_FOUND: no table"
        );
    }

    use super::*;

    #[test]
    fn config_values_and_lists() {
        let sql = "{{ config(materialized='incremental', unique_key=['a', 'b'], alias='t') }}";
        assert_eq!(config_value(sql, "alias").as_deref(), Some("t"));
        assert_eq!(config_list(sql, "unique_key"), vec!["a", "b"]);
        assert!(config_list(sql, "check_cols").is_empty());
    }

    #[test]
    fn the_incremental_branch_and_this() {
        let sql =
            "SELECT * FROM {{ this }}{% if is_incremental() %} WHERE x > 1{% else %}{% endif %}";
        assert_eq!(
            incremental_branch(sql),
            "SELECT * FROM {{ ref('__this__') }} WHERE x > 1"
        );
        assert_eq!(refs_in("{{ ref('a') }} {{ ref('b') }}"), vec!["a", "b"]);
    }
}
