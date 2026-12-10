//! Comparing a model's rows with the table the legacy job wrote (EKOS RFC 0268 phase 3, moved here and
//! extended by RFC 0281): multisets of normalised rows, a per-column report when they differ, explicit
//! tolerances, and the comparer's own control.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::mutate::ModelMutation;

/// One row: each value as text, `None` for SQL null.
pub type Row = Vec<Option<String>>;

/// How many sample rows or values a report keeps per side.
pub const SAMPLES: usize = 20;

/// A value as text both sides can agree on: trimmed; booleans `true`/`false`; a number without
/// trailing fraction zeros; a timestamp without a zero fraction. `None` is SQL null.
pub fn normalize(v: Option<&str>) -> Option<String> {
    let v = v?.trim();
    match v {
        "t" | "true" | "TRUE" => return Some("true".into()),
        "f" | "false" | "FALSE" => return Some("false".into()),
        _ => {}
    }
    if is_decimal(v) && v.contains('.') {
        let t = v.trim_end_matches('0').trim_end_matches('.');
        return Some(if t.is_empty() || t == "-" {
            "0".into()
        } else {
            t.to_string()
        });
    }
    // A `timestamptz` printed in a UTC session (`… 10:30:00+00`, EKOS RFC 0284: oVirt's history
    // tables) is the naive timestamp the other side has; any other offset is another instant and
    // is left as written.
    let v = if is_timestamp(v) {
        v.strip_suffix("+00:00")
            .or_else(|| v.strip_suffix("+00"))
            .unwrap_or(v)
    } else {
        v
    };
    // A date and the timestamp of its midnight are one value: `date` in one engine, `timestamp`
    // in the other.
    if is_timestamp(v) {
        if v[11..].chars().all(|c| matches!(c, '0' | ':' | '.')) {
            return Some(v[..10].to_string());
        }
        // `2026-11-22 16:16:30.000` → `2026-11-22 16:16:30`; `…30.120` → `…30.12`.
        if let Some((head, frac)) = v.split_once('.') {
            let frac = frac.trim_end_matches('0');
            return Some(if frac.is_empty() {
                head.to_string()
            } else {
                format!("{head}.{frac}")
            });
        }
    }
    Some(v.to_string())
}

fn is_decimal(v: &str) -> bool {
    !v.is_empty()
        && v.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
        && v.chars().filter(|c| *c == '.').count() <= 1
        && v.chars().any(|c| c.is_ascii_digit())
}

fn is_timestamp(v: &str) -> bool {
    v.len() >= 19 && v.as_bytes()[4] == b'-' && v.as_bytes()[10] == b' '
}

/// What equality allows beyond [`normalize`]. Both `None` is exact. A tolerance is applied to both
/// sides the same way and is always written into the report with how many values it changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tolerance {
    /// Numbers rounded half-even to this many decimals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u32>,
    /// Timestamp fractions truncated to this many digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction_digits: Option<u32>,
}

impl Tolerance {
    pub fn is_exact(&self) -> bool {
        self.decimals.is_none() && self.fraction_digits.is_none()
    }

    /// The tolerance in words, for a report's header.
    pub fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(d) = self.decimals {
            parts.push(format!("numbers rounded half-even to {d} decimals"));
        }
        if let Some(f) = self.fraction_digits {
            parts.push(format!("timestamp fractions truncated to {f} digits"));
        }
        if parts.is_empty() {
            "exact (after normalisation)".into()
        } else {
            parts.join("; ")
        }
    }

    /// `v` normalised and then made tolerant; the flag says whether the tolerance changed it.
    pub fn apply(&self, v: Option<&str>) -> (Option<String>, bool) {
        let Some(n) = normalize(v) else {
            return (None, false);
        };
        let mut out = n.clone();
        if let Some(d) = self.decimals
            && is_decimal(&out)
        {
            out = normalize(Some(&round_half_even(&out, d as usize))).unwrap_or(out);
        }
        if let Some(f) = self.fraction_digits
            && is_timestamp(&out)
            && let Some((head, frac)) = out.split_once('.')
        {
            let kept: String = frac.chars().take(f as usize).collect();
            out = normalize(Some(&format!("{head}.{kept}"))).unwrap_or(out);
        }
        let changed = out != n;
        (Some(out), changed)
    }
}

/// A decimal string rounded half-even to `places` decimals, digit by digit (no floating point).
fn round_half_even(v: &str, places: usize) -> String {
    let (sign, body) = match v.strip_prefix('-') {
        Some(b) => ("-", b),
        None => ("", v.strip_prefix('+').unwrap_or(v)),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    if frac.len() <= places {
        return v.to_string();
    }
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes().take(places)).collect();
    let next = frac.as_bytes()[places];
    let rest_nonzero = frac.as_bytes()[places + 1..].iter().any(|b| *b != b'0');
    let last_odd = digits.last().is_some_and(|d| (d - b'0') % 2 == 1);
    let up = next > b'5' || (next == b'5' && (rest_nonzero || last_odd));
    if up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] == b'9' {
                digits[i] = b'0';
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let int_len = digits.len() - places;
    let (i, f) = digits.split_at(int_len);
    let i = std::str::from_utf8(i).unwrap_or("0");
    let i = if i.is_empty() { "0" } else { i };
    let f = std::str::from_utf8(f).unwrap_or("");
    let all_zero = i.bytes().all(|b| b == b'0') && f.bytes().all(|b| b == b'0');
    let sign = if all_zero { "" } else { sign };
    if f.is_empty() {
        format!("{sign}{i}")
    } else {
        format!("{sign}{i}.{f}")
    }
}

/// The outcome of one model's comparison.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "result")]
pub enum Outcome {
    Equal {
        rows: usize,
    },
    Differs {
        legacy_rows: usize,
        dbt_rows: usize,
        /// Up to [`SAMPLES`] rows on one side only, each as its values.
        only_legacy: Vec<Row>,
        only_dbt: Vec<Row>,
        only_legacy_count: usize,
        only_dbt_count: usize,
        /// Which columns the difference is in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_column: Option<ColumnReport>,
    },
    NotVerified {
        reason: String,
    },
    /// EKOS RFC 0289: equal, except that for `undecided_keys` keys the legacy step kept whichever repeat
    /// arrived last and the transformation states no order that says which: `columns` matched one
    /// of the values a repeat had, on both sides. Never counted as equal.
    OrderDependent {
        rows: usize,
        undecided_keys: usize,
        order_columns: Vec<String>,
    },
}

/// How a per-column report was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// Rows paired by the model's key; a column counts the pairs whose values differ.
    Key,
    /// Each column's values compared as a multiset on their own: no pairing, so a value swapped
    /// between two rows is not seen here (the row result still sees it).
    Column,
}

/// Where a difference is, column by column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnReport {
    pub basis: Basis,
    /// The key rows were paired by (empty for [`Basis::Column`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key: Vec<String>,
    /// Why the key was not used, when one was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_not_used: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub keys_only_legacy: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub keys_only_dbt: usize,
    /// Only the columns that differ.
    pub columns: Vec<ColumnDiff>,
}

/// One column's difference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnDiff {
    pub column: String,
    /// By key: pairs whose values differ.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pairs_differing: usize,
    /// By key: up to [`SAMPLES`] `(key, legacy value, dbt value)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<(Row, Option<String>, Option<String>)>,
    /// By column: values on one side only (counted with multiplicity), and up to [`SAMPLES`] each.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub only_legacy_count: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub only_dbt_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_legacy: Vec<Option<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_dbt: Vec<Option<String>>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One model compared with the table the legacy jobs wrote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCheck {
    pub model: String,
    pub table: String,
    /// The columns compared.
    pub columns: Vec<String>,
    /// Columns left out, each with why.
    pub excluded: Vec<(String, String)>,
    #[serde(flatten)]
    pub outcome: Outcome,
    /// What the model's jobs wrote to their error output in the sandbox (a refused statement,
    /// rolled back while the job still exited 0): the reason a table may differ.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub job_errors: Vec<String>,
    /// How many values the run's tolerance changed in this model's comparison.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tolerance_applied: usize,
    /// The mutation check (RFC 0281 §4), for a model that compared equal with rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mutation: Option<ModelMutation>,
}

impl ModelCheck {
    /// A model that was not compared, with why.
    pub fn not_verified(model: &str, table: &str, reason: String) -> ModelCheck {
        ModelCheck {
            model: model.into(),
            table: table.into(),
            columns: vec![],
            excluded: vec![],
            outcome: Outcome::NotVerified { reason },
            job_errors: vec![],
            tolerance_applied: 0,
            mutation: None,
        }
    }

    /// `equal`, `differs`, `not_verified` or `order_dependent`.
    pub fn result(&self) -> &'static str {
        match self.outcome {
            Outcome::Equal { .. } => "equal",
            Outcome::Differs { .. } => "differs",
            Outcome::NotVerified { .. } => "not_verified",
            Outcome::OrderDependent { .. } => "order_dependent",
        }
    }
}

/// What a comparison is asked to do beyond the rows.
#[derive(Debug, Clone, Default)]
pub struct CompareOptions {
    /// The model's key, by name, for a by-key column report; empty for by-column.
    pub key: Vec<String>,
    pub tolerance: Tolerance,
    /// EKOS RFC 0289: keys whose last repeat the data does not decide.
    pub undecided: Option<Undecided>,
}

/// Keys of a dimension whose repeats, ranked first by the stated order (every repeat when there
/// is none), disagree on the type 1 columns: either value is what the legacy step could keep.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Undecided {
    /// The business key's columns, by name.
    pub key: Vec<String>,
    /// The type 1 columns, by name.
    pub columns: Vec<String>,
    /// Per key (its values in `key`'s order), the type 1 tuples it could keep. Only keys with
    /// more than one.
    pub candidates: BTreeMap<Row, Vec<Row>>,
}

/// What stands in for an undecided key's value on both sides.
const ORDER_DEPENDENT: &str = "\u{27e8}order-dependent\u{27e9}";

/// Replaces, in each row whose key is undecided, the type 1 values by one marker when they are one
/// of the key's candidates (normalised as the rows were). Returns the keys masked. A value that is
/// not a candidate is kept, so it still shows as a difference.
fn mask_undecided(
    columns: &[String],
    rows: &mut [Row],
    u: &Undecided,
    tolerance: &Tolerance,
) -> BTreeSet<Row> {
    let pos = |names: &[String]| -> Option<Vec<usize>> {
        names
            .iter()
            .map(|n| columns.iter().position(|c| c.eq_ignore_ascii_case(n)))
            .collect()
    };
    let (Some(ki), Some(ci)) = (pos(&u.key), pos(&u.columns)) else {
        return BTreeSet::new();
    };
    let norm = |r: &Row| -> Row { r.iter().map(|v| tolerance.apply(v.as_deref()).0).collect() };
    let candidates: BTreeMap<Row, BTreeSet<Row>> = u
        .candidates
        .iter()
        .map(|(k, ts)| (norm(k), ts.iter().map(norm).collect()))
        .collect();
    let mut masked = BTreeSet::new();
    for r in rows.iter_mut() {
        let k = key_of(r, &ki);
        let Some(ts) = candidates.get(&k) else {
            continue;
        };
        if ts.contains(&key_of(r, &ci)) {
            for i in &ci {
                r[*i] = Some(ORDER_DEPENDENT.to_string());
            }
            masked.insert(k);
        }
    }
    masked
}

/// A comparison's outcome and how many values the tolerance changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub outcome: Outcome,
    pub tolerance_applied: usize,
}

/// Compares two tables over `columns`, exactly after normalisation: multisets of rows. Each side is
/// `(header, rows)`; columns are matched case-insensitively.
pub fn compare(
    columns: &[String],
    legacy: (&[String], &[Row]),
    dbt: (&[String], &[Row]),
) -> Result<Outcome, String> {
    compare_with(columns, legacy, dbt, &CompareOptions::default()).map(|c| c.outcome)
}

type Bag = BTreeMap<Row, usize>;

/// [`compare`] with a key for the column report and a tolerance.
pub fn compare_with(
    columns: &[String],
    legacy: (&[String], &[Row]),
    dbt: (&[String], &[Row]),
    options: &CompareOptions,
) -> Result<Comparison, String> {
    let pick = |header: &[String], side: &str| -> Result<Vec<usize>, String> {
        columns
            .iter()
            .map(|c| {
                header
                    .iter()
                    .position(|h| h.eq_ignore_ascii_case(c))
                    .ok_or_else(|| format!("the {side} side has no column `{c}`"))
            })
            .collect()
    };
    let (li, di) = (pick(legacy.0, "legacy")?, pick(dbt.0, "dbt")?);
    let mut changed = 0usize;
    let mut project = |rows: &[Row], idx: &[usize]| -> Vec<Row> {
        rows.iter()
            .map(|r| {
                idx.iter()
                    .map(|i| {
                        let (v, c) = options
                            .tolerance
                            .apply(r.get(*i).and_then(|v| v.as_deref()));
                        changed += usize::from(c);
                        v
                    })
                    .collect()
            })
            .collect()
    };
    let (mut lrows, mut drows) = (project(legacy.1, &li), project(dbt.1, &di));
    let mut undecided: BTreeSet<Row> = BTreeSet::new();
    if let Some(u) = &options.undecided {
        undecided.extend(mask_undecided(columns, &mut lrows, u, &options.tolerance));
        undecided.extend(mask_undecided(columns, &mut drows, u, &options.tolerance));
    }
    let bag = |rows: &[Row]| {
        let mut m: Bag = BTreeMap::new();
        for r in rows {
            *m.entry(r.clone()).or_default() += 1;
        }
        m
    };
    let (l, d) = (bag(&lrows), bag(&drows));
    let (only_legacy, only_legacy_count) = minus(&l, &d);
    let (only_dbt, only_dbt_count) = minus(&d, &l);
    let outcome = if only_legacy_count == 0 && only_dbt_count == 0 && !undecided.is_empty() {
        Outcome::OrderDependent {
            rows: legacy.1.len(),
            undecided_keys: undecided.len(),
            order_columns: options
                .undecided
                .as_ref()
                .map(|u| u.columns.clone())
                .unwrap_or_default(),
        }
    } else if only_legacy_count == 0 && only_dbt_count == 0 {
        Outcome::Equal {
            rows: legacy.1.len(),
        }
    } else {
        Outcome::Differs {
            legacy_rows: legacy.1.len(),
            dbt_rows: dbt.1.len(),
            only_legacy,
            only_dbt,
            only_legacy_count,
            only_dbt_count,
            by_column: Some(column_report(columns, &lrows, &drows, &options.key)),
        }
    };
    Ok(Comparison {
        outcome,
        tolerance_applied: changed,
    })
}

/// Rows of `a` not matched in `b` (with multiplicity): up to [`SAMPLES`] of them and their count.
fn minus(a: &Bag, b: &Bag) -> (Vec<Row>, usize) {
    let mut out = Vec::new();
    let mut n = 0;
    for (k, c) in a {
        let extra = c.saturating_sub(*b.get(k).unwrap_or(&0));
        n += extra;
        for _ in 0..extra.min(SAMPLES.saturating_sub(out.len())) {
            out.push(k.clone());
        }
    }
    (out, n)
}

/// The per-column report over two sides already projected onto `columns` and normalised.
fn column_report(columns: &[String], l: &[Row], d: &[Row], key: &[String]) -> ColumnReport {
    let key_idx: Option<Vec<usize>> = (!key.is_empty())
        .then(|| {
            key.iter()
                .map(|k| columns.iter().position(|c| c.eq_ignore_ascii_case(k)))
                .collect()
        })
        .flatten();
    let key_not_used = match (&key_idx, key.is_empty()) {
        (_, true) => None,
        (None, false) => Some(format!(
            "the key ({}) is not among the compared columns",
            key.join(", ")
        )),
        (Some(idx), false) => unique_problem(idx, l, "legacy").or(unique_problem(idx, d, "dbt")),
    };
    match key_idx {
        Some(idx) if key_not_used.is_none() => by_key(columns, l, d, key, &idx),
        _ => ColumnReport {
            key_not_used,
            ..by_column(columns, l, d)
        },
    }
}

fn key_of(r: &Row, idx: &[usize]) -> Row {
    idx.iter().map(|i| r[*i].clone()).collect()
}

fn unique_problem(idx: &[usize], rows: &[Row], side: &str) -> Option<String> {
    let mut seen = BTreeSet::new();
    rows.iter()
        .any(|r| !seen.insert(key_of(r, idx)))
        .then(|| format!("the key is not unique on the {side} side"))
}

fn by_key(columns: &[String], l: &[Row], d: &[Row], key: &[String], idx: &[usize]) -> ColumnReport {
    let dmap: BTreeMap<Row, &Row> = d.iter().map(|r| (key_of(r, idx), r)).collect();
    let lkeys: BTreeSet<Row> = l.iter().map(|r| key_of(r, idx)).collect();
    let mut diffs: Vec<ColumnDiff> = columns
        .iter()
        .map(|c| ColumnDiff {
            column: c.clone(),
            pairs_differing: 0,
            pairs: vec![],
            only_legacy_count: 0,
            only_dbt_count: 0,
            only_legacy: vec![],
            only_dbt: vec![],
        })
        .collect();
    let mut keys_only_legacy = 0;
    let mut sorted: Vec<&Row> = l.iter().collect();
    sorted.sort();
    for lr in sorted {
        let k = key_of(lr, idx);
        let Some(dr) = dmap.get(&k) else {
            keys_only_legacy += 1;
            continue;
        };
        for (i, cd) in diffs.iter_mut().enumerate() {
            if lr[i] != dr[i] {
                cd.pairs_differing += 1;
                if cd.pairs.len() < SAMPLES {
                    cd.pairs.push((k.clone(), lr[i].clone(), dr[i].clone()));
                }
            }
        }
    }
    let keys_only_dbt = dmap.keys().filter(|k| !lkeys.contains(*k)).count();
    ColumnReport {
        basis: Basis::Key,
        key: key.to_vec(),
        key_not_used: None,
        keys_only_legacy,
        keys_only_dbt,
        columns: diffs
            .into_iter()
            .filter(|c| c.pairs_differing > 0)
            .collect(),
    }
}

fn by_column(columns: &[String], l: &[Row], d: &[Row]) -> ColumnReport {
    let mut out = Vec::new();
    for (i, c) in columns.iter().enumerate() {
        let bag = |rows: &[Row]| {
            let mut m: Bag = BTreeMap::new();
            for r in rows {
                *m.entry(vec![r[i].clone()]).or_default() += 1;
            }
            m
        };
        let (lb, db) = (bag(l), bag(d));
        let (ol, oln) = minus(&lb, &db);
        let (od, odn) = minus(&db, &lb);
        if oln + odn > 0 {
            out.push(ColumnDiff {
                column: c.clone(),
                pairs_differing: 0,
                pairs: vec![],
                only_legacy_count: oln,
                only_dbt_count: odn,
                only_legacy: ol.into_iter().map(|mut r| r.remove(0)).collect(),
                only_dbt: od.into_iter().map(|mut r| r.remove(0)).collect(),
            });
        }
    }
    ColumnReport {
        basis: Basis::Column,
        key: vec![],
        key_not_used: None,
        keys_only_legacy: 0,
        keys_only_dbt: 0,
        columns: out,
    }
}

/// The columns to compare and those left out: the legacy table's columns that the model also has,
/// without its clock columns and without database-assigned keys (`surrogates`, by name, in any
/// table: a fact's dimension key holds the same values).
pub fn columns_to_compare(
    legacy: &[String],
    dbt: &[String],
    clock: &[String],
    surrogates: &BTreeSet<String>,
) -> (Vec<String>, Vec<(String, String)>) {
    let mut keep = Vec::new();
    let mut out = Vec::new();
    for c in legacy {
        let l = c.to_lowercase();
        if !dbt.iter().any(|d| d.eq_ignore_ascii_case(c)) {
            out.push((c.clone(), "the model does not write it".into()));
        } else if clock.iter().any(|k| k.eq_ignore_ascii_case(c)) {
            out.push((c.clone(), "set from the clock: the run's time".into()));
        } else if surrogates.contains(&l) {
            out.push((
                c.clone(),
                "a key the database assigns (SERIAL); dbt's version id stands for it".into(),
            ));
        } else {
            keep.push(c.clone());
        }
    }
    (keep, out)
}

/// The comparer's control: did it find a difference planted in a model that compared equal?
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Control {
    pub ran: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found_the_planted_difference: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl Control {
    /// One dbt row removed from a model that compared equal with rows must come back as exactly
    /// one row on the legacy side only.
    pub fn plant(
        columns: &[String],
        legacy: (&[String], &[Row]),
        dbt: (&[String], &[Row]),
    ) -> Control {
        if dbt.1.is_empty() {
            return Control::not_run("the model has no rows to remove one from");
        }
        let found = matches!(
            compare(columns, legacy, (dbt.0, &dbt.1[1..])),
            Ok(Outcome::Differs {
                only_legacy_count: 1,
                only_dbt_count: 0,
                ..
            })
        );
        Control {
            ran: true,
            found_the_planted_difference: Some(found),
            why: None,
        }
    }

    pub fn not_run(why: &str) -> Control {
        Control {
            ran: false,
            found_the_planted_difference: None,
            why: Some(why.into()),
        }
    }

    /// `passed`, `FAILED: …` or `not run`.
    pub fn word(&self) -> &'static str {
        match self.found_the_planted_difference {
            Some(true) => "passed",
            Some(false) => "FAILED: the result is not trusted",
            None => "not run",
        }
    }
}
