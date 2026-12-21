//! The tables of one estate, built twice from the same source by the same approved plan: by the `trino` profile
//! and by the `native` one. For each table:
//!
//! 1. its definition: columns, order, types, NOT NULL, partitions;
//! 2. V1–V3 of EKOS RFC 0156: Trino on what Trino built, `ekos-lake` on what it built;
//! 3. the same crossed: each engine on the other's tables;
//! 4. every column, also those V1–V3 have no canonical form for, row by row in Trino;
//! 5. a planted change, which has to be found.

mod accepted;
mod marts;

use accepted::{Accepted, Kind};
use anyhow::{Context, Result, bail};
use clap::Parser;
use ekos_lakehouse_lake_client::NativeReader;
use ekos_lakehouse_trino::{Client, Connection, TrinoReader};
use ekos_migrate_validate::EngineReader;
use ekos_migrate_validate::dialect::{ColumnRule, Dialect, canon_expr};
use ekos_migrate_validate::tiers::{UnitPlan, run_v1, run_v2, run_v3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Parser)]
#[command(about = "Compare an estate's tables built by the trino and by the native profile")]
struct Args {
    /// The estate: where both builds are.
    estate: PathBuf,
    /// The differences that were looked at.
    #[arg(long, default_value = "tools/equivalence/accepted-differences.toml")]
    accepted: PathBuf,
    /// The report, as JSON.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Only these: `schema.table` or `mart name`, with `*`. May be given again.
    #[arg(long)]
    only: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Estate {
    trino_url: String,
    /// Trino's catalogs of the two builds.
    trino_catalog: String,
    native_catalog: String,
    /// `ekos-lake`, and its configuration for each of the two.
    ekos_lake: PathBuf,
    trino_lake: PathBuf,
    native_lake: PathBuf,
    /// The schemas to compare, with `*`.
    schemas: Vec<String>,
    /// The marts of both.
    marts: Option<Marts>,
    #[serde(default = "four")]
    parallel: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Marts {
    file: String,
    python: Vec<String>,
    /// Their schema in the file.
    file_schema: String,
    /// The trino profile's marts: their schemas in Trino, or DuckDB's file of them.
    #[serde(default)]
    schemas: Vec<String>,
    trino_file: Option<String>,
    /// Floating-point columns compared rounded to so many decimals: a sum of the same values in another
    /// order differs in its last bits. Without it they are not compared, and the mart is not equal.
    float_decimals: Option<u32>,
}

fn four() -> usize {
    4
}

type Columns = Vec<(String, String)>;
type Tables = BTreeMap<String, Columns>;

#[derive(Debug, Default, Serialize)]
struct Outcome {
    table: String,
    rows: u64,
    /// Nothing at all differs, or what is accepted.
    equal: bool,
    differences: Vec<String>,
    accepted: Vec<String>,
    /// Read by the row comparison alone: no canonical form.
    without_form: Vec<String>,
    control_fired: Option<bool>,
}

/// The canonical form of one of Trino's types.
fn rule(t: &str) -> Option<ColumnRule> {
    let zone = t.ends_with("with time zone");
    Some(match t.split('(').next().unwrap_or(t) {
        "varchar" => ColumnRule::Text,
        "boolean" => ColumnRule::Bool,
        "tinyint" | "smallint" | "integer" | "bigint" => ColumnRule::Int,
        "decimal" => ColumnRule::Decimal(
            t.rsplit(',')
                .next()?
                .trim_end_matches(')')
                .trim()
                .parse()
                .ok()?,
        ),
        "timestamp" if zone => ColumnRule::TimestampUtc,
        "timestamp" => ColumnRule::TimestampNaive,
        "date" => ColumnRule::Date,
        "time" if !zone => ColumnRule::Time,
        "uuid" => ColumnRule::Uuid,
        "varbinary" => ColumnRule::Bytes,
        _ => return None,
    })
}

fn q(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn relation(catalog: &str, table: &str) -> String {
    let (s, t) = table.split_once('.').unwrap_or(("", table));
    format!("{catalog}.{}.{}", q(s), q(t))
}

fn tables(trino: &TrinoReader, catalog: &str, schemas: &[String]) -> Result<Tables> {
    let rows = trino.read(&format!(
        "SELECT table_schema, table_name, column_name, data_type FROM {catalog}.information_schema.columns \
         WHERE table_schema <> 'information_schema' ORDER BY table_schema, table_name, ordinal_position"
    ))?;
    let mut out = Tables::new();
    for r in rows {
        let [s, t, c, y] = r.as_slice() else {
            bail!("information_schema.columns: {} cells", r.len())
        };
        if schemas.iter().any(|p| accepted::like(p, s)) {
            out.entry(format!("{s}.{t}"))
                .or_default()
                .push((c.clone(), y.clone()));
        }
    }
    Ok(out)
}

/// `SHOW CREATE TABLE` without where the table is. By the plain client: the reader takes queries only, and
/// this statement is made here.
fn definition(client: &Client, catalog: &str, table: &str) -> Result<Vec<String>> {
    let r = client.execute(&format!("SHOW CREATE TABLE {}", relation(catalog, table)))?;
    let text = r
        .rows
        .first()
        .and_then(|r| r.first())
        .and_then(|v| v.as_str());
    Ok(text
        .context("no definition")?
        .lines()
        .skip(1)
        .map(|l| l.trim().trim_end_matches(',').to_string())
        .filter(|l| !l.starts_with("location ="))
        .collect())
}

/// Both sides of a comparison by V1–V3 over `columns`.
fn unit(
    table: &str,
    rels: (String, String),
    d: (Dialect, Dialect),
    columns: &[(String, ColumnRule)],
) -> UnitPlan {
    let exprs =
        |d: Dialect| -> Vec<String> { columns.iter().map(|(c, r)| canon_expr(d, c, *r)).collect() };
    let (source_columns, target_columns) = (exprs(d.0), exprs(d.1));
    let key = |d: Dialect, e: &[String]| match d {
        Dialect::Registered(c) => c.join_text(e),
        _ => e.join(" || chr(31) || "),
    };
    UnitPlan {
        unit: table.into(),
        source_table: rels.0,
        target_table: rels.1,
        // The whole row is the key: every table has one then, also those that only grow.
        source_pk: key(d.0, &source_columns),
        target_pk: key(d.1, &target_columns),
        source_columns,
        target_columns,
        buckets: 64,
        digest_columns: false,
    }
}

fn tiers(
    u: &UnitPlan,
    names: &[String],
    a: &dyn EngineReader,
    b: &dyn EngineReader,
) -> Vec<String> {
    let said = |tier: &str, r: Result<ekos_migrate_validate::tiers::TierOutcome, _>| match r {
        Ok(o) => o
            .divergences
            .iter()
            .take(4)
            .map(|d| format!("{tier} {}: {}", d.locus, d.detail))
            .collect(),
        Err(e) => vec![format!("{tier} could not be read: {e}")],
    };
    let mut out: Vec<String> = said("V1", run_v1(u, a, b));
    out.extend(said("V2", run_v2(u, a, b, names)));
    out.extend(said("V3", run_v3(u, a, b)));
    out
}

struct Run<'a> {
    e: &'a Estate,
    trino: TrinoReader,
    client: Client,
    /// `ekos-lake` on what Trino built, and on what it built.
    on_trino: NativeReader,
    on_native: NativeReader,
    accepted: &'a Accepted,
}

impl Run<'_> {
    /// The rows one side has and the other has not, both ways, over expressions.
    fn rows_apart(&self, table: &str, exprs: &[String]) -> Result<(u64, u64)> {
        let l = exprs.join(", ");
        let (a, b) = (
            relation(&self.e.trino_catalog, table),
            relation(&self.e.native_catalog, table),
        );
        let r = self.trino.read(&format!(
            "SELECT (SELECT count(*) FROM (SELECT {l} FROM {a} EXCEPT ALL SELECT {l} FROM {b})), \
             (SELECT count(*) FROM (SELECT {l} FROM {b} EXCEPT ALL SELECT {l} FROM {a}))"
        ))?;
        let n = |i: usize| -> Result<u64> {
            Ok(r.first()
                .and_then(|r| r.get(i))
                .context("no count")?
                .parse()?)
        };
        Ok((n(0)?, n(1)?))
    }

    fn definitions(&self, table: &str, o: &mut Outcome) -> Result<()> {
        let a = definition(&self.client, &self.e.trino_catalog, table)?;
        let b = definition(&self.client, &self.e.native_catalog, table)?;
        if a == b {
            return Ok(());
        }
        let (sa, sb): (BTreeSet<_>, BTreeSet<_>) = (a.iter().collect(), b.iter().collect());
        let mut text: Vec<String> = sa.difference(&sb).map(|l| format!("trino: {l}")).collect();
        text.extend(sb.difference(&sa).map(|l| format!("native: {l}")));
        if text.is_empty() {
            text.push("the same columns in another order".into());
        }
        let text = format!("definition: {}", text.join("; "));
        match self.accepted.find(Kind::Definition, table, None) {
            Some(e) => {
                e.hit();
                o.accepted.push(text);
            }
            None => o.differences.push(text),
        }
        Ok(())
    }

    fn table(&self, table: &str, columns: &Columns, plant: bool) -> Result<Outcome> {
        let mut o = Outcome {
            table: table.into(),
            ..Outcome::default()
        };
        self.definitions(table, &mut o)?;

        // An accepted column is left out, if it does differ; whether it is NULL is compared.
        let (mut compared, mut exprs) = (Vec::new(), Vec::new());
        for (c, t) in columns {
            if let Some(e) = self.accepted.find(Kind::Values, table, Some(c)) {
                exprs.push(format!("{} IS NULL", q(c)));
                if self.rows_apart(table, &[q(c)])? != (0, 0) {
                    e.hit();
                    o.accepted.push(format!("values of {c}"));
                }
                continue;
            }
            exprs.push(q(c));
            match rule(t) {
                Some(r) => compared.push((c.clone(), r)),
                None => o.without_form.push(format!("{c} {t}")),
            }
        }
        let (a, b) = (&self.e.trino_catalog, &self.e.native_catalog);
        // In its own configuration each build is `iceberg`.
        let lake = relation("iceberg", table);
        let (ta, tb) = (relation(a, table), relation(b, table));
        o.rows = self.trino.read(&format!("SELECT count(*) FROM {tb}"))?[0][0].parse()?;
        let names: Vec<String> = compared.iter().map(|c| c.0.clone()).collect();
        let (td, nd) = (self.trino.dialect(), self.on_native.dialect());
        let mut found = Vec::new();
        if !compared.is_empty() {
            let own = unit(table, (ta, lake.clone()), (td, nd), &compared);
            found.extend(tiers(&own, &names, &self.trino, &self.on_native));
            let crossed = unit(table, (lake, tb), (nd, td), &compared);
            found.extend(
                tiers(&crossed, &names, &self.on_trino, &self.trino)
                    .into_iter()
                    .map(|d| format!("crossed {d}")),
            );
            if plant && found.is_empty() && o.rows > 0 {
                o.control_fired = Some(self.control(own)?);
            }
        }
        let (x, y) = self.rows_apart(table, &exprs)?;
        if (x, y) != (0, 0) {
            found.push(format!("rows: {x} only in trino's, {y} only in native's"));
        }
        if !found.is_empty() {
            match self.accepted.find(Kind::Rows, table, None) {
                Some(e) => {
                    e.hit();
                    o.accepted.append(&mut found);
                }
                None => o.differences.append(&mut found),
            }
        }
        o.equal = o.differences.is_empty() && o.control_fired != Some(false);
        Ok(o)
    }

    /// V3 again, with the last column of the first row changed in the query.
    fn control(&self, mut u: UnitPlan) -> Result<bool> {
        plant(&mut u, &self.on_native)?;
        Ok(!run_v3(&u, &self.trino, &self.on_native)?
            .divergences
            .is_empty())
    }
}

fn plant(u: &mut UnitPlan, target: &dyn EngineReader) -> Result<()> {
    let first = target.query(&format!(
        "SELECT min({}) FROM {}",
        u.target_pk, u.target_table
    ))?;
    let key = first
        .first()
        .and_then(|r| r.first())
        .cloned()
        .unwrap_or_default();
    if let Some(last) = u.target_columns.last_mut() {
        *last = format!(
            "(CASE WHEN {} = '{}' THEN {last} || 'x' ELSE {last} END)",
            u.target_pk,
            key.replace('\'', "''")
        );
    }
    Ok(())
}

/// The columns of a file's marts, with Trino's names of the types that have a canonical form.
fn file_tables(d: &marts::DuckDb, schema: &str) -> Result<Tables> {
    let rows = d.query(&format!(
        "SELECT table_name, column_name, lower(data_type) FROM information_schema.columns \
         WHERE table_schema = '{}' ORDER BY table_name, ordinal_position",
        schema.replace('\'', "''")
    ))?;
    let mut out = Tables::new();
    for r in rows {
        let [t, c, y] = r.as_slice() else {
            bail!("information_schema.columns: {} cells", r.len())
        };
        out.entry(format!("{schema}.{t}"))
            .or_default()
            .push((c.clone(), y.clone()));
    }
    Ok(out)
}

fn marts(m: &Marts, trino: &TrinoReader, catalog: &str) -> Result<Vec<Outcome>> {
    let duck = marts::DuckDb::open(&m.python, &m.file)?;
    let file = match &m.trino_file {
        Some(f) => Some(marts::DuckDb::open(&m.python, f)?),
        None => None,
    };
    let (reader, theirs): (&dyn EngineReader, Tables) = match &file {
        Some(d) => (d, file_tables(d, &m.file_schema)?),
        None => (trino, tables(trino, catalog, &m.schemas)?),
    };
    let mut ours = file_tables(&duck, &m.file_schema)?;
    if theirs.is_empty() && ours.is_empty() {
        bail!(
            "no marts in schema {} of either build: `[marts]` names the wrong one",
            m.file_schema
        );
    }
    let mut out = Vec::new();
    for (table, columns) in theirs {
        let name = table.split_once('.').map_or(table.as_str(), |x| x.1);
        let own = format!("{}.{name}", m.file_schema);
        let mut o = Outcome {
            table: format!("mart {name}"),
            ..Outcome::default()
        };
        let Some(have) = ours.remove(&own) else {
            o.differences.push("only the trino build has it".into());
            out.push(o);
            continue;
        };
        let names = |c: &Columns| c.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
        if names(&have) != names(&columns) {
            o.differences.push(format!(
                "definition: {:?} and {:?}",
                names(&columns),
                names(&have)
            ));
            out.push(o);
            continue;
        }
        let mut compared = Vec::new();
        for (c, t) in &columns {
            let float = matches!(t.as_str(), "double" | "real" | "float");
            match (rule(t), m.float_decimals) {
                (Some(r), _) => compared.push((c.clone(), r)),
                (None, Some(n)) if float => compared.push((c.clone(), ColumnRule::Decimal(n))),
                _ => o.without_form.push(format!("{c} {t}")),
            }
        }
        let rels = match &file {
            Some(_) => in_file(&table),
            None => relation(catalog, &table),
        };
        let mut u = unit(
            &table,
            (rels, in_file(&own)),
            (reader.dialect(), duck.dialect()),
            &compared,
        );
        let compared: Vec<String> = compared.into_iter().map(|c| c.0).collect();
        o.differences = tiers(&u, &compared, reader, &duck);
        o.rows = duck.scalar_u64(&format!("SELECT count(*) FROM {}", u.target_table))?;
        if o.differences.is_empty() && o.rows > 0 {
            plant(&mut u, &duck)?;
            o.control_fired = Some(!run_v3(&u, reader, &duck)?.divergences.is_empty());
        }
        // Nothing here compares a column that has no canonical form: say so, and do not call it equal.
        if !o.without_form.is_empty() {
            let text = format!("not compared: {}", o.without_form.join(", "));
            o.differences.push(text);
        }
        o.equal = o.differences.is_empty() && o.control_fired != Some(false);
        out.push(o);
    }
    for t in ours.into_keys() {
        out.push(Outcome {
            table: format!("mart {t}"),
            differences: vec!["only the native build has it".into()],
            ..Outcome::default()
        });
    }
    Ok(out)
}

/// `schema.table` in a file.
fn in_file(table: &str) -> String {
    let (s, t) = table.split_once('.').unwrap_or(("main", table));
    format!("{}.{}", q(s), q(t))
}

fn main() -> Result<()> {
    let args = Args::parse();
    let read = |p: &PathBuf| std::fs::read_to_string(p).with_context(|| p.display().to_string());
    let e: Estate = toml::from_str(&read(&args.estate)?)?;
    let connection = || Connection {
        base_url: e.trino_url.clone(),
        user: "equivalence".into(),
        catalog: None,
        schema: None,
    };
    let trino = TrinoReader::new(connection())?;
    let wanted = |t: &str| args.only.is_empty() || args.only.iter().any(|p| accepted::like(p, t));
    let mut a = tables(&trino, &e.trino_catalog, &e.schemas)?;
    let mut b = tables(&trino, &e.native_catalog, &e.schemas)?;
    a.retain(|t, _| wanted(t));
    b.retain(|t, _| wanted(t));
    let mut done: Vec<Outcome> = Vec::new();
    for (t, side) in a
        .keys()
        .filter(|t| !b.contains_key(*t))
        .map(|t| (t, "trino"))
        .chain(
            b.keys()
                .filter(|t| !a.contains_key(*t))
                .map(|t| (t, "native")),
        )
    {
        done.push(Outcome {
            table: t.clone(),
            differences: vec![format!("only {side}'s build has it")],
            ..Outcome::default()
        });
    }
    let both: Vec<(&String, &Columns)> = a.iter().filter(|(t, _)| b.contains_key(*t)).collect();
    let text = read(&args.accepted)?;
    let next = AtomicUsize::new(0);
    // Each worker has sessions of its own, and counts what it used of the accepted entries.
    let parts: Vec<Result<(Vec<Outcome>, Vec<usize>)>> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..e.parallel.max(1))
            .map(|_| {
                s.spawn(|| {
                    let accepted: Accepted = toml::from_str(&text)?;
                    let run = Run {
                        e: &e,
                        trino: TrinoReader::new(connection())?,
                        client: Client::new(connection())?,
                        on_trino: NativeReader::start(&e.ekos_lake, &e.trino_lake)?,
                        on_native: NativeReader::start(&e.ekos_lake, &e.native_lake)?,
                        accepted: &accepted,
                    };
                    let mut out = Vec::new();
                    while let Some((t, c)) = both.get(next.fetch_add(1, Ordering::Relaxed)) {
                        out.push(run.table(t, c, true).unwrap_or_else(|x| Outcome {
                            table: (*t).clone(),
                            differences: vec![format!("not compared: {x:#}")],
                            ..Outcome::default()
                        }));
                    }
                    Ok((out, accepted.entries.iter().map(|e| e.used.get()).collect()))
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().unwrap_or_else(|_| bail!("a worker panicked")))
            .collect()
    });
    let accepted: Accepted = toml::from_str(&text)?;
    for p in parts {
        let (mut o, used) = p?;
        done.append(&mut o);
        for (e, n) in accepted.entries.iter().zip(used) {
            e.used.set(e.used.get() + n);
        }
    }
    if let Some(m) = &e.marts {
        let mut m = marts(m, &trino, &e.trino_catalog)?;
        m.retain(|o| wanted(&o.table));
        done.append(&mut m);
    }
    done.sort_by(|a, b| a.table.cmp(&b.table));
    report(&args, &accepted, &done)
}

fn report(args: &Args, accepted: &Accepted, done: &[Outcome]) -> Result<()> {
    if let Some(p) = &args.out {
        std::fs::write(p, serde_json::to_string_pretty(done)?)?;
    }
    for o in done.iter().filter(|o| !o.equal) {
        println!("DIFFERENT {}", o.table);
        for d in &o.differences {
            println!("    {d}");
        }
        if o.control_fired == Some(false) {
            println!("    the planted change was not found");
        }
    }
    let equal = done.iter().filter(|o| o.equal).count();
    let count = |f: fn(&Outcome) -> bool| done.iter().filter(|o| f(o)).count();
    println!(
        "{} tables, {equal} equal, {} different; {} rows; the planted change was found in {} of {}; {} with a column \
         compared by Trino alone",
        done.len(),
        done.len() - equal,
        done.iter().map(|o| o.rows).sum::<u64>(),
        count(|o| o.control_fired == Some(true)),
        count(|o| o.control_fired.is_some()),
        count(|o| !o.without_form.is_empty()),
    );
    for e in accepted.entries.iter().filter(|e| e.used.get() > 0) {
        println!(
            "accepted in {} tables, {}: {:?} of {} {} ({})",
            e.used.get(),
            e.reviewer
                .as_ref()
                .map_or("WAITS FOR A REVIEWER".into(), |r| format!("agreed by {r}")),
            e.kind,
            e.table,
            e.column.as_deref().unwrap_or(""),
            e.reason
        );
    }
    // With `--only`, an entry may belong to the tables left out.
    let unused = if args.only.is_empty() {
        accepted.unused()
    } else {
        vec![]
    };
    for e in &unused {
        println!(
            "matches nothing: {:?} of {} {}",
            e.kind,
            e.table,
            e.column.as_deref().unwrap_or("")
        );
    }
    if done.is_empty() {
        bail!("no tables to compare");
    }
    if equal != done.len() || !unused.is_empty() {
        std::process::exit(1);
    }
    Ok(())
}
