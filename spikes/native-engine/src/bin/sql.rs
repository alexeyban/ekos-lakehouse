//! RFC 0308 P4.2: the generated SQL of a pipeline on DataFusion, against Trino on the same bronze.
//! sql kit | plan <pipeline> <out> | silver <pipeline> <out> | buckets <out>

use anyhow::{Context, Result, bail};
use datafusion::prelude::SessionContext;
use ekos_lakehouse_trino::{Client, Connection, TrinoReader};
use ekos_migrate_validate::dialect::{ColumnRule, bucket_checksum_query, canon_expr};
use ekos_migrate_validate::{Dialect, EngineReader};
use iceberg::spec::{PrimitiveType, Type};
use iceberg::{NamespaceIdent, TableIdent};
use native_engine_spike::canon::{DataFusionLiterals, Reader, dialect};
use native_engine_spike::catalogs::Rest;
use native_engine_spike::engine::{fold, materialise, session};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

struct Stmt {
    kind: &'static str,
    name: String,
    sql: String,
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            files(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "sql") {
            out.push(p);
        }
    }
    out.sort();
    Ok(())
}

/// `{{ … }}` of the generated models: config dropped, source/ref/var filled in.
fn render(text: &str, silver: &str, aliases: &HashMap<String, (String, String)>) -> Result<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("{{") {
        out += &rest[..i];
        let j = rest[i..].find("}}").context("unclosed jinja")? + i;
        let e = rest[i + 2..j].trim();
        let args: Vec<&str> = e.split(['\'', '"']).skip(1).step_by(2).collect();
        if e.starts_with("source(") {
            out += &format!("\"iceberg\".\"{}\".\"{}\"", args[0], args[1]);
        } else if e.starts_with("ref(") {
            let (schema, alias) = aliases
                .get(args[0])
                .with_context(|| format!("ref {}", args[0]))?;
            let ns = if schema == "gold" {
                format!("{silver}_gold")
            } else {
                silver.to_string()
            };
            out += &format!("\"iceberg\".\"{ns}\".\"{alias}\"");
        } else if e.starts_with("var(") {
            out += "spike-key";
        } else if !e.starts_with("config(") {
            bail!("unknown jinja: {e}");
        }
        rest = &rest[j + 2..];
    }
    Ok(out + rest)
}

fn aliases(pipe: &Path) -> Result<HashMap<String, (String, String)>> {
    let mut fs = vec![];
    files(&pipe.join("dbt/models"), &mut fs)?;
    let mut m = HashMap::new();
    for f in fs {
        let t = std::fs::read_to_string(&f)?;
        let arg = |k: &str| {
            t.split(&format!("{k}='"))
                .nth(1)
                .and_then(|r| r.split('\'').next())
                .map(String::from)
        };
        let stem = f
            .file_stem()
            .context("stem")?
            .to_string_lossy()
            .into_owned();
        m.insert(
            stem.clone(),
            (
                arg("schema").unwrap_or_default(),
                arg("alias").unwrap_or(stem),
            ),
        );
    }
    Ok(m)
}

fn statements(pipe: &Path, silver: &str) -> Result<Vec<Stmt>> {
    let al = aliases(pipe)?;
    let mut fs = vec![];
    files(&pipe.join("dbt/models"), &mut fs)?;
    files(&pipe.join("dbt/tests"), &mut fs)?;
    let mut out = vec![];
    for f in &fs {
        let stem = f
            .file_stem()
            .context("stem")?
            .to_string_lossy()
            .into_owned();
        let kind = if f.starts_with(pipe.join("dbt/tests")) {
            "gold test"
        } else if al[&stem].0 == "gold" {
            "gold"
        } else {
            "silver"
        };
        let name = al.get(&stem).map_or(stem.clone(), |a| a.1.clone());
        let text = std::fs::read_to_string(f)?;
        if text.contains("{%") {
            println!("skipped (a Jinja macro, the runner's business): {stem}");
            continue;
        }
        out.push(Stmt {
            kind,
            name,
            sql: render(&text, silver, &al)?,
        });
    }
    let mut fs = vec![];
    files(&pipe.join("bronze"), &mut fs)?;
    for f in fs {
        let t = std::fs::read_to_string(&f)?;
        let table = f
            .parent()
            .and_then(Path::file_name)
            .context("dir")?
            .to_string_lossy()
            .into_owned();
        let kind = match f.file_stem().and_then(|s| s.to_str()) {
            Some("current") => "bronze current",
            Some("watermark") => "bronze watermark",
            Some("load") => "bronze load",
            _ => continue,
        };
        let sql = if kind == "bronze load" {
            // The SELECT alone, reading bronze in place of the source: the expressions, not the driver.
            let sel = &t[t.find("SELECT\n").context("no SELECT")?..];
            let from = sel.rfind("\nFROM ").context("no FROM")?;
            let target = t
                .split("\"iceberg\".")
                .nth(1)
                .context("target")?
                .split([' ', '\n'])
                .next()
                .context("target")?;
            format!("{}\nFROM \"iceberg\".{target}", &sel[..from])
                .replace("{{run_id}}", "p42")
                .replace("{{lsn}}", "")
        } else {
            t
        };
        // Bronze's name is not always the folder's: Trino reads a name with `$` as a metadata table.
        let name = if kind == "bronze load" {
            sql.trim_end().rsplit('"').nth(1).unwrap_or(&table).into()
        } else {
            table
        };
        out.push(Stmt { kind, name, sql });
    }
    Ok(out)
}

fn class(e: &str) -> String {
    let l = e.lines().next().unwrap_or("");
    let cut = [
        "No field named",
        "Invalid function",
        "not found",
        "SQL error",
        "coerce",
    ];
    for c in cut {
        if let Some(i) = l.find(c) {
            return l[i..]
                .split([' ', '.'])
                .take(4)
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    l.chars().take(90).collect()
}

async fn plan(rest: &Rest, pipe: &Path) -> Result<()> {
    let st = statements(pipe, "p42_trino")?;
    for (mode, folded, adapted) in [
        ("as generated", false, false),
        ("folded", true, false),
        ("folded + functions", true, true),
    ] {
        let ctx = session(rest.catalog.clone(), adapted)?;
        let mut tally: BTreeMap<(&str, String), usize> = BTreeMap::new();
        for s in &st {
            let sql = if folded { fold(&s.sql)? } else { s.sql.clone() };
            let r = match ctx.sql(&sql).await {
                Ok(_) => "plans".to_string(),
                Err(e) => format!("FAILS {}", class(&e.to_string())),
            };
            *tally.entry((s.kind, r)).or_default() += 1;
        }
        println!("{mode}");
        for ((k, r), n) in tally {
            println!("  {k:<18}{n:>5}  {r}");
        }
    }
    Ok(())
}

fn connection() -> Connection {
    Connection {
        base_url: "http://127.0.0.1:58080".into(),
        user: "spike".into(),
        catalog: None,
        schema: None,
    }
}

fn trino() -> Result<TrinoReader> {
    Ok(TrinoReader::new(connection())?)
}

async fn on_trino<T: Send + 'static>(
    f: impl FnOnce(TrinoReader) -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(move || f(trino()?)).await?
}

async fn ensure_ns(rest: &Rest, ns: &str) -> Result<()> {
    let n = NamespaceIdent::new(ns.into());
    if !rest.catalog.namespace_exists(&n).await? {
        rest.catalog.create_namespace(&n, HashMap::new()).await?;
    }
    Ok(())
}

async fn build(rest: &Rest, ctx: &SessionContext, s: &Stmt, ns: &str) -> Result<u64> {
    let id = TableIdent::from_strs([ns, &s.name.to_lowercase()])?;
    materialise(rest, ctx.sql(&fold(&s.sql)?).await?, &id).await
}

/// Build silver and gold with both engines from one bronze, then have Trino compare them.
async fn silver(rest: &Rest, pipe: &Path, out: &Path) -> Result<()> {
    for n in [
        "p42_native",
        "p42_native_gold",
        "p42_trino",
        "p42_trino_gold",
        "p42_load",
    ] {
        ensure_ns(rest, n).await?;
    }
    let ctx = session(rest.catalog.clone(), true)?;
    let (a, b) = (
        statements(pipe, "p42_trino")?,
        statements(pipe, "p42_native")?,
    );
    let mut report = vec![];
    let only = std::env::var("SPIKE_KIND").ok();
    for (kind, t_ns, n_ns) in [
        ("silver", "p42_trino", "p42_native"),
        ("gold", "p42_trino_gold", "p42_native_gold"),
        ("bronze load", "", "p42_load"),
    ] {
        if only.as_ref().is_some_and(|o| o != kind) {
            continue;
        }
        let at = Instant::now();
        if kind != "bronze load" {
            let sqls: Vec<String> = a
                .iter()
                .filter(|s| s.kind == kind)
                .map(|s| {
                    format!(
                        "CREATE TABLE IF NOT EXISTS \"iceberg\".\"{t_ns}\".\"{}\" AS {}",
                        s.name, s.sql
                    )
                })
                .collect();
            on_trino(move |_| {
                let t = Client::new(connection())?;
                for q in &sqls {
                    t.execute(q)
                        .with_context(|| q.chars().take(160).collect::<String>())?;
                }
                Ok(())
            })
            .await?;
        }
        let trino_s = at.elapsed().as_secs_f64();
        let at = Instant::now();
        let (mut ok, mut rows, mut bad) = (vec![], 0, vec![]);
        for s in b.iter().filter(|s| s.kind == kind) {
            match build(rest, &ctx, s, n_ns).await {
                Ok(n) => {
                    rows += n;
                    ok.push(s);
                }
                Err(e) => bad.push(format!("{}: {e:#}", s.name)),
            }
        }
        println!(
            "{kind}: {} tables, {rows} rows; trino {trino_s:.1} s, native {:.1} s; {} failed",
            ok.len(),
            at.elapsed().as_secs_f64(),
            bad.len()
        );
        let (mut equal, mut differ) = (0, vec![]);
        for s in &ok {
            let name = s.name.to_lowercase();
            let (r_ns, n_id) = match kind {
                "bronze load" => (
                    s.sql
                        .rsplit("\"iceberg\".\"")
                        .next()
                        .context("ns")?
                        .split('"')
                        .next()
                        .context("ns")?
                        .to_lowercase(),
                    TableIdent::from_strs([n_ns, &name])?,
                ),
                _ => (t_ns.to_string(), TableIdent::from_strs([n_ns, &name])?),
            };
            let rt = rest
                .catalog
                .load_table(&TableIdent::from_strs([&r_ns, &name])?)
                .await
                .with_context(|| format!("reference {r_ns}.{name}"))?;
            let nt = rest.catalog.load_table(&n_id).await?;
            let cols = |t: &iceberg::table::Table| -> Vec<(String, String)> {
                t.metadata()
                    .current_schema()
                    .as_struct()
                    .fields()
                    .iter()
                    .map(|f| (f.name.clone(), f.field_type.to_string()))
                    .collect()
            };
            let (rc, nc) = (cols(&rt), cols(&nt));
            if rc != nc {
                let d: Vec<_> = rc.iter().zip(&nc).filter(|(a, b)| a != b).take(3).collect();
                differ.push(format!("{name}: types {d:?}"));
            }
            let skip = ["_ekos_loaded_at", "_ekos_op", "_ekos_run_id"];
            let list: Vec<String> = rc
                .iter()
                .filter(|c| kind != "bronze load" || !skip.contains(&c.0.as_str()))
                .map(|c| format!("\"{}\"", c.0))
                .collect();
            let l = list.join(", ");
            let (x, y) = (
                format!("SELECT {l} FROM iceberg.\"{r_ns}\".\"{name}\""),
                format!("SELECT {l} FROM iceberg.\"{n_ns}\".\"{name}\""),
            );
            let q = format!(
                "SELECT (SELECT count(*) FROM ({x} EXCEPT ALL {y})) + (SELECT count(*) FROM ({y} EXCEPT ALL {x}))"
            );
            let n = on_trino(move |t| Ok(t.scalar_u64(&q)?)).await;
            match n {
                Ok(0) => equal += 1,
                Ok(n) => differ.push(format!("{name}: {n} rows differ")),
                Err(e) => differ.push(format!("{name}: compare failed {e:#}")),
            }
        }
        println!(
            "  content equal (EXCEPT ALL both ways, by Trino): {equal} of {}",
            ok.len()
        );
        for d in differ.iter().chain(&bad).take(12) {
            println!("  {}", d.chars().take(300).collect::<String>());
        }
        report.push(serde_json::json!({"kind": kind, "equal": equal, "differ": differ, "failed": bad, "rows": rows}));
    }
    std::fs::write(
        out.join("silver.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    Ok(())
}

fn rule(t: &Type) -> Option<ColumnRule> {
    let Type::Primitive(p) = t else { return None };
    Some(match p {
        PrimitiveType::Boolean => ColumnRule::Bool,
        PrimitiveType::Int | PrimitiveType::Long => ColumnRule::Int,
        PrimitiveType::Decimal { scale, .. } => ColumnRule::Decimal(*scale),
        PrimitiveType::String => ColumnRule::Text,
        PrimitiveType::Timestamp => ColumnRule::TimestampNaive,
        PrimitiveType::Timestamptz => ColumnRule::TimestampUtc,
        PrimitiveType::Date => ColumnRule::Date,
        PrimitiveType::Binary => ColumnRule::Bytes,
        _ => return None,
    })
}

/// Tier V3's query (a checksum of every row, by bucket) on both engines over every bronze table.
async fn buckets(rest: &Rest, ns: &str) -> Result<()> {
    let ctx = session(rest.catalog.clone(), true)?;
    let ids = rest
        .catalog
        .list_tables(&NamespaceIdent::new(ns.into()))
        .await?;
    let (mut eq, mut tt, mut tn, mut left) = (0, 0.0, 0.0, 0);
    for id in &ids {
        let t = rest.catalog.load_table(id).await?;
        let s = t.metadata().current_schema().clone();
        let cols: Vec<(String, ColumnRule)> = s
            .as_struct()
            .fields()
            .iter()
            .filter_map(|f| Some((f.name.clone(), rule(&f.field_type)?)))
            .collect();
        left += s.as_struct().fields().len() - cols.len();
        let q = |d: Dialect| {
            let e: Vec<String> = cols.iter().map(|(c, r)| canon_expr(d, c, *r)).collect();
            bucket_checksum_query(
                d,
                &format!("iceberg.\"{ns}\".\"{}\"", id.name()),
                &e[0],
                &e,
                64,
            )
        };
        let (qt, qn) = (q(Dialect::Trino), q(dialect()));
        let at = Instant::now();
        let a = on_trino(move |t| Ok(t.query(&qt)?))
            .await
            .with_context(|| format!("trino {id}"))?;
        tt += at.elapsed().as_secs_f64();
        let at = Instant::now();
        let b = native_engine_spike::engine::text_rows(&ctx, &qn)
            .await
            .with_context(|| format!("datafusion {id}"))?;
        tn += at.elapsed().as_secs_f64();
        if a == b {
            eq += 1;
        } else {
            println!("  {}: {:?} / {:?}", id.name(), a.first(), b.first());
        }
    }
    println!(
        "row checksums by bucket: {eq} of {} tables equal; trino {tt:.1} s, datafusion {tn:.1} s; {left} columns without a rule",
        ids.len()
    );
    Ok(())
}

/// The generated dbt tests as dbt asks them (rows that break each rule), one statement a table.
fn test_queries(pipe: &Path, silver: &str) -> Result<Vec<(String, String, usize)>> {
    let al = aliases(pipe)?;
    let mut yml = vec![];
    for d in ["dbt/models", "dbt/models/silver/ADEMPIERE"] {
        for e in std::fs::read_dir(pipe.join(d))? {
            let p = e?.path();
            if p.extension().is_some_and(|x| x == "yml") {
                yml.push(serde_yaml::from_str::<serde_yaml::Value>(
                    &std::fs::read_to_string(p)?,
                )?);
            }
        }
    }
    let q = |c: &str| format!("\"{}\"", c.trim_matches('"'));
    let mut out = vec![];
    let empty = vec![];
    for doc in &yml {
        let mut rels: Vec<(String, &serde_yaml::Value)> = vec![];
        for m in doc["models"].as_sequence().unwrap_or(&empty) {
            let alias = &al[m["name"].as_str().context("name")?].1;
            rels.push((format!("\"iceberg\".\"{silver}\".\"{alias}\""), m));
        }
        for s in doc["sources"].as_sequence().unwrap_or(&empty) {
            for t in s["tables"].as_sequence().unwrap_or(&empty) {
                let name = t["identifier"]
                    .as_str()
                    .or(t["name"].as_str())
                    .context("name")?;
                rels.push((
                    format!(
                        "\"iceberg\".\"{}\".\"{name}\"",
                        s["schema"].as_str().context("schema")?
                    ),
                    t,
                ));
            }
        }
        for (rel, m) in rels {
            let (mut parts, mut nulls) = (vec![], vec![]);
            let mut add = |t: &serde_yaml::Value, col: Option<&str>| -> Result<()> {
                let (kind, a) = match t {
                    serde_yaml::Value::String(s) => (s.as_str(), &serde_yaml::Value::Null),
                    t => {
                        let (k, v) = t
                            .as_mapping()
                            .and_then(|m| m.iter().next())
                            .context("test")?;
                        (k.as_str().context("test name")?, &v["arguments"])
                    }
                };
                let c = col.map(q).unwrap_or_default();
                let n = format!("'{kind} {}'", col.unwrap_or("").replace('\'', ""));
                let strs = |v: &serde_yaml::Value| -> Vec<String> {
                    v.as_sequence()
                        .into_iter()
                        .flatten()
                        .map(|x| match x {
                            serde_yaml::Value::String(s) => s.clone(),
                            x => serde_yaml::to_string(x).unwrap_or_default().trim().into(),
                        })
                        .collect()
                };
                parts.push(match kind {
                    "not_null" => {
                        nulls.push(c);
                        return Ok(());
                    }
                    "unique" => format!("SELECT {n} AS t, count(*) AS n FROM (SELECT {c} FROM {rel} WHERE {c} IS NOT NULL GROUP BY {c} HAVING count(*) > 1) AS x"),
                    "ekos_unique_combination" => {
                        let l = strs(&a["columns"]).join(", ");
                        format!("SELECT {n} AS t, count(*) AS n FROM (SELECT {l} FROM {rel} GROUP BY {l} HAVING count(*) > 1) AS x")
                    }
                    "accepted_values" => {
                        let quoted = a["quote"].as_bool().unwrap_or(true);
                        let l: Vec<String> = strs(&a["values"]).iter().map(|v| if quoted { format!("'{}'", v.replace('\'', "''")) } else { v.clone() }).collect();
                        format!("SELECT {n} AS t, count(*) AS n FROM (SELECT {c} FROM {rel} GROUP BY {c}) AS x WHERE {c} NOT IN ({})", l.join(", "))
                    }
                    "relationships" => {
                        let to = a["to"].as_str().context("to")?.split('\'').nth(1).context("ref")?;
                        let f = q(a["field"].as_str().context("field")?);
                        format!("SELECT {n} AS t, count(*) AS n FROM {rel} AS x LEFT JOIN \"iceberg\".\"{silver}\".\"{}\" AS p ON x.{c} = p.{f} WHERE x.{c} IS NOT NULL AND p.{f} IS NULL", al[to].1)
                    }
                    o => bail!("test {o}"),
                });
                Ok(())
            };
            for t in m["data_tests"].as_sequence().unwrap_or(&empty) {
                add(t, None)?;
            }
            for c in m["columns"].as_sequence().unwrap_or(&empty) {
                for t in c["data_tests"].as_sequence().unwrap_or(&empty) {
                    add(t, c["name"].as_str())?;
                }
            }
            let n = parts.len() + nulls.len();
            if !nulls.is_empty() {
                let l: Vec<String> = nulls
                    .iter()
                    .map(|c| format!("count(*) - count({c})"))
                    .collect();
                parts.push(format!(
                    "SELECT 'not_null' AS t, {} AS n FROM {rel}",
                    l.join(" + ")
                ));
            }
            // A few at a time: forty unions at once is more than Trino's stage limit.
            for p in parts.chunks(8) {
                out.push((
                    rel.clone(),
                    format!(
                        "SELECT t, n FROM ({}) AS u ORDER BY t, n",
                        p.join(" UNION ALL ")
                    ),
                    0,
                ));
            }
            out.last_mut().map(|l| l.2 = n);
        }
    }
    Ok(out)
}

async fn tests(rest: &Rest, pipe: &Path) -> Result<()> {
    let ctx = session(rest.catalog.clone(), true)?;
    let (a, b) = (
        test_queries(pipe, "p42_trino")?,
        test_queries(pipe, "p42_native")?,
    );
    let total: usize = a.iter().map(|x| x.2).sum();
    let at = Instant::now();
    let qs: Vec<String> = a.iter().map(|x| x.1.clone()).collect();
    let ra = on_trino(move |t| {
        qs.iter()
            .map(|q| {
                t.query(q)
                    .with_context(|| q.chars().take(300).collect::<String>())
            })
            .collect::<Result<Vec<_>>>()
    })
    .await?;
    let ta = at.elapsed().as_secs_f64();
    let at = Instant::now();
    let (mut same, mut failing, mut rows) = (0, 0, 0u64);
    for ((rel, q, _), want) in b.iter().zip(&ra) {
        let got = native_engine_spike::engine::text_rows(&ctx, &fold(q)?)
            .await
            .with_context(|| rel.clone())?;
        same += usize::from(got == *want);
        if got != *want {
            println!("  {rel}: {want:?} / {got:?}");
        }
        for r in &got {
            let n: u64 = r[1].parse()?;
            failing += usize::from(n > 0);
            rows += n;
        }
    }
    println!(
        "{total} tests in {} statements: {same} with equal answers; {failing} rules broken by {rows} rows; trino {ta:.1} s, datafusion {:.1} s",
        b.len(),
        at.elapsed().as_secs_f64()
    );
    Ok(())
}

/// One expression per topic of the plan's list of expected differences, as text, on both engines.
async fn probes(rest: &Rest) -> Result<()> {
    let ctx = session(rest.catalog.clone(), true)?;
    let v = "(VALUES (1, 'b'), (2, NULL), (3, 'a'), (3, 'B')) AS t(n, s)";
    let list: Vec<(&str, String)> = vec![
        ("integer division", "7 / 2".into()),
        ("negative integer division", "-7 / 2".into()),
        ("negative remainder", "-7 % 3".into()),
        ("decimal division", "CAST(10 AS decimal(10,2)) / CAST(3 AS decimal(10,2))".into()),
        ("decimal product", "CAST('1.25' AS decimal(10,2)) * CAST('1.25' AS decimal(10,2))".into()),
        ("decimal literal arithmetic", "0.1 + 0.2".into()),
        ("cast decimal down, half", "CAST(CAST('2.345' AS decimal(10,3)) AS decimal(10,2))".into()),
        ("cast decimal down, negative half", "CAST(CAST('-2.345' AS decimal(10,3)) AS decimal(10,2))".into()),
        ("cast decimal to integer", "CAST(CAST('2.5' AS decimal(10,1)) AS bigint)".into()),
        ("cast double to integer", "CAST(CAST('2.5' AS double) AS bigint)".into()),
        ("round half", "round(CAST('2.5' AS double))".into()),
        ("round decimal", "round(CAST('2.345' AS decimal(10,3)), 2)".into()),
        ("sum of decimals", format!("(SELECT sum(CAST(n AS decimal(12,2))) FROM {v})")),
        ("avg of decimals", format!("(SELECT avg(CAST(n AS decimal(12,2))) FROM {v})")),
        ("avg of integers", format!("(SELECT avg(n) FROM {v})")),
        ("timestamp as text", "CAST(CAST('2024-01-02 03:04:05.120000' AS timestamp(6)) AS varchar)".into()),
        ("midnight as text", "CAST(CAST('2024-01-02 00:00:00' AS timestamp(6)) AS varchar)".into()),
        ("timestamptz as text", "CAST(CAST('2024-01-02 03:04:05.120000 UTC' AS timestamp(6) with time zone) AS varchar)".into()),
        ("date_trunc month", "CAST(date_trunc('month', CAST('2024-02-15 03:04:05' AS timestamp(6))) AS varchar)".into()),
        ("double as text", "CAST(CAST('1234567.5' AS double) AS varchar)".into()),
        ("large double as text", "CAST(CAST('1e20' AS double) AS varchar)".into()),
        ("boolean as text", "CAST(true AS varchar)".into()),
        ("concat with null", "concat('a', CAST(NULL AS varchar))".into()),
        ("|| with null", "'a' || CAST(NULL AS varchar)".into()),
        ("rpad shorter", "rpad('abc', 2, ' ') || '|'".into()),
        ("length of non-ascii", "length('żółć')".into()),
        ("substr from 0", "substr('abc', 0, 2)".into()),
        ("text = number", "'1' = 1".into()),
        ("case-sensitive =", "'a' = 'A'".into()),
        ("trailing space =", "'a ' = 'a'".into()),
        ("cast text with spaces to integer", "CAST(' 12 ' AS bigint)".into()),
        ("bad cast", "CAST('x' AS bigint)".into()),
        ("divide by zero", "1 / 0".into()),
        ("integer overflow", "CAST(9223372036854775807 AS bigint) + 1".into()),
        ("first by s", format!("(SELECT n FROM {v} ORDER BY s LIMIT 1)")),
        ("first by s desc", format!("(SELECT n FROM {v} ORDER BY s DESC LIMIT 1)")),
        ("last by s desc", format!("(SELECT n FROM (SELECT n, row_number() OVER (ORDER BY s DESC) AS r FROM {v}) WHERE r = 4)")),
        ("running sum with ties", format!("(SELECT max(x) FROM (SELECT n, sum(n) OVER (ORDER BY n) AS x FROM {v}) WHERE n = 3)")),
        ("sum of nothing", format!("(SELECT sum(n) FROM {v} WHERE n > 9)")),
        ("count distinct", format!("(SELECT count(DISTINCT s) FROM {v})")),
        ("greatest with null", "greatest(1, NULL, 3)".into()),
        ("like escape", "'a_b' LIKE 'a\\_b'".replace("\\\\", "\\")),
        ("regexp_replace all", "regexp_replace('a1b2', '[0-9]', '')".into()),
        ("split_part", "split_part('a,b', ',', 2)".into()),
        ("date difference", "date_diff('day', DATE '2024-01-01', DATE '2024-03-01')".into()),
        ("interval", "CAST(CAST('2024-01-31 00:00:00' AS timestamp(6)) + INTERVAL '1' MONTH AS varchar)".into()),
        ("year()", "year(DATE '2024-01-01')".into()),
        ("extract", "extract(year FROM DATE '2024-01-01')".into()),
        ("date_format", "date_format(DATE '2024-01-02', '%Y-%m')".into()),
        ("coalesce + nullif", "coalesce(nullif('', ''), 'x')".into()),
        ("try_cast", "try_cast('x' AS bigint)".into()),
        ("if()", "if(1 = 1, 'a', 'b')".into()),
        ("try()", "try(1 / 0)".into()),
    ];
    let (mut same, mut n) = (0, 0);
    for (what, e) in list {
        n += 1;
        let q = format!("SELECT CAST({e} AS varchar)");
        let qt = q.clone();
        let flat = |r: Result<Vec<Vec<String>>>| match r {
            Ok(v) => v
                .first()
                .and_then(|r| r.first())
                .cloned()
                .unwrap_or_default(),
            Err(e) => format!(
                "ERROR {}",
                format!("{e:#}")
                    .chars()
                    .take(90)
                    .collect::<String>()
                    .replace('\n', " ")
            ),
        };
        let a = flat(on_trino(move |t| Ok(t.query(&qt)?)).await);
        let b = flat(native_engine_spike::engine::text_rows(&ctx, &q).await);
        let eq = a == b || (a.starts_with("ERROR") && b.starts_with("ERROR"));
        same += usize::from(eq);
        if !eq {
            println!("  {what:<34} trino {a:<34} datafusion {b}");
        }
    }
    println!("{same} of {n} probes agree");
    // The watermark a load starts from is read back as text: the form matters.
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let rest = Rest::open().await?;
    match a[1].as_str() {
        "kit" => {
            let r = Reader {
                ctx: session(rest.catalog.clone(), true)?,
                rt: tokio::runtime::Handle::current(),
            };
            let rep = tokio::task::spawn_blocking(move || {
                ekos_migrate_validate::conformance::run(&r, &DataFusionLiterals)
            })
            .await?;
            println!(
                "{}\npassed: {}",
                serde_json::to_string_pretty(&rep)?,
                rep.passed()
            );
            Ok(())
        }
        "plan" => plan(&rest, Path::new(&a[2])).await,
        "silver" => silver(&rest, Path::new(&a[2]), Path::new(&a[3])).await,
        "tests" => tests(&rest, Path::new(&a[2])).await,
        "probes" => probes(&rest).await,
        "buckets" => buckets(&rest, &a[2]).await,
        o => bail!("unknown command {o}"),
    }
}
