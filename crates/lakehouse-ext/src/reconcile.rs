//! RFC 0192 §6: every bronze table reconciled against its source on every run, with a planted
//! control proving the reconciliation can fail.
//!
//! The source is read directly from PostgreSQL, bronze through the read-only `TrinoReader`
//! (RFC 0156's independent-oracle rule). An incremental table is compared through its current
//! state: the latest version of each key, tombstones removed.

use ekos_kir::source_capabilities::SourceCapabilities;
use ekos_lakehouse_bronze::plan::{Plan, PlanSettings, TablePlan};
use ekos_lakehouse_bronze::render;
use ekos_lakehouse_bronze::typemap::ident;
use ekos_migrate_validate::dialect::{
    ColumnRule, Dialect, bucket_checksum_query, canon_expr, count_query,
};
use ekos_migrate_validate::tiers::{UnitPlan, run_v1, run_v2, run_v3};
use ekos_migrate_validate::{EngineReader, ReadError};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Every tier agreed and the planted control fired.
    Green,
    /// A tier found a difference.
    Diverged,
    /// The tiers agreed but the control did not fire: agreement proves nothing.
    Unverified,
}

#[derive(Debug, Clone, Serialize)]
pub struct TierResult {
    pub tier: &'static str,
    pub divergences: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reconciliation {
    pub table: String,
    pub tiers: Vec<TierResult>,
    /// Columns without a canonical rule (arrays, floats), named rather than silently skipped.
    pub not_compared: Vec<String>,
    /// `Some(true)`: the planted control was detected, as it must be. `None`: not applicable
    /// (no rows to plant in).
    pub control_fired: Option<bool>,
    pub control_detail: String,
    pub verdict: Verdict,
}

pub(crate) use ekos_lakehouse_lake_client::key::{key_expr, rule};

/// Source and bronze, connected, and whether the source's dialect may be trusted.
pub struct Comparison<'a> {
    pub source: Box<dyn crate::source::Source>,
    pub bronze: Box<dyn EngineReader>,
    settings: &'a crate::settings::Settings,
    plan: &'a Plan,
    pub trust: SourceCapabilities,
}

impl<'a> Comparison<'a> {
    pub fn open(
        settings: &'a crate::settings::Settings,
        plan: &'a Plan,
        run: &str,
    ) -> anyhow::Result<Self> {
        let source = crate::plan_cmd::connect_source(settings, &format!("lakehouse-{run}"))?;
        // RFC 0255 §3.5: a dialect that has not passed the conformance kit on this source proves
        // nothing by agreeing; its tables are never healthy.
        let provider = settings.engines.get(&plan.settings.source_engine)?;
        let report = crate::capabilities::conformance(provider.as_ref(), source.as_ref());
        let trust = crate::capabilities::record(provider.as_ref(), settings, &[], report.as_ref());
        Ok(Self {
            source,
            bronze: settings.bronze_reader()?,
            settings,
            plan,
            trust,
        })
    }

    /// With the trust an earlier one has tried.
    pub fn trusting(
        settings: &'a crate::settings::Settings,
        plan: &'a Plan,
        run: &str,
        trust: SourceCapabilities,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            source: crate::plan_cmd::connect_source(settings, &format!("lakehouse-{run}"))?,
            bronze: settings.bronze_reader()?,
            settings,
            plan,
            trust,
        })
    }

    /// EKOS RFC 0303 §7: a CDC table is compared once bronze holds every transaction the source
    /// committed before now. `wanted` are the tables to compare; all when empty.
    pub fn wait_for_stream(
        &self,
        cdc_dir: &std::path::Path,
        wanted: &[String],
    ) -> anyhow::Result<()> {
        let streamed = ekos_lakehouse_bronze::cdc::tables(self.plan);
        let Some(c) = &self.plan.settings.cdc else {
            return Ok(());
        };
        if !streamed
            .iter()
            .any(|t| wanted.is_empty() || wanted.contains(t))
        {
            return Ok(());
        }
        let target = crate::cdc::source_position(self.source.reader(), &streamed)?;
        let timeout =
            std::time::Duration::from_secs(self.settings.cdc.quiesce_timeout_secs.unwrap_or(120));
        let got = crate::cdc::quiesce(cdc_dir, &c.source, target, timeout)?;
        eprintln!("cdc: bronze holds the source up to position {got} (asked {target})");
        Ok(())
    }

    /// One table, with the queries that say so.
    pub fn compare(&self, t: &TablePlan) -> anyhow::Result<(Reconciliation, Vec<String>)> {
        let (src, tgt) = (self.source.reader(), self.bronze.as_ref());
        let mut r = reconcile(t, &self.plan.settings, src, tgt)?;
        crate::capabilities::apply_trust(&mut r, &self.trust);
        let q = evidence_queries(t, &self.plan.settings, src.dialect(), tgt.dialect())?;
        Ok((r, q))
    }
}

/// Bronze's current state as a relation in the target engine's SQL (EKOS RFC 0308 §3): the generated
/// query as it is for Trino, through the native dialect for `ekos-lake`.
pub(crate) fn current(t: &TablePlan, s: &PlanSettings, tgt: Dialect) -> Result<String, ReadError> {
    let sql = in_dialect(&render::current_sql(t, s), tgt)?;
    Ok(format!("({sql}) AS t"))
}

/// A query written for Trino, in the SQL of the engine that is to run it.
pub(crate) fn in_dialect(sql: &str, tgt: Dialect) -> Result<String, ReadError> {
    if tgt != ekos_lakehouse_lake_client::canon::dialect() {
        return Ok(sql.to_string());
    }
    ekos_lakehouse_lake_sql::query(sql).map_err(|e| ReadError::Query {
        engine: tgt.name().into(),
        message: e.to_string(),
    })
}

/// A name as the source's dialect quotes it: a registered dialect its own way (MySQL backticks,
/// since `"x"` is a string there), the built-in ones with `"`.
fn quoted(d: Dialect, name: &str) -> String {
    match d {
        Dialect::Registered(c) => c.quote_ident(name),
        _ => ident(name),
    }
}

/// The reconciliation of `t` with its source read in `src` and bronze in `tgt`, each reader's own
/// dialect (RFC 0255 §3.4: no engine is named here).
pub fn unit_plan(
    t: &TablePlan,
    s: &PlanSettings,
    src: Dialect,
    tgt: Dialect,
) -> Result<(UnitPlan, Vec<String>), ReadError> {
    let compared: Vec<(String, ColumnRule)> = t
        .columns
        .iter()
        .filter_map(|m| m.compare.map(|c| (m.column.clone(), rule(c))))
        .collect();
    let not_compared = t
        .columns
        .iter()
        .filter(|m| m.compare.is_none())
        .map(|m| format!("{} ({})", m.column, m.pg_type))
        .collect();
    let key: Vec<(String, ColumnRule)> = if t.primary_key.is_empty() {
        compared.clone()
    } else {
        compared
            .iter()
            .filter(|(c, _)| t.primary_key.contains(c))
            .cloned()
            .collect()
    };
    let unit = UnitPlan {
        unit: format!("{}.{}", t.schema, t.table),
        source_table: format!("{}.{}", quoted(src, &t.schema), quoted(src, &t.table)),
        target_table: current(t, s, tgt)?,
        source_pk: key_expr(src, &key),
        target_pk: key_expr(tgt, &key),
        source_columns: compared
            .iter()
            .map(|(c, r)| canon_expr(src, c, *r))
            .collect(),
        target_columns: compared
            .iter()
            .map(|(c, r)| canon_expr(tgt, c, *r))
            .collect(),
        buckets: 64,
        // An engine that cannot build one row string (Oracle stops at 4000 bytes, RFC 0216 §2.5)
        // has its columns digested one by one.
        digest_columns: src.digest_columns(),
    };
    Ok((unit, not_compared))
}

fn describe(d: &[ekos_migrate_validate::divergence::Divergence]) -> Vec<String> {
    d.iter()
        .map(|x| format!("{}: {}", x.locus, x.detail))
        .collect()
}

/// V1–V3, then the control: V3 again with one row's last compared column changed in the target
/// query. If V3 does not flag it, the run is unverified.
pub fn reconcile(
    t: &TablePlan,
    s: &PlanSettings,
    source: &dyn EngineReader,
    target: &dyn EngineReader,
) -> Result<Reconciliation, ReadError> {
    let (unit, not_compared) = unit_plan(t, s, source.dialect(), target.dialect())?;
    let names: Vec<String> = t
        .columns
        .iter()
        .filter(|m| m.compare.is_some())
        .map(|m| m.column.clone())
        .collect();
    // A value a side cannot render canonically (a NULL bucket, an unparseable aggregate) is a
    // difference to report, not a reason to stop: LedgerSMB's `infinity` timestamp, misread by
    // the connector, surfaced first as "cannot parse '' as u32".
    let as_result =
        |tier: &'static str,
         r: Result<Vec<ekos_migrate_validate::divergence::Divergence>, ReadError>| {
            TierResult {
                tier,
                divergences: match r {
                    Ok(o) => describe(&o),
                    Err(ReadError::Parse {
                        value,
                        as_type,
                        column,
                    }) => vec![format!(
                        "{}: a side returned {value:?} where the tier expected {as_type} (column {column}) \
                 — a value it cannot render canonically",
                        unit.unit
                    )],
                    Err(e) => vec![format!("{}: {e}", unit.unit)],
                },
            }
        };
    if names.is_empty() {
        // Floats only, say: the tiers on values would have no column to ask for.
        let tiers = vec![as_result(
            "V1",
            run_v1(&unit, source, target).map(|o| o.divergences),
        )];
        let verdict = if tiers[0].divergences.is_empty() {
            Verdict::Unverified
        } else {
            Verdict::Diverged
        };
        return Ok(Reconciliation {
            table: unit.unit,
            tiers,
            not_compared,
            control_fired: None,
            control_detail: "only the rows were counted: no column has a type that is compared"
                .into(),
            verdict,
        });
    }
    let tiers = vec![
        as_result("V1", run_v1(&unit, source, target).map(|o| o.divergences)),
        as_result(
            "V2",
            run_v2(&unit, source, target, &names).map(|o| o.divergences),
        ),
        as_result("V3", run_v3(&unit, source, target).map(|o| o.divergences)),
    ];
    let diverged = tiers.iter().any(|t| !t.divergences.is_empty());

    // The control: plant a difference in one existing row, in the query only. Pointless once a
    // tier already diverged: that run has proved the comparison can fail.
    if diverged {
        return Ok(Reconciliation {
            table: unit.unit,
            tiers,
            not_compared,
            control_fired: None,
            control_detail: "not run: the tiers already found a difference".into(),
            verdict: Verdict::Diverged,
        });
    }
    // Counted, not inferred from an empty minimum: a key's canonical form may be empty text
    // (EKOS RFC 0322: a `hierarchyid` root is zero bytes).
    let first_key = target.query(&format!(
        "SELECT min({}), count(*) FROM {}",
        unit.target_pk, unit.target_table
    ))?;
    let key = first_key
        .first()
        .filter(|r| r.get(1).is_some_and(|n| n.trim() != "0"))
        .and_then(|r| r.first())
        .cloned();
    let (control_fired, control_detail) = match (key, unit.target_columns.last()) {
        (Some(key), Some(last)) => {
            let lit = format!("'{}'", key.replace('\'', "''"));
            let n = unit.target_columns.len();
            let mut target_columns = unit.target_columns.clone();
            target_columns[n - 1] = format!(
                "(CASE WHEN {} = {lit} THEN {last} || 'x' ELSE {last} END)",
                unit.target_pk
            );
            let planted = UnitPlan {
                unit: unit.unit.clone(),
                source_table: unit.source_table.clone(),
                target_table: unit.target_table.clone(),
                source_pk: unit.source_pk.clone(),
                target_pk: unit.target_pk.clone(),
                source_columns: unit.source_columns.clone(),
                target_columns,
                buckets: unit.buckets,
                digest_columns: unit.digest_columns,
            };
            match run_v3(&planted, source, target) {
                Ok(o) => (
                    Some(!o.divergences.is_empty()),
                    format!("one row's {} changed in the query", names[n - 1]),
                ),
                Err(e) => (Some(false), format!("the control could not be read: {e}")),
            }
        }
        _ => (None, "no rows to plant a difference in".into()),
    };
    let verdict = if control_fired == Some(false) {
        Verdict::Unverified
    } else {
        Verdict::Green
    };
    Ok(Reconciliation {
        table: unit.unit,
        tiers,
        not_compared,
        control_fired,
        control_detail,
        verdict,
    })
}

/// The queries a reconciliation runs, for the fact's evidence: counts and bucket checksums on
/// both sides. They read aggregates only.
pub fn evidence_queries(
    t: &TablePlan,
    s: &PlanSettings,
    src: Dialect,
    tgt: Dialect,
) -> Result<Vec<String>, ReadError> {
    let (u, _) = unit_plan(t, s, src, tgt)?;
    Ok(vec![
        count_query(src, &u.source_table),
        count_query(tgt, &u.target_table),
        bucket_checksum_query(
            src,
            &u.source_table,
            &u.source_pk,
            &u.source_row(src),
            u.buckets,
        ),
        bucket_checksum_query(
            tgt,
            &u.target_table,
            &u.target_pk,
            &u.target_row(tgt),
            u.buckets,
        ),
    ])
}
