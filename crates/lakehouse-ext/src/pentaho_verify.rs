//! `lakehouse pentaho verify | gen-inputs | plan-verify` (EKOS RFC 0282): a Pentaho package's
//! translation against what Kettle itself wrote, run in the Docker sandbox
//! (`scripts/pentaho-sandbox/run.py`).
//!
//! The package is translated as `corpus-eval` translates it: against one synthetic lakehouse
//! source per engine its transformations read (`pentaho_dbt::source_reads`), so no deployed plan
//! is needed. Every source table is landed from the runner's own dump of the sandbox database, taken
//! before any transformation ran, so both sides read the same rows by construction.

use crate::pentaho_cmd::{packages, read_dir};
use crate::plan_cmd::sha256;
use crate::settings::Settings;
use crate::verify_run::{self as vr, Node, NodeLayer, Target, config_value, q};
use ekos::extension::CommandContext;
use ekos_lakehouse_etl_expr::{Expr, Func, Lit};
use ekos_lakehouse_etl_rel::{FileFormat, FileSource, Ir, Op, SourceQuery};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A package translated for verification.
pub struct Prepared {
    pub translation: ekos_lakehouse_pentaho_dbt::Translation,
    /// Every table of every synthetic source.
    pub union: ekos_lakehouse_bronze::plan::Plan,
    /// The IR of each transformation, for the generator.
    pub irs: Vec<Ir>,
    /// Each file a step reads, named as the translation's report names its `pentaho_files` table.
    pub files: Vec<FileSource>,
    /// For each of `files`, the name the IR gives it (the generator's `file.<name>` source): two
    /// steps reading files with one base name share it, the report tells them apart.
    pub ir_names: Vec<String>,
    /// The tables the package writes, `(schema, table)` lower case: never a source to load.
    pub written: BTreeSet<(String, String)>,
}

/// Types and columns from a sandbox catalog onto the tables the package reads: a table matched by
/// `schema.table`, else by its name alone when one catalog table has it (MySQL's schema is the
/// connection's database). A column the IR typed as text takes the catalog's type; a column the
/// IR does not name (a `SELECT *` source) is added.
fn apply_catalog(
    reads: &mut ekos_lakehouse_etl_dbt::synth::Sources,
    cat: &BTreeMap<String, Vec<(String, String)>>,
) {
    use ekos_lakehouse_etl_expr::KType;
    for r in reads.read.values_mut() {
        for ((schema, table), cols) in r.read.iter_mut() {
            let exact = cat.get(&format!("{schema}.{table}"));
            let by_name: Vec<&Vec<(String, String)>> = cat
                .iter()
                .filter(|(k, _)| k.rsplit('.').next() == Some(table.as_str()))
                .map(|(_, v)| v)
                .collect();
            let Some(found) = exact.or(if by_name.len() == 1 {
                Some(by_name[0])
            } else {
                None
            }) else {
                continue;
            };
            for (c, t) in found {
                let ty = ktype_of_pg(t);
                match cols.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(c)) {
                    Some(slot) if matches!(slot.1, KType::String | KType::Unknown) => slot.1 = ty,
                    Some(_) => {}
                    None => cols.push((c.to_lowercase(), ty)),
                }
            }
        }
    }
}

/// Reads and translates a package on a thread with room for the translator's recursion.
pub fn prepare(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    name: &str,
    probes: &[ekos_lakehouse_pentaho_dbt::Probe],
) -> anyhow::Result<(PathBuf, Prepared)> {
    prepare_with(settings, ctx, name, probes, None)
}

/// [`prepare`] with the sandbox's catalog of the run's source tables (`out/sources/r1/catalog.json`,
/// EKOS RFC 0288): the translation reads each source column with the type the legacy database
/// gave it, and a `SELECT *` source with every column it has.
pub fn prepare_with(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    name: &str,
    probes: &[ekos_lakehouse_pentaho_dbt::Probe],
    catalog: Option<&BTreeMap<String, Vec<(String, String)>>>,
) -> anyhow::Result<(PathBuf, Prepared)> {
    let pkgs = packages(settings, ctx);
    let Some(dir) = pkgs.iter().find(|p| p.name == name) else {
        anyhow::bail!(
            "no Pentaho package `{name}` (have: {})",
            pkgs.iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    let package = read_dir(&dir.path, &ctx.config.redaction_config());
    let s = ekos_lakehouse_pentaho_dbt::Settings {
        package: name.to_string(),
        empty_string_is_null: settings.pentaho_empty_string_is_null.unwrap_or(true),
        probes: probes.to_vec(),
        ..Default::default()
    };
    let prepared = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(scope, || {
                let mut reads = ekos_lakehouse_pentaho_dbt::source_reads(&package, &s);
                if let Some(cat) = catalog {
                    apply_catalog(&mut reads, cat);
                }
                let written = reads.written.clone();
                let synth = reads.plans();
                let s = ekos_lakehouse_pentaho_dbt::Settings {
                    sources: synth.extras.clone(),
                    ..s.clone()
                };
                let translation = ekos_lakehouse_pentaho_dbt::translate(&package, &synth.own, &s);
                let irs: Vec<Ir> = ekos_lakehouse_pentaho_dbt::build_irs(&package, &synth.own, &s)
                    .into_iter()
                    .map(|(_, ir)| ir)
                    .collect();
                // (transformation, step) → the file source its node reads.
                let by_step: BTreeMap<(String, String), FileSource> = irs
                    .iter()
                    .flat_map(|ir| {
                        ir.nodes.iter().filter_map(move |n| match &n.op {
                            Op::Source {
                                query: SourceQuery::File(f),
                            } => Some(((ir.transformation.clone(), n.step.clone()), f.clone())),
                            _ => None,
                        })
                    })
                    .collect();
                let mut files = Vec::new();
                let mut ir_names = Vec::new();
                let mut seen = BTreeSet::new();
                // A table two steps read under one name is landed once.
                for r in translation
                    .report
                    .files
                    .iter()
                    .filter(|r| seen.insert(r.name.clone()))
                {
                    let found = by_step.iter().find(|((t, st), _)| {
                        st == &r.step
                            && (t == &r.transformation || r.transformation.ends_with(t.as_str()))
                    });
                    if let Some((_, f)) = found {
                        ir_names.push(f.name.clone());
                        files.push(FileSource {
                            name: r.name.clone(),
                            ..f.clone()
                        });
                    }
                }
                Prepared {
                    translation,
                    union: synth.union,
                    irs,
                    files,
                    ir_names,
                    written,
                }
            })
            .map(|h| h.join())
    })
    .map_err(|e| anyhow::anyhow!("cannot start the translation: {e}"))?
    .map_err(|_| anyhow::anyhow!("the translation failed"))?;
    Ok((dir.path.clone(), prepared))
}

/// `{% snapshot NAME %}` in a snapshot file.
fn snapshot_name(sql: &str) -> Option<String> {
    let at = sql.find("{% snapshot ")? + "{% snapshot ".len();
    let rest = &sql[at..];
    Some(rest[..rest.find(" %}")?].trim().to_string())
}

/// The harness's nodes from the translation's files (a Pentaho dimension's stage and snapshot are
/// files, not report models), its targets from the report's gold models, and the surrogate keys:
/// a gold column that is dbt's version id (`dbt_scd_id AS "sk_…"`), assigned by Kettle as a
/// sequence and by dbt as a hash.
pub fn pentaho_nodes(
    t: &ekos_lakehouse_pentaho_dbt::Translation,
) -> (Vec<Node>, Vec<Target>, BTreeSet<String>) {
    let mut nodes = Vec::new();
    for (path, sql) in &t.files {
        if !path.ends_with(".sql") || !(path.contains("models/") || path.contains("snapshots/")) {
            continue;
        }
        let enabled = !sql.contains("{{ config(enabled=false) }}");
        if let Some(name) = snapshot_name(sql) {
            nodes.push(Node {
                layer: NodeLayer::Snapshot,
                location: (
                    config_value(sql, "target_schema").unwrap_or("snapshots_pentaho".into()),
                    name.clone(),
                ),
                name,
                sql: sql.clone(),
                enabled,
                materialization: "snapshot".into(),
            });
            continue;
        }
        let Some(name) = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        let schema = config_value(sql, "schema").unwrap_or("silver_pentaho".into());
        nodes.push(Node {
            layer: if schema.starts_with("gold") {
                NodeLayer::Gold
            } else {
                NodeLayer::Silver
            },
            location: (schema, config_value(sql, "alias").unwrap_or(name.clone())),
            name,
            sql: sql.clone(),
            enabled,
            materialization: config_value(sql, "materialized").unwrap_or("table".into()),
        });
    }
    let by_name: BTreeMap<&str, &Node> = nodes.iter().map(|n| (n.name.as_str(), n)).collect();
    let mut surrogates = BTreeSet::new();
    let targets = t
        .report
        .models
        .iter()
        .filter(|m| m.layer == ekos_lakehouse_pentaho_dbt::Layer::Gold && m.target.is_some())
        .map(|m| {
            let node = by_name.get(m.name.as_str());
            let sql = node.map(|n| n.sql.clone()).unwrap_or_default();
            // Two transformations writing one table share a model name; the file is what is
            // built, so a target whose file is disabled is not compared.
            let file_enabled = node.is_some_and(|n| n.enabled);
            if let Some(i) = sql.find("dbt_scd_id AS \"") {
                let rest = &sql[i + "dbt_scd_id AS \"".len()..];
                if let Some(j) = rest.find('"') {
                    surrogates.insert(rest[..j].to_lowercase());
                }
            }
            Target {
                model: m.name.clone(),
                table: m.target.clone().unwrap_or_default(),
                enabled: m.enabled && file_enabled,
                disabled: if m.enabled && !file_enabled {
                    "its model's file is disabled (another transformation writes the same table)"
                        .to_string()
                } else {
                    m.gaps.first().cloned().unwrap_or_default()
                },
                jobs: vec![m.transformation.clone()],
                // EKOS RFC 0286: a random column is left out, as a clock column is.
                clock: random_columns(t, m),
                sql,
                arrival: m.arrival.clone(),
            }
        })
        .collect();
    (nodes, targets, surrogates)
}

/// The columns a model's steps fill with random values (`kettle-rel`'s note).
fn random_columns(
    t: &ekos_lakehouse_pentaho_dbt::Translation,
    m: &ekos_lakehouse_pentaho_dbt::ModelReport,
) -> Vec<String> {
    let mut out = Vec::new();
    for st in t
        .report
        .steps
        .iter()
        .filter(|st| st.transformation == m.transformation && st.models.contains(&m.name))
    {
        for n in &st.notes {
            if let Some(rest) = n.strip_prefix(ekos_lakehouse_kettle_rel::RANDOM_NOTE)
                && let Some(col) = rest.strip_prefix('`').and_then(|r| r.split('`').next())
            {
                out.push(col.to_string());
            }
        }
    }
    out
}

/// A field's date mask, when its value is parsed from text with one (`parse_datetime(x, 'mask')`).
pub fn date_mask(e: &Expr) -> Option<String> {
    match e {
        Expr::Call { func, args } => {
            if *func == Func::ParseDatetime
                && let Some(Expr::Lit { value: Lit::Str(m) }) = args.get(1)
            {
                return Some(m.clone());
            }
            args.iter().find_map(date_mask)
        }
        Expr::Cast { arg, .. } | Expr::Unary { arg, .. } | Expr::IsNull { arg, .. } => {
            date_mask(arg)
        }
        Expr::Binary { left, right, .. } => date_mask(left).or_else(|| date_mask(right)),
        Expr::Case { when, otherwise } => when
            .iter()
            .find_map(|(a, b)| date_mask(a).or_else(|| date_mask(b)))
            .or_else(|| otherwise.as_deref().and_then(date_mask)),
        _ => None,
    }
}

/// `(position, length)` of a fixed-width field (`source` = `position:length`).
fn fixed_slot(source: &str) -> Option<(usize, usize)> {
    let (p, l) = source.split_once(':')?;
    Some((p.parse().ok()?, l.parse().ok()?))
}

fn is_fixed(f: &FileSource) -> bool {
    f.options.get("file_type").map(String::as_str) == Some("Fixed")
}

/// The fields a file holds as text, in order (not the landing's own columns).
fn text_fields(f: &FileSource) -> Vec<&ekos_lakehouse_etl_rel::FileField> {
    f.fields
        .iter()
        .filter(|x| {
            !matches!(&x.expr, Expr::Col { name } if name == ekos_lakehouse_etl_rel::LANDED_FILE || name == ekos_lakehouse_etl_rel::LANDED_LINE)
        })
        .collect()
}

fn option<'a>(f: &'a FileSource, k: &str, default: &'a str) -> &'a str {
    f.options.get(k).map(String::as_str).unwrap_or(default)
}

/// Splits one delimited line as Kettle's text input does: a field may be enclosed, and an
/// enclosure doubled inside one is the character itself.
fn split_delimited(line: &str, sep: &str, enc: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    loop {
        if !enc.is_empty()
            && let Some(inner) = rest.strip_prefix(enc)
        {
            let mut value = String::new();
            let mut r = inner;
            loop {
                match r.find(enc) {
                    Some(i) if r[i + enc.len()..].starts_with(enc) => {
                        value.push_str(&r[..i + enc.len()]);
                        r = &r[i + 2 * enc.len()..];
                    }
                    Some(i) => {
                        value.push_str(&r[..i]);
                        r = &r[i + enc.len()..];
                        break;
                    }
                    None => {
                        value.push_str(r);
                        r = "";
                        break;
                    }
                }
            }
            out.push(value);
            match r.find(sep) {
                Some(i) => rest = &r[i + sep.len()..],
                None => return out,
            }
            continue;
        }
        match rest.find(sep) {
            Some(i) => {
                out.push(rest[..i].to_string());
                rest = &rest[i + sep.len()..];
            }
            None => {
                out.push(rest.to_string());
                return out;
            }
        }
    }
}

/// A file's records as the landing reads them: each text field, in order. `Err` for a layout
/// this reader does not handle (it is then not landed, by name).
pub fn read_records(f: &FileSource, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    if f.format != FileFormat::Delimited {
        return Err(format!(
            "a {:?} file is not landed by the verifier yet",
            f.format
        ));
    }
    let text = match option(f, "encoding", "UTF-8").to_ascii_uppercase().as_str() {
        "ISO-8859-1" | "ISO-8859-15" | "LATIN1" | "WINDOWS-1252" | "CP1252" => {
            bytes.iter().map(|b| *b as char).collect()
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let header: usize = option(f, "header_lines", "0").parse().unwrap_or(0);
    let fields = text_fields(f);
    let mut out = Vec::new();
    for line in text.lines().skip(header) {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let values = if is_fixed(f) {
            fields
                .iter()
                .map(|x| {
                    let (p, l) = fixed_slot(&x.source).unwrap_or((0, 0));
                    line.chars().skip(p).take(l).collect()
                })
                .collect()
        } else {
            split_delimited(
                line,
                option(f, "separator", ";"),
                option(f, "enclosure", ""),
            )
        };
        out.push(values);
    }
    Ok(out)
}

/// Writes generated rows (one value per text field, in order) as `f` lays a file out: the inverse
/// of [`read_records`]. A date is written with its field's mask.
pub fn write_records(f: &FileSource, rows: &[Vec<Option<String>>]) -> Result<Vec<u8>, String> {
    if f.format != FileFormat::Delimited {
        return Err(format!("a {:?} file is not written yet", f.format));
    }
    let fields = text_fields(f);
    let sep = option(f, "separator", ";");
    let enc = option(f, "enclosure", "");
    let header: usize = option(f, "header_lines", "0").parse().unwrap_or(0);
    // Kettle refuses a file whose line ends are not the step's format (`DOS` wants CR LF).
    let eol = if option(f, "line_format", "mixed").eq_ignore_ascii_case("DOS") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = String::new();
    for _ in 0..header {
        if is_fixed(f) {
            text.push_str("header");
        } else {
            let names: Vec<&str> = fields.iter().map(|x| x.name.as_str()).collect();
            text.push_str(&names.join(sep));
        }
        text.push_str(eol);
    }
    for row in rows {
        let mut values = Vec::new();
        for (x, v) in fields.iter().zip(row) {
            let v = v.clone().unwrap_or_default();
            let v = match date_mask(&x.expr) {
                Some(m) if !v.is_empty() => ekos_lakehouse_etl_verify::format_java_date(&v, &m)
                    .map_err(|e| format!("`{}`: {e}", x.name))?,
                _ => v,
            };
            if v.contains(['\n', '\r']) {
                return Err(format!("`{}` holds a line break", x.name));
            }
            if is_fixed(f) {
                let (_, l) = fixed_slot(&x.source).ok_or("a fixed field without a length")?;
                if v.chars().count() > l {
                    return Err(format!("`{}` is longer than its {l} characters", x.name));
                }
                values.push(format!("{v:<l$}"));
            } else if v.contains(sep) || (!enc.is_empty() && v.contains(enc)) {
                if enc.is_empty() {
                    return Err(format!("`{}` holds the separator", x.name));
                }
                values.push(format!(
                    "{enc}{}{enc}",
                    v.replace(enc, &format!("{enc}{enc}"))
                ));
            } else {
                values.push(v);
            }
        }
        text.push_str(&values.join(if is_fixed(f) { "" } else { sep }));
        text.push_str(eol);
    }
    Ok(
        match option(f, "encoding", "UTF-8").to_ascii_uppercase().as_str() {
            "ISO-8859-1" | "ISO-8859-15" | "LATIN1" | "WINDOWS-1252" | "CP1252" => {
                if text.chars().any(|c| c as u32 > 0xFF) {
                    return Err("a value the file's encoding cannot hold".into());
                }
                text.chars().map(|c| c as u32 as u8).collect()
            }
            _ => text.into_bytes(),
        },
    )
}

/// A file's path after the plan's variables, `/` separated.
fn resolve(path: &str, variables: &BTreeMap<String, String>) -> String {
    let mut out = path.replace('\\', "/");
    for (k, v) in variables {
        out = out.replace(&format!("${{{k}}}"), v);
        out = out.replace(&format!("%%{k}%%"), v);
    }
    out
}

/// `a/b/../c` → `a/c`, `./` dropped.
fn normalize_path(p: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in p.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            x => out.push(x),
        }
    }
    out.join("/")
}

/// The plan's variables (`variables` object).
fn plan_variables(plan_doc: &serde_json::Value) -> BTreeMap<String, String> {
    plan_doc["variables"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect()
}

/// Pentaho's sources: files read as RFC 0279 lands them, and tables from the runner's dumps.
struct PentahoLander<'a> {
    files: &'a [FileSource],
    union: &'a ekos_lakehouse_bronze::plan::Plan,
    variables: BTreeMap<String, String>,
    /// `<run>/out/sources`: `r1/`, `r2/`, each with `<schema>.<table>.csv` and `catalog.json`.
    sources: PathBuf,
    /// `<run>/out/dumps`: a source table the run itself writes is landed as the run left it.
    dumps: PathBuf,
    /// The package's own directory: a file named relative to it is the package's own input.
    package: PathBuf,
    /// The plan's `sources` that a model of the translation writes: landed in `run_sources`, read
    /// by that model in place of its own SQL.
    taken_over: Vec<String>,
}

/// A PostgreSQL type as the landed table's Trino type.
pub(crate) fn trino_type_of_pg(t: &str) -> String {
    let t = t.to_lowercase();
    let head = t.split(['(', ' ']).next().unwrap_or_default().trim();
    match head {
        // MySQL's names too (EKOS RFC 0288): `int(11)`, `tinyint(1)`, `bigint unsigned`.
        "smallint" | "integer" | "bigint" | "int2" | "int4" | "int8" | "serial" | "bigserial"
        | "int" | "tinyint" | "mediumint" => "bigint".into(),
        "real" | "double precision" | "float4" | "float8" | "double" | "float" => "double".into(),
        "numeric" | "decimal" => match t.split_once('(') {
            Some((_, args)) => format!("decimal({}", args.trim()),
            None => "decimal(38,10)".into(),
        },
        "boolean" => "boolean".into(),
        "date" => "date".into(),
        _ if head.starts_with("timestamp") || head == "datetime" => "timestamp(6)".into(),
        _ => "varchar".into(),
    }
}

/// A PostgreSQL type as the generator's type.
pub(crate) fn ktype_of_pg(t: &str) -> ekos_lakehouse_etl_expr::KType {
    use ekos_lakehouse_etl_expr::KType;
    match trino_type_of_pg(t).split('(').next().unwrap_or_default() {
        "bigint" => KType::Integer,
        "double" => KType::Number,
        "decimal" => KType::BigNumber,
        "boolean" => KType::Boolean,
        "date" => KType::Date,
        "timestamp" => KType::Timestamp,
        _ => KType::String,
    }
}

impl PentahoLander<'_> {
    fn land_files(
        &self,
        h: &vr::Harness<'_>,
        inputs: &[(PathBuf, String)],
        replace: bool,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let mut landed = Vec::new();
        for f in self.files {
            let target = format!("{}.{}", (h.schema)("pentaho_files"), q(&f.name));
            if replace {
                let _ = h.run(&format!("DROP TABLE IF EXISTS {target}"));
            }
            let path = resolve(&f.path, &self.variables);
            let mut rows: Vec<Vec<Option<String>>> = Vec::new();
            let mut matched = Vec::new();
            let mut refused = None;
            // A relative path names a file of the package itself (the sandbox mounts the staged
            // package at /work/pkg).
            let own = (!path.starts_with('/') && !path.contains("${"))
                .then(|| (self.package.clone(), "/work/pkg".to_string()));
            let own_inputs: Vec<(PathBuf, String)> = match &own {
                Some((root, to)) => {
                    let normal = normalize_path(&path);
                    match normal.rsplit_once('/') {
                        Some((dir, _)) => vec![(root.join(dir), format!("{to}/{dir}"))],
                        None => vec![(root.clone(), to.clone())],
                    }
                }
                None => Vec::new(),
            };
            let path = match &own {
                Some((_, to)) => format!("{to}/{}", normalize_path(&path)),
                None => path,
            };
            for (from, to) in inputs.iter().chain(&own_inputs) {
                let Some(rel) = path.strip_prefix(&format!("{}/", to.trim_end_matches('/'))) else {
                    continue;
                };
                let (dir, name) = match rel.rsplit_once('/') {
                    Some((d, n)) => (from.join(d), n.to_string()),
                    None => (from.clone(), rel.to_string()),
                };
                let candidates: Vec<PathBuf> = match f.options.get("mask") {
                    Some(m) => std::fs::read_dir(&dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| {
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| regex_lite_match(m, n))
                        })
                        .collect(),
                    None => vec![dir.join(&name)],
                };
                for c in candidates.into_iter().filter(|c| c.is_file()) {
                    match read_records(f, &std::fs::read(&c)?) {
                        Ok(records) => {
                            let seen = format!(
                                "{}/{}",
                                to.trim_end_matches('/'),
                                c.strip_prefix(from).unwrap_or(&c).display()
                            );
                            for (i, r) in records.into_iter().enumerate() {
                                let mut row: Vec<Option<String>> =
                                    r.into_iter().map(Some).collect();
                                row.resize(text_fields(f).len(), None);
                                row.push(Some(seen.clone()));
                                row.push(Some((i + 1).to_string()));
                                rows.push(row);
                            }
                            matched.push(seen);
                        }
                        Err(e) => refused = Some(e),
                    }
                }
            }
            if let Some(why) = refused {
                landed.push(json!({"source": f.name, "landed": false, "reason": why}));
                continue;
            }
            let mut cols: Vec<(String, &str)> = text_fields(f)
                .iter()
                .map(|x| (x.name.clone(), "varchar"))
                .collect();
            cols.push((ekos_lakehouse_etl_rel::LANDED_FILE.into(), "varchar"));
            cols.push((ekos_lakehouse_etl_rel::LANDED_LINE.into(), "bigint"));
            h.insert_rows(&target, &cols, &rows, &f.name)?;
            landed.push(json!({"source": f.name, "path": path, "files": matched, "rows": rows.len(), "landed": true}));
        }
        Ok(landed)
    }

    fn land_tables(
        &self,
        h: &vr::Harness<'_>,
        run: &str,
        replace: bool,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let dir = self.sources.join(run);
        let catalog: BTreeMap<String, Vec<(String, String)>> =
            std::fs::read_to_string(dir.join("catalog.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
        let mut landed = Vec::new();
        for key in &self.taken_over {
            let target = format!(
                "{}.{}",
                (h.schema)("run_sources"),
                q(key.rsplit('.').next().unwrap_or(key))
            );
            if replace {
                let _ = h.run(&format!("DROP TABLE IF EXISTS {target}"));
            }
            match self.read_dump(&dir, &catalog, key) {
                Some((cols, rows)) => {
                    let c: Vec<(String, &str)> =
                        cols.iter().map(|(n, t)| (n.clone(), t.as_str())).collect();
                    h.insert_rows(&target, &c, &rows, key)?;
                    landed.push(json!({"source": key, "rows": rows.len(), "landed": true, "as": "the run's source, in place of the model that writes it"}));
                }
                None => landed.push(json!({"source": key, "landed": false, "reason": "the run dumped no such source table"})),
            }
        }
        for t in &self.union.tables {
            let key = format!("{}.{}", t.schema, t.table).to_lowercase();
            let target = format!(
                "{}.{}",
                (h.schema)(&ekos_lakehouse_silver::silver_schema(t)),
                q(&t.table)
            );
            if replace {
                let _ = h.run(&format!("DROP TABLE IF EXISTS {target}"));
            }
            let (got, when) = match self.read_dump(&dir, &catalog, &key) {
                Some(x) => (Some(x), "before the run"),
                // Written by a step of the run that no model stands for (EKOS RFC 0282: SICONV's
                // time dimension is filled by an Insert / Update): as the run left it.
                None => (
                    self.read_dump(
                        &self.dumps.join(format!("{run}_final")),
                        &std::fs::read_to_string(
                            self.dumps.join(format!("{run}_final")).join("catalog.json"),
                        )
                        .ok()
                        .and_then(|t| serde_json::from_str(&t).ok())
                        .unwrap_or_default(),
                        &key,
                    ),
                    "as the run left it: a step of the run writes it and no model stands for that step",
                ),
            };
            let Some((cols, rows)) = got else {
                landed.push(json!({"source": key, "landed": false, "reason": "the run dumped no such source table"}));
                continue;
            };
            let c: Vec<(String, &str)> =
                cols.iter().map(|(n, t)| (n.clone(), t.as_str())).collect();
            h.insert_rows(&target, &c, &rows, &key)?;
            landed.push(json!({"source": key, "rows": rows.len(), "landed": true, "when": when}));
        }
        Ok(landed)
    }

    /// A dumped table: its columns with Trino types (from `catalog`, else from the final dump's
    /// own catalog, else text) and its rows.
    #[allow(clippy::type_complexity)]
    fn read_dump(
        &self,
        dir: &Path,
        catalog: &BTreeMap<String, Vec<(String, String)>>,
        key: &str,
    ) -> Option<(Vec<(String, String)>, Vec<Vec<Option<String>>>)> {
        // A table named without a schema is `public.<table>` to the translation; a MySQL sandbox
        // dumps it under its database (`marlo.phases`, EKOS RFC 0288): the one dump of that name.
        let (key, text) = match std::fs::read_to_string(dir.join(format!("{key}.csv"))) {
            Ok(t) => (key.to_string(), t),
            Err(_) => {
                let table = key.strip_prefix("public.")?;
                let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
                    .ok()?
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.to_lowercase().ends_with(&format!(".{table}.csv")))
                    })
                    .collect();
                if found.len() != 1 {
                    return None;
                }
                let path = found.pop()?;
                let k = path.file_stem()?.to_str()?.to_lowercase();
                (k, std::fs::read_to_string(&path).ok()?)
            }
        };
        let key = key.as_str();
        let (header, rows) = ekos_lakehouse_etl_verify::parse_pg_csv(&text);
        let fallback: BTreeMap<String, Vec<(String, String)>> =
            std::fs::read_to_string(self.sources.join("r1").join("catalog.json"))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
        let types = catalog.get(key).or_else(|| fallback.get(key));
        let cols = header
            .iter()
            .map(|c| {
                let ty = types
                    .and_then(|ts| ts.iter().find(|(n, _)| n == c))
                    .map(|(_, t)| trino_type_of_pg(t))
                    .unwrap_or("varchar".into());
                (c.clone(), ty)
            })
            .collect();
        Some((cols, rows))
    }
}

/// Kettle's file mask is a Java regular expression; the corpus uses `.*`, `\.` and literals.
fn regex_lite_match(mask: &str, name: &str) -> bool {
    fn go(p: &[char], s: &[char]) -> bool {
        match p {
            [] => s.is_empty(),
            ['.', '*', rest @ ..] => (0..=s.len()).any(|i| go(rest, &s[i..])),
            ['\\', c, rest @ ..] => s.first() == Some(c) && go(rest, &s[1..]),
            ['.', rest @ ..] => !s.is_empty() && go(rest, &s[1..]),
            [c, rest @ ..] => s.first() == Some(c) && go(rest, &s[1..]),
        }
    }
    let p: Vec<char> = mask.chars().collect();
    let s: Vec<char> = name.chars().collect();
    go(&p, &s)
}

impl vr::Lander for PentahoLander<'_> {
    fn land(
        &self,
        h: &vr::Harness<'_>,
        inputs: &[(PathBuf, String)],
        replace: bool,
    ) -> anyhow::Result<Vec<serde_json::Value>> {
        let mut landed = self.land_files(h, inputs, replace)?;
        landed.extend(self.land_tables(h, if replace { "r2" } else { "r1" }, replace)?);
        Ok(landed)
    }
}

/// Options of `lakehouse pentaho verify`.
pub struct VerifyOptions {
    pub package: String,
    pub run: PathBuf,
    pub trino_url: String,
    pub json: bool,
    pub tolerance: ekos_lakehouse_etl_verify::Tolerance,
    pub mutants: bool,
}

fn state_dir(ctx: &CommandContext<'_>) -> PathBuf {
    ctx.config
        .ekos_dir(ctx.cwd)
        .join("lakehouse")
        .join("pentaho")
}

/// Path coverage from the run's logs (`out/logs/<run>/*.log`): every not-exercised step of a
/// transformation a target model comes from.
fn coverage(out_dir: &Path, run: &str, transformations: &BTreeSet<String>) -> serde_json::Value {
    let mut text = String::new();
    let mut logs: Vec<PathBuf> = std::fs::read_dir(out_dir.join("logs").join(run))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    logs.sort();
    for l in logs {
        text.push_str(&std::fs::read_to_string(l).unwrap_or_default());
        text.push('\n');
    }
    let cov = ekos_lakehouse_etl_verify::coverage::parse_kettle_log(&text);
    // The log names a transformation by its own name; the runner maps names to package paths.
    let names: BTreeMap<String, String> = std::fs::read_to_string(out_dir.join("names.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let not: Vec<serde_json::Value> = cov
        .not_exercised()
        .into_iter()
        .filter_map(|n| {
            let path = names.get(&n.transformation)?;
            transformations
                .contains(path)
                .then(|| json!({"transformation": path, "step": n.step, "from": n.from}))
        })
        .collect();
    json!({
        "steps_counted": cov.steps.len(),
        "hops": cov.hops.len(),
        "not_exercised": not,
        "note": "counts are per step copy, not per hop: a step with two inputs shows their sum",
    })
}

/// What `verify`, `repo`, `land` and `check-built` read from one sandbox run (EKOS RFC 0291): the
/// run's manifest and plan, the package translated with the run's catalog and probes, and the
/// nodes and targets, with each plan source a model writes read from the run's table instead.
pub struct RunSetup {
    pub out_dir: PathBuf,
    pub manifest: serde_json::Value,
    pub plan_doc: serde_json::Value,
    pub package_dir: PathBuf,
    pub p: Prepared,
    pub nodes: Vec<vr::Node>,
    pub targets: Vec<vr::Target>,
    pub surrogates: BTreeSet<String>,
    pub taken_over: Vec<String>,
}

pub fn run_setup(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    package: &str,
    run: &Path,
) -> anyhow::Result<RunSetup> {
    let out_dir = run.join("out");
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out_dir.join("manifest.json"))?)?;
    let plan_doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(run.join("plan.json"))?)?;
    // EKOS RFC 0286: the steps the run probed get a probe model each, compared like a target.
    let probes: Vec<ekos_lakehouse_pentaho_dbt::Probe> =
        serde_json::from_value(plan_doc["probes"].clone()).unwrap_or_default();
    let run_catalog: Option<BTreeMap<String, Vec<(String, String)>>> =
        std::fs::read_to_string(out_dir.join("sources").join("r1").join("catalog.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
    let (package_dir, p) = prepare_with(settings, ctx, package, &probes, run_catalog.as_ref())?;
    let (mut nodes, mut targets, surrogates) = pentaho_nodes(&p.translation);
    // A plan source that a model writes (the run starts after that model's transformation):
    // the model reads the run's table instead, and is not itself compared.
    let listed: BTreeSet<String> = plan_doc["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_lowercase))
        .collect();
    let mut taken_over = Vec::new();
    for t in targets.iter_mut() {
        let Some(key) = listed
            .iter()
            .find(|k| k.rsplit('.').next() == Some(t.table.to_lowercase().as_str()))
        else {
            continue;
        };
        if let Some(n) = nodes.iter_mut().find(|n| n.name == t.model) {
            n.sql = format!(
                "SELECT * FROM \"run_sources\".{}",
                q(key.rsplit('.').next().unwrap_or(key))
            );
        }
        t.enabled = false;
        t.disabled =
            "the run starts after this model's transformation: its table is the run's source"
                .into();
        taken_over.push(key.clone());
    }
    Ok(RunSetup {
        out_dir,
        manifest,
        plan_doc,
        package_dir,
        p,
        nodes,
        targets,
        surrogates,
        taken_over,
    })
}

impl RunSetup {
    fn data(&self) -> ekos_lakehouse_etl_verify::DataOrigin {
        match self.plan_doc["data"].as_str() {
            Some("generated") => ekos_lakehouse_etl_verify::DataOrigin::Generated,
            Some("sample") => ekos_lakehouse_etl_verify::DataOrigin::Sample,
            _ => ekos_lakehouse_etl_verify::DataOrigin::Own,
        }
    }

    fn lander(&self) -> PentahoLander<'_> {
        PentahoLander {
            files: &self.p.files,
            union: &self.p.union,
            variables: plan_variables(&self.plan_doc),
            sources: self.out_dir.join("sources"),
            dumps: self.out_dir.join("dumps"),
            package: self.package_dir.clone(),
            taken_over: self.taken_over.clone(),
        }
    }
}

/// `lakehouse pentaho verify <package> --run <dir>`.
pub fn verify(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &VerifyOptions,
) -> anyhow::Result<()> {
    let su = run_setup(settings, ctx, &o.package, &o.run)?;
    let RunSetup {
        out_dir,
        manifest,
        plan_doc,
        p,
        nodes,
        targets,
        surrogates,
        ..
    } = &su;
    let client = ekos_lakehouse_trino::Client::new(ekos_lakehouse_trino::Connection {
        base_url: o.trino_url.clone(),
        user: "ekos".into(),
        catalog: None,
        schema: None,
    })?;
    let id = &sha256(&format!("{}{:?}", o.package, std::time::SystemTime::now()))[..8];
    let schema = |s: &str| format!("\"memory\".\"v{id}_{s}\"");
    let exec = |sql: &str| client.execute(sql).map_err(|e| e.to_string());
    let mut wanted: BTreeSet<String> = nodes.iter().map(|n| n.location.0.clone()).collect();
    wanted.insert("pentaho_files".into());
    wanted.insert("run_sources".into());
    wanted.extend(
        p.union
            .tables
            .iter()
            .map(ekos_lakehouse_silver::silver_schema),
    );
    let mut created = Vec::new();
    for sc in &wanted {
        exec(&format!("CREATE SCHEMA {}", schema(sc)))
            .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
        created.push(schema(sc));
    }
    let prefix = format!("v{id}_");
    let pkg = ekos_lakehouse_pentaho_dbt::slug(&o.package);
    let reasons = vr::read_reasons(&state_dir(ctx).join(format!("{pkg}.mutation-reasons.json")))?;
    let checking = vr::Checking {
        tolerance: &o.tolerance,
        reasons: &reasons,
        mutants: o.mutants,
        data: su.data(),
    };
    let lander = su.lander();
    let outputs = std::cell::RefCell::new(BTreeMap::new());
    let h = vr::Harness {
        nodes,
        targets,
        surrogates,
        files_source: "pentaho_files",
        plan: &p.union,
        exec: &exec,
        schema: &schema,
        prefix: &prefix,
        checking: &checking,
        lander: &lander,
        outputs: &outputs,
    };
    let rd = vr::RunDir {
        run: &o.run,
        out_dir,
        manifest,
        plan_doc,
        legacy_dir: &|to: &str| to.to_string(),
        project: &p.translation.report.package,
        scope_one: "one Kettle run from the loaded sources against each model's first build; incremental runs are not compared",
        scope_two: "run 1 from the loaded sources against each model's first build; run 2 on the tables run 1 left against each model's second (incremental) build",
    };
    let result = vr::verify_in(&h, &rd);
    vr::drop_schemas(&client, &created);
    let mut report = result?;
    let transformations: BTreeSet<String> = targets.iter().flat_map(|t| t.jobs.clone()).collect();
    report["coverage"] = coverage(out_dir, "r1", &transformations);
    report["pdi"] = manifest["pdi"].clone();
    let dir = state_dir(ctx);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{pkg}.verification.json")),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    crate::talend_cmd::record_verification_facts(
        ctx,
        &o.run,
        &report,
        &outputs.borrow(),
        transformations,
        "pentaho",
        &p.translation.report.package,
        |store| {
            crate::facts::record_translation(store, &p.translation.report)?;
            crate::facts::pentaho_translation_hash(&p.translation.report)
        },
    );
    if o.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        vr::print_report(&report);
        for n in report["coverage"]["not_exercised"]
            .as_array()
            .into_iter()
            .flatten()
        {
            println!(
                "not exercised: {} / {}",
                n["transformation"].as_str().unwrap_or_default(),
                n["step"].as_str().unwrap_or_default()
            );
        }
    }
    Ok(())
}

/// `lakehouse pentaho repo <package> --run <dir> --out <dir>` (EKOS RFC 0291): the pipeline
/// repository `verify` checks — the translation made with the run's catalog and probes, with the
/// bronze lock, Dagster definitions and silver dbt project of its sources.
pub fn repo(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    package: &str,
    run: &Path,
    out: &Path,
) -> anyhow::Result<()> {
    if out.exists() {
        anyhow::bail!("{} exists: give a new directory", out.display());
    }
    let su = run_setup(settings, ctx, package, run)?;
    let files = repo_files(&su.p);
    for (path, text) in &files {
        let rel = Path::new(path);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            anyhow::bail!("`{path}` leaves the repository");
        }
        let f = out.join(rel);
        if let Some(parent) = f.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(f, text)?;
    }
    let enabled = su.nodes.iter().filter(|n| n.enabled).count();
    println!(
        "{}: {} files, {} models enabled of {} (translated with the run's catalog)",
        out.display(),
        files.len(),
        enabled,
        su.nodes.len()
    );
    Ok(())
}

/// The repository's files: bronze's (the lock, the Dagster definitions), the silver dbt project of
/// the synthetic sources, then the translation (its orchestration manifest and `dagster/etl.py`).
fn repo_files(p: &Prepared) -> BTreeMap<String, String> {
    let mut files = ekos_lakehouse_bronze::render::files(&p.union);
    let (silver, _) =
        ekos_lakehouse_silver::files(&p.union, &ekos_lakehouse_silver::SilverSettings::default());
    files.extend(silver);
    files.extend(p.translation.files.clone());
    files
}

/// Options of `lakehouse pentaho land` and `check-built`.
pub struct LakehouseOptions {
    pub package: String,
    pub run: PathBuf,
    pub trino_url: String,
    /// The Iceberg catalog the pipeline's dbt profile writes to.
    pub catalog: String,
    pub json: bool,
}

/// `lakehouse pentaho land` (EKOS RFC 0291): the run's inputs into the lakehouse, each replaced —
/// the source tables from the run's dump under their silver models' names, the files as
/// `pentaho_files` tables — with `verify`'s lander.
pub fn land(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &LakehouseOptions,
) -> anyhow::Result<()> {
    let su = run_setup(settings, ctx, &o.package, &o.run)?;
    in_lakehouse(&su, o, |h, rd| {
        let mut schemas: BTreeSet<String> =
            su.p.union
                .tables
                .iter()
                .map(ekos_lakehouse_silver::silver_schema)
                .collect();
        schemas.insert("pentaho_files".into());
        schemas.insert("run_sources".into());
        for sc in &schemas {
            h.run(&format!("CREATE SCHEMA IF NOT EXISTS {}", (h.schema)(sc)))
                .map_err(|e| anyhow::anyhow!("Trino: {e}"))?;
        }
        // Run 1's inputs, each table replaced (the lander's `replace` means run 2's inputs).
        let lander = su.lander();
        let mut landed = lander.land_files(h, &vr::run_inputs(rd, "r1"), true)?;
        landed.extend(lander.land_tables(h, "r1", true)?);
        if o.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "landed": landed }))?
            );
        } else {
            for l in &landed {
                println!(
                    "{}: {}",
                    l["source"].as_str().unwrap_or_default(),
                    if l["landed"] == false {
                        format!("not landed: {}", l["reason"].as_str().unwrap_or_default())
                    } else {
                        format!("{} row(s)", l["rows"])
                    }
                );
            }
        }
        Ok(())
    })
}

/// `lakehouse pentaho check-built` (EKOS RFC 0291): the tables dbt built in the lakehouse compared
/// with the tables the PDI run left. Nothing is built.
pub fn check_built(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &LakehouseOptions,
) -> anyhow::Result<()> {
    let su = run_setup(settings, ctx, &o.package, &o.run)?;
    in_lakehouse(&su, o, |h, rd| {
        let report = vr::compare_built(h, rd, "r1")?;
        let pkg = ekos_lakehouse_pentaho_dbt::slug(&o.package);
        let dir = state_dir(ctx);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join(format!("{pkg}.built.json")),
            serde_json::to_string_pretty(&report)? + "\n",
        )?;
        if o.json {
            println!("{}", serde_json::to_string_pretty(&report)?);
        } else {
            for m in report["models"].as_array().into_iter().flatten() {
                println!(
                    "{:<16} {} → {}",
                    m["result"].as_str().unwrap_or_default(),
                    m["model"].as_str().unwrap_or_default(),
                    m["table"].as_str().unwrap_or_default()
                );
            }
            println!("{}", report["summary"].as_str().unwrap_or_default());
        }
        Ok(())
    })
}

/// A harness over the lakehouse's catalog (no prefix: the schemas dbt writes) for one run.
fn in_lakehouse(
    su: &RunSetup,
    o: &LakehouseOptions,
    f: impl FnOnce(&vr::Harness<'_>, &vr::RunDir<'_>) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let client = ekos_lakehouse_trino::Client::new(ekos_lakehouse_trino::Connection {
        base_url: o.trino_url.clone(),
        user: "ekos".into(),
        catalog: None,
        schema: None,
    })?;
    let catalog = o.catalog.clone();
    let schema = |s: &str| format!("{}.{}", q(&catalog), q(s));
    let exec = |sql: &str| client.execute(sql).map_err(|e| e.to_string());
    let reasons = BTreeMap::new();
    let tolerance = ekos_lakehouse_etl_verify::Tolerance::default();
    let checking = vr::Checking {
        tolerance: &tolerance,
        reasons: &reasons,
        mutants: false,
        data: su.data(),
    };
    let lander = su.lander();
    let outputs = std::cell::RefCell::new(BTreeMap::new());
    let h = vr::Harness {
        nodes: &su.nodes,
        targets: &su.targets,
        surrogates: &su.surrogates,
        files_source: "pentaho_files",
        plan: &su.p.union,
        exec: &exec,
        schema: &schema,
        prefix: "",
        checking: &checking,
        lander: &lander,
        outputs: &outputs,
    };
    let rd = vr::RunDir {
        run: &o.run,
        out_dir: &su.out_dir,
        manifest: &su.manifest,
        plan_doc: &su.plan_doc,
        legacy_dir: &|to: &str| to.to_string(),
        project: &su.p.translation.report.package,
        scope_one: "",
        scope_two: "",
    };
    f(&h, &rd)
}

/// Options of `lakehouse pentaho gen-inputs`.
pub struct GenInputsOptions {
    pub package: String,
    /// The sandbox plan: its variables say where each file is, its `inputs` where they come from.
    pub plan: PathBuf,
    pub out: PathBuf,
    pub max_rows: usize,
    /// The sandbox database's column types (`run.py --catalog`), over the IR's guesses.
    pub catalog: Option<PathBuf>,
    /// EKOS RFC 0288: write each table into its connection's database (`tables/<database>/`)
    /// and create there, by `create.sql`, every relation the queries read or the package writes
    /// that the catalog does not hold, with the columns the queries name.
    pub create: bool,
    pub json: bool,
}

/// `lakehouse pentaho gen-inputs <package> --plan <plan.json> --out <dir>`: input files and source
/// table rows generated from the package's IR (RFC 0281 §5). Files go where the plan's `inputs`
/// take them from (`<out>/<from>/…`); tables as `<out>/tables/<schema>.<table>.csv`.
pub fn gen_inputs(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    o: &GenInputsOptions,
) -> anyhow::Result<()> {
    use ekos_lakehouse_etl_verify::generate::{GenOptions, generate};
    let (_, p) = prepare(settings, ctx, &o.package, &[])?;
    let plan_doc: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&o.plan)?)?;
    let variables = plan_variables(&plan_doc);
    let mut types = Vec::new();
    let mut in_catalog: BTreeSet<String> = BTreeSet::new();
    if let Some(path) = &o.catalog {
        let catalog: BTreeMap<String, Vec<(String, String)>> =
            serde_json::from_str(&std::fs::read_to_string(path)?)?;
        for (table, cols) in catalog {
            in_catalog.insert(table.to_lowercase());
            if let Some((_, t)) = table.split_once('.') {
                in_catalog.insert(t.to_lowercase());
            }
            let Some((schema, name)) = table.split_once('.') else {
                continue;
            };
            let sid = ekos_lakehouse_etl_verify::generate::SourceId {
                schema: Some(schema.to_string()),
                table: name.to_string(),
            };
            // A table the package names without a schema is PostgreSQL's `public` one.
            let bare =
                (schema == "public").then(|| ekos_lakehouse_etl_verify::generate::SourceId {
                    schema: None,
                    table: name.to_string(),
                });
            for (col, pg) in cols {
                let ty = ktype_of_pg(&pg);
                if let Some(b) = &bare {
                    types.push((b.clone(), col.clone(), ty));
                }
                types.push((sid.clone(), col, ty));
            }
        }
    }
    let data = generate(
        &p.irs,
        &GenOptions {
            max_rows: o.max_rows,
            types,
            ..Default::default()
        },
    );
    let created = if o.create {
        let pk = packages(settings, ctx)
            .into_iter()
            .find(|d| d.name == o.package)
            .map(|d| read_dir(&d.path, &ctx.config.redaction_config()));
        let mut c = creation(&p.irs, &plan_doc)?;
        if let Some(pk) = &pk {
            c.add_step_tables(&crate::kettle_tables::tables(pk), &plan_doc);
        }
        Some(c)
    } else {
        None
    };
    let inputs: Vec<(String, String)> = plan_doc["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            Some((
                i["from"].as_str()?.to_string(),
                i["to"].as_str()?.to_string(),
            ))
        })
        .collect();
    // The plan may name the run's source tables (a run that starts after the step writing one,
    // or a table written by a step the IR does not lower as a sink): only those get rows.
    let listed: Option<BTreeSet<String>> = plan_doc["sources"].as_array().map(|a| {
        a.iter()
            .filter_map(|v| v.as_str().map(str::to_lowercase))
            .collect()
    });
    let mut written = Vec::new();
    let mut refused = Vec::new();
    let mut purposes = BTreeMap::new();
    for s in &data.sources {
        let label = s.source.to_string();
        purposes.insert(label.clone(), s.purposes.clone());
        if s.source.schema.as_deref() == Some("file") {
            for (f, _) in p
                .files
                .iter()
                .zip(&p.ir_names)
                .filter(|(_, n)| **n == s.source.table)
            {
                let path = resolve(&f.path, &variables);
                if f.options.contains_key("mask") {
                    refused.push(
                    json!({"source": label, "why": "a file mask: the file's name is not known"}),
                );
                    continue;
                }
                let Some((from, rel)) = inputs.iter().find_map(|(from, to)| {
                    Some((
                        from,
                        path.strip_prefix(&format!("{}/", to.trim_end_matches('/')))?,
                    ))
                }) else {
                    refused.push(json!({"source": label, "why": format!("`{path}` is under no input of the plan")}));
                    continue;
                };
                // The generated row holds every IR field; the file holds the text fields only.
                let order: Vec<usize> = text_fields(f)
                    .iter()
                    .filter_map(|x| s.columns.iter().position(|c| c.name == x.name))
                    .collect();
                let rows: Vec<Vec<Option<String>>> = s
                    .rows
                    .iter()
                    .map(|r| order.iter().map(|i| r.get(*i).cloned().flatten()).collect())
                    .collect();
                match write_records(f, &rows) {
                    Ok(bytes) => {
                        let dest = o.out.join(from).join(rel);
                        if let Some(d) = dest.parent() {
                            std::fs::create_dir_all(d)?;
                        }
                        std::fs::write(&dest, bytes)?;
                        written.push(json!({"source": label, "file": dest.display().to_string(), "rows": rows.len()}));
                    }
                    Err(why) => refused.push(json!({"source": label, "why": why})),
                }
            }
        } else {
            let key =
                ekos_lakehouse_etl_dbt::synth::key(s.source.schema.as_deref(), &s.source.table);
            let named = format!("{}.{}", key.0, key.1);
            if let Some(only) = &listed {
                if !only.contains(&named) {
                    refused
                        .push(json!({"source": label, "why": "not one of the plan's `sources`"}));
                    continue;
                }
            } else if p.written.contains(&key) {
                refused.push(json!({"source": label, "why": "the package writes this table: it is not a source, and rows loaded into it would change the run"}));
                continue;
            }
            let mut dir = o.out.join("tables");
            let mut rows = s.rows.clone();
            if listed.is_none() && created.as_ref().is_some_and(|c| c.written.contains(&key.1)) {
                refused.push(json!({"source": label, "why": "a step of the package writes this table (a Table output, a Dimension update): it is not a source, and rows loaded into it would change the run"}));
                continue;
            }
            if let Some(c) = &created {
                let Some(db) = c.database_of.get(&key.1) else {
                    refused.push(json!({"source": label, "why": "no query of a connection the plan maps reads it"}));
                    continue;
                };
                dir = dir.join(db);
                if c.engines.get(db).map(String::as_str) == Some("mysql") {
                    // MySQL has no boolean: a generated `true` is 1.
                    for (i, col) in s.columns.iter().enumerate() {
                        if col.ty == ekos_lakehouse_etl_expr::KType::Boolean {
                            for r in &mut rows {
                                if let Some(Some(v)) = r.get_mut(i) {
                                    *v = if v == "true" {
                                        "1".into()
                                    } else if v == "false" {
                                        "0".into()
                                    } else {
                                        v.clone()
                                    };
                                }
                            }
                        }
                    }
                }
            }
            std::fs::create_dir_all(&dir)?;
            let mut header: Vec<String> = s.columns.iter().map(|c| c.name.clone()).collect();
            // A dimension's key, version and validity dates (EKOS RFC 0288) on the generated rows.
            if let Some(roles) = created.as_ref().and_then(|c| c.uses.get(&key.1)) {
                for (col, u) in roles {
                    let Some(f) = &u.fixed else { continue };
                    let at = match header.iter().position(|h| h.eq_ignore_ascii_case(col)) {
                        Some(i) => i,
                        None => {
                            header.push(col.clone());
                            rows.iter_mut().for_each(|r| r.push(None));
                            header.len() - 1
                        }
                    };
                    for (n, r) in rows.iter_mut().enumerate() {
                        r[at] = Some(match f {
                            crate::sql_fixture::Fixed::RowNumber => (n + 1).to_string(),
                            crate::sql_fixture::Fixed::Value(v, _) => v.clone(),
                        });
                    }
                }
            }
            let text = ekos_lakehouse_etl_verify::write_pg_csv(&header, &rows);
            // `<schema>.<table>.csv`; a table named without a schema is in the default `public`.
            let dest = dir.join(format!("{}.{}.csv", key.0, key.1));
            std::fs::write(&dest, text)?;
            written.push(
                json!({"source": label, "file": dest.display().to_string(), "rows": s.rows.len()}),
            );
        }
    }
    let mut plan_hint = serde_json::Value::Null;
    if let Some(c) = &created {
        let generated_cols: BTreeMap<String, Vec<(String, ekos_lakehouse_etl_expr::KType)>> = data
            .sources
            .iter()
            .filter(|s| s.source.schema.as_deref() != Some("file"))
            .map(|s| {
                (
                    s.source.table.to_lowercase(),
                    s.columns.iter().map(|c| (c.name.clone(), c.ty)).collect(),
                )
            })
            .collect();
        let (files, created_tables) = c.write(&o.out, &generated_cols, &in_catalog)?;
        plan_hint = json!({
            "sql": files.iter().map(|(db, f)| json!({"data_file": f, "database": db})).collect::<Vec<_>>(),
            "load": c.load_entries(&o.out),
            "created": created_tables,
        });
    }
    let report = json!({
        "about": "EKOS RFC 0282: inputs generated from the package's relational IR (RFC 0281 §5). Each row's purpose is in purposes.json.",
        "plan": plan_hint,
        "package": o.package,
        "max_rows": o.max_rows,
        "written": written,
        "not_written": refused,
        "untraced": data.untraced,
        "cut": data.cut,
    });
    std::fs::create_dir_all(&o.out)?;
    std::fs::write(
        o.out.join("generated.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    std::fs::write(
        o.out.join("purposes.json"),
        serde_json::to_string_pretty(&purposes)? + "\n",
    )?;
    if o.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        println!(
            "{} sources written, {} not written, {} IR facts untraced → {}",
            written.len(),
            refused.len(),
            data.untraced.len(),
            o.out.display()
        );
    }
    Ok(())
}

/// `lakehouse pentaho plan-verify <package>`: a starting plan for the sandbox, printed (never run).
/// The entries are the jobs no other job calls, else every transformation; the variables are
/// those the package reads and does not define, each to be filled in.
pub fn plan_verify(
    settings: &Settings,
    ctx: &CommandContext<'_>,
    package: &str,
    probes: &[String],
) -> anyhow::Result<()> {
    let pkgs = packages(settings, ctx);
    let Some(dir) = pkgs.iter().find(|p| p.name == package) else {
        anyhow::bail!("no Pentaho package `{package}`");
    };
    let pk = read_dir(&dir.path, &ctx.config.redaction_config());
    let mut plan = proposed_plan(&pk, package);
    if !probes.is_empty() {
        let (_, p) = prepare(settings, ctx, package, &[])?;
        plan["probes"] = probe_entries(&p.irs, probes)?;
        plan["probes_why"] = "EKOS RFC 0286: the runner adds a Text file output after each probed step, in its own copy of the transformation, and loads what it wrote into the table `probes.<name>`".into();
    }
    println!("{}", serde_json::to_string_pretty(&plan)?);
    Ok(())
}

/// The plan's `probes` (EKOS RFC 0286) for `wanted` (`<transformation path>:<step>`): each named
/// `p<n>_<step>`, with the fields the step's IR node sends on and their Kettle types.
pub fn probe_entries(irs: &[Ir], wanted: &[String]) -> anyhow::Result<serde_json::Value> {
    let mut out = Vec::new();
    for (i, w) in wanted.iter().enumerate() {
        let Some((file, step)) = w.rsplit_once(':') else {
            anyhow::bail!("a probe is `<transformation path>:<step>`, not `{w}`");
        };
        let Some(ir) = irs.iter().find(|ir| ir.transformation == file) else {
            anyhow::bail!("no transformation `{file}` in the package");
        };
        let Some(n) = ir.nodes.iter().rfind(|n| n.step == step) else {
            anyhow::bail!("no step `{step}` in `{file}`");
        };
        let slug = ekos_lakehouse_pentaho_dbt::slug(step);
        let name: String = format!("p{}_{slug}", i + 1).chars().take(48).collect();
        let fields: Vec<serde_json::Value> = n
            .schema
            .iter()
            .map(|f| json!({"name": f.name, "type": kettle_type(f.ty)}))
            .collect();
        out.push(json!({"transformation": file, "step": step, "name": name, "fields": fields}));
    }
    Ok(serde_json::Value::Array(out))
}

/// A type as Kettle names it in a step's field list.
fn kettle_type(t: ekos_lakehouse_etl_expr::KType) -> &'static str {
    use ekos_lakehouse_etl_expr::KType::*;
    match t {
        String | Unknown => "String",
        Number => "Number",
        BigNumber => "BigNumber",
        Integer => "Integer",
        Date => "Date",
        Timestamp => "Timestamp",
        Boolean => "Boolean",
        Binary => "Binary",
    }
}

/// EKOS RFC 0288: where each table lives when the sandbox creates them — the database of the
/// connection whose queries read or write it — and the columns those queries name.
struct Creation {
    /// Lowercase table → database.
    database_of: BTreeMap<String, String>,
    /// Database → engine (`mysql`, `postgres`).
    engines: BTreeMap<String, String>,
    /// Database → connection (one of the plan's that maps to it).
    connection_of: BTreeMap<String, String>,
    /// Lowercase table → its schema as written (PostgreSQL), columns with types.
    columns: BTreeMap<String, (String, BTreeMap<String, ekos_lakehouse_etl_expr::KType>)>,
    /// Tables the package writes.
    written: BTreeSet<String>,
    /// How the source queries use each table's columns (joins, filters), for tables the IR's
    /// generator cannot trace.
    uses: crate::sql_fixture::Uses,
}

fn creation(
    irs: &[ekos_lakehouse_etl_rel::Ir],
    plan: &serde_json::Value,
) -> anyhow::Result<Creation> {
    use ekos_lakehouse_etl_rel::{Op, SourceQuery};
    let mut c = Creation {
        database_of: BTreeMap::new(),
        engines: BTreeMap::new(),
        connection_of: BTreeMap::new(),
        columns: BTreeMap::new(),
        written: BTreeSet::new(),
        uses: Default::default(),
    };
    let variables = plan_variables(plan);
    let conns = plan["connections"].as_object().cloned().unwrap_or_default();
    for (name, v) in &conns {
        let (Some(db), Some(engine)) = (v["database"].as_str(), v["engine"].as_str()) else {
            continue;
        };
        c.engines.insert(db.to_string(), engine.to_string());
        c.connection_of
            .entry(db.to_string())
            .or_insert_with(|| name.clone());
    }
    let db_of_conn =
        |conn: Option<&ekos_lakehouse_etl_rel::Connection>| -> Option<(String, String)> {
            let v = &conns.get(&conn?.name)?;
            Some((
                v["database"].as_str()?.to_string(),
                v["engine"].as_str()?.to_string(),
            ))
        };
    for n in irs.iter().flat_map(|ir| ir.nodes.iter()) {
        match &n.op {
            Op::Source {
                query:
                    SourceQuery::Sql {
                        text, tables, vars, ..
                    },
            } => {
                let Some((db, engine)) = tables
                    .iter()
                    .find_map(|t| db_of_conn(t.connection.as_ref()))
                else {
                    continue;
                };
                // A run-time value's hole takes the plan's value for it (else 0), so the text parses.
                let mut text = text.clone();
                for v in vars {
                    let name = v.source.trim_start_matches("${").trim_end_matches('}');
                    let value = variables.get(name).cloned().unwrap_or_else(|| "0".into());
                    text = text.replace(&format!("{{{{{}}}}}", v.source), &value);
                }
                let text = text.as_str();
                let dialect: Box<dyn sqlparser::dialect::Dialect> = if engine == "mysql" {
                    Box::new(sqlparser::dialect::MySqlDialect {})
                } else {
                    Box::new(sqlparser::dialect::PostgreSqlDialect {})
                };
                crate::sql_fixture::read_query(text, dialect.as_ref(), &mut c.uses);
                for t in c.uses.keys() {
                    c.database_of.entry(t.clone()).or_insert_with(|| db.clone());
                }
                let (cols, _) = if engine == "mysql" {
                    crate::talend_cmd::columns_read_in(text, &sqlparser::dialect::MySqlDialect {})
                } else {
                    crate::talend_cmd::columns_read(text)
                };
                for t in tables {
                    c.database_of
                        .entry(t.table.to_lowercase())
                        .or_insert_with(|| db.clone());
                }
                for (t, cs) in cols {
                    let (schema, table) = t.split_once('.').unwrap_or(("public", &t));
                    c.database_of
                        .entry(table.to_string())
                        .or_insert_with(|| db.clone());
                    let entry = c
                        .columns
                        .entry(table.to_string())
                        .or_insert_with(|| (schema.to_string(), BTreeMap::new()));
                    for col in cs {
                        let ty = n
                            .schema
                            .iter()
                            .find(|f| f.name.eq_ignore_ascii_case(&col))
                            .map_or(ekos_lakehouse_etl_expr::KType::String, |f| f.ty);
                        crate::talend_cmd::keep_typed(&mut entry.1, col, ty);
                    }
                }
            }
            Op::Sink { sink } => {
                let table = sink.target.table.to_lowercase();
                c.written.insert(table.clone());
                if let Some((db, _)) = db_of_conn(sink.target.connection.as_ref()) {
                    c.database_of.entry(table.clone()).or_insert(db);
                }
                let entry = c.columns.entry(table).or_insert_with(|| {
                    (
                        sink.target
                            .schema
                            .clone()
                            .unwrap_or_else(|| "public".into()),
                        BTreeMap::new(),
                    )
                });
                for (field, column) in &sink.columns {
                    let ty = n
                        .schema
                        .iter()
                        .find(|f| f.name.eq_ignore_ascii_case(field))
                        .map_or(ekos_lakehouse_etl_expr::KType::String, |f| f.ty);
                    crate::talend_cmd::keep_typed(&mut entry.1, column.to_lowercase(), ty);
                }
                // A Table output that lists no fields writes every field it receives.
                if sink.columns.is_empty() {
                    for f in &n.schema {
                        crate::talend_cmd::keep_typed(&mut entry.1, f.name.to_lowercase(), f.ty);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(c)
}

fn ddl_type(engine: &str, t: ekos_lakehouse_etl_expr::KType) -> &'static str {
    use ekos_lakehouse_etl_expr::KType;
    match (engine, t) {
        ("mysql", KType::Integer) => "BIGINT",
        ("mysql", KType::Number) => "DOUBLE",
        ("mysql", KType::BigNumber) => "DECIMAL(38,10)",
        // Milliseconds kept: a plain DATETIME rounds Kettle's `2199-12-31 23:59:59.999` (a
        // dimension's open end) up to 2200-01-01 (EKOS RFC 0288).
        ("mysql", KType::Timestamp) => "DATETIME(3)",
        ("mysql", KType::Date) => "DATE",
        ("mysql", KType::Boolean) => "TINYINT(1)",
        ("mysql", _) => "TEXT",
        (_, KType::Integer) => "bigint",
        (_, KType::Number) => "double precision",
        (_, KType::BigNumber) => "numeric(38,10)",
        (_, KType::Timestamp) => "timestamp",
        (_, KType::Date) => "date",
        (_, KType::Boolean) => "boolean",
        _ => "text",
    }
}

impl Creation {
    /// Tables the steps describe where the IR does not (EKOS RFC 0288 Part B): a Table output
    /// that lists no fields, a `SELECT *` source.
    fn add_step_tables(
        &mut self,
        tables: &BTreeMap<String, crate::kettle_tables::StepTable>,
        plan: &serde_json::Value,
    ) {
        for (table, st) in tables {
            let Some(db) = plan["connections"][&st.connection]["database"].as_str() else {
                continue;
            };
            self.database_of
                .entry(table.clone())
                .or_insert_with(|| db.to_string());
            // A dimension's key, version and dates hold their role's values in whatever rows the
            // table gets (generated for a lookup, or none when only the package fills it).
            for (c, role) in &st.roles {
                self.uses
                    .entry(table.clone())
                    .or_default()
                    .entry(c.clone())
                    .or_default()
                    .fixed = Some(role.clone());
            }
            if st.written {
                self.written.insert(table.clone());
                let entry = self
                    .columns
                    .entry(table.clone())
                    .or_insert_with(|| ("public".into(), BTreeMap::new()));
                for (c, ty) in &st.columns {
                    crate::talend_cmd::keep_typed(&mut entry.1, c.to_lowercase(), *ty);
                }
            } else {
                let u = self.uses.entry(table.clone()).or_default();
                for (c, _) in &st.columns {
                    u.entry(c.to_lowercase()).or_default();
                }
                for (c, role) in &st.roles {
                    u.entry(c.clone()).or_default().fixed = Some(role.clone());
                }
                // The types the step states go into the table's definition.
                let entry = self
                    .columns
                    .entry(table.clone())
                    .or_insert_with(|| ("public".into(), BTreeMap::new()));
                for (c, ty) in &st.columns {
                    crate::talend_cmd::keep_typed(&mut entry.1, c.to_lowercase(), *ty);
                }
            }
        }
    }

    /// `tables/<database>/create.sql` per database: every table not in the catalog, with the
    /// generated columns first and then every other column a query or sink names. Returns the
    /// files (database, path under `out`) and what was created.
    #[allow(clippy::type_complexity)]
    fn write(
        &self,
        out: &Path,
        generated: &BTreeMap<String, Vec<(String, ekos_lakehouse_etl_expr::KType)>>,
        in_catalog: &BTreeSet<String>,
    ) -> anyhow::Result<(Vec<(String, String)>, Vec<serde_json::Value>)> {
        let mut per_db: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut created = Vec::new();
        let mut fixtures: BTreeMap<
            String,
            (
                Vec<String>,
                Vec<Vec<Option<String>>>,
                BTreeMap<String, String>,
            ),
        > = BTreeMap::new();
        let domains = crate::sql_fixture::join_domains(&self.uses);
        for (table, cols) in &self.uses {
            if generated.contains_key(table)
                || self.written.contains(table)
                || in_catalog.contains(table)
                || cols.is_empty()
            {
                continue;
            }
            let Some(db) = self.database_of.get(table) else {
                continue;
            };
            let (names, rows, purposes) = crate::sql_fixture::rows_for_in(table, cols, &domains);
            let dir = out.join("tables").join(db);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(
                dir.join(format!("public.{table}.csv")),
                ekos_lakehouse_etl_verify::write_pg_csv(&names, &rows),
            )?;
            fixtures.insert(table.clone(), (names, rows, purposes));
        }
        let tables: BTreeSet<&String> = self
            .columns
            .keys()
            .chain(generated.keys())
            .chain(self.uses.keys())
            .collect();
        for table in tables {
            if in_catalog.contains(table) {
                continue;
            }
            let Some(db) = self.database_of.get(table) else {
                created.push(json!({"table": table, "created": false, "why": "no connection of the plan reads or writes it"}));
                continue;
            };
            let engine = self.engines.get(db).map_or("postgres", String::as_str);
            let mut cols: Vec<(String, ekos_lakehouse_etl_expr::KType)> =
                generated.get(table).cloned().unwrap_or_default();
            if let Some((names, _, _)) = fixtures.get(table) {
                cols.extend(
                    names
                        .iter()
                        .map(|n| (n.clone(), ekos_lakehouse_etl_expr::KType::String)),
                );
            }
            for c in self.uses.get(table).into_iter().flat_map(|m| m.keys()) {
                if !cols.iter().any(|(g, _)| g.eq_ignore_ascii_case(c)) {
                    cols.push((c.clone(), ekos_lakehouse_etl_expr::KType::String));
                }
            }
            // A column the queries compare with numbers is a number (EKOS RFC 0288).
            if let Some(used) = self.uses.get(table) {
                for (c, ty) in &mut cols {
                    if let Some(u) = used.get(&c.to_lowercase())
                        && matches!(
                            *ty,
                            ekos_lakehouse_etl_expr::KType::String
                                | ekos_lakehouse_etl_expr::KType::Unknown
                        )
                    {
                        *ty =
                            crate::sql_fixture::column_type(table, &c.to_lowercase(), u, &domains);
                    }
                }
            }
            if let Some((_, named)) = self.columns.get(table) {
                for (c, ty) in named {
                    if !cols.iter().any(|(g, _)| g.eq_ignore_ascii_case(c)) {
                        cols.push((c.clone(), *ty));
                    }
                }
            }
            // A type a step states (a dimension's key, version, dates) over the generator's text.
            if let Some((_, named)) = self.columns.get(table) {
                for (c, ty) in &mut cols {
                    if matches!(
                        *ty,
                        ekos_lakehouse_etl_expr::KType::String
                            | ekos_lakehouse_etl_expr::KType::Unknown
                    ) && let Some(t) = named.get(&c.to_lowercase())
                    {
                        *ty = *t;
                    }
                }
            }
            if cols.is_empty() {
                created.push(json!({"table": table, "database": db, "created": false, "why": "no query or sink names a column of it (`SELECT *` over a table nothing else describes)"}));
                continue;
            }
            let stmt = if engine == "mysql" {
                let defs: Vec<String> = cols
                    .iter()
                    .map(|(c, t)| format!("`{c}` {}", ddl_type(engine, *t)))
                    .collect();
                format!(
                    "CREATE TABLE IF NOT EXISTS `{table}` ({});",
                    defs.join(", ")
                )
            } else {
                let schema = self
                    .columns
                    .get(table)
                    .map_or("public", |(s, _)| s.as_str());
                let defs: Vec<String> = cols
                    .iter()
                    .map(|(c, t)| format!("\"{c}\" {}", ddl_type(engine, *t)))
                    .collect();
                format!(
                    "CREATE SCHEMA IF NOT EXISTS \"{schema}\";\nCREATE TABLE IF NOT EXISTS \"{schema}\".\"{table}\" ({});",
                    defs.join(", ")
                )
            };
            per_db.entry(db.clone()).or_default().push(stmt);
            if let Some((_, rows, purposes)) = fixtures.get(table) {
                created.push(json!({
                    "table": table, "database": db, "created": true, "rows": rows.len(),
                    "why": "read by a query the IR's generator cannot trace (a join, an expression): rows from the SQL text",
                    "purposes": purposes,
                }));
                continue;
            }
            created.push(json!({
                "table": table, "database": db, "created": true,
                "rows": generated.contains_key(table) && !self.written.contains(table),
                "why": if self.written.contains(table) { "the package writes it and the catalog does not hold it: created empty" } else if generated.contains_key(table) { "a source: created with the generated and queried columns" } else { "read by a query, no generated rows: created empty" },
            }));
        }
        let mut files = Vec::new();
        for (db, stmts) in per_db {
            let rel = format!("tables/{db}/create.sql");
            let path = out.join(&rel);
            if let Some(d) = path.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&path, stmts.join("\n") + "\n")?;
            files.push((db, rel));
        }
        Ok((files, created))
    }

    /// The plan's `load` entries: each database's directory, through one of its connections.
    fn load_entries(&self, out: &Path) -> Vec<serde_json::Value> {
        self.connection_of
            .iter()
            .filter(|(db, _)| out.join("tables").join(db).is_dir())
            .map(|(db, conn)| json!({"connection": conn, "from": format!("tables/{db}")}))
            .collect()
    }
}

/// The proposal [`plan_verify`] prints.
pub fn proposed_plan(pk: &ekos_lakehouse_kettle::Package, package: &str) -> serde_json::Value {
    // A link resolves to a file, or (named through a variable such as `${etl_path}`) at least
    // ends with its file name.
    let base = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_string();
    let called: BTreeSet<String> = pk
        .links
        .iter()
        .map(|l| {
            l.to.clone()
                .map_or_else(|| base(&l.reference), |t| base(&t))
        })
        .collect();
    let roots: Vec<&str> = pk
        .jobs
        .iter()
        .map(|j| j.path.as_str())
        .filter(|p| !called.contains(&base(p)))
        .collect();
    let entry: Vec<serde_json::Value> = if roots.is_empty() {
        pk.transformations
            .iter()
            .map(|t| json!({"transformation": t.path}))
            .collect()
    } else {
        roots.iter().map(|p| json!({"job": p})).collect()
    };
    let mut used = BTreeSet::new();
    let mut scan = |text: &str| {
        let mut rest = text;
        while let Some(i) = rest.find("${") {
            let after = &rest[i + 2..];
            let Some(j) = after.find('}') else { break };
            used.insert(after[..j].to_string());
            rest = &after[j..];
        }
    };
    for t in &pk.transformations {
        for s in &t.steps {
            scan(&format!("{:?}", s.xml));
        }
        for c in &t.connections {
            scan(&format!("{c:?}"));
        }
    }
    for j in &pk.jobs {
        for e in &j.entries {
            scan(&format!("{:?}", e.xml));
        }
    }
    let defined: BTreeSet<String> = pk.properties.keys().cloned().collect();
    let variables: BTreeMap<String, String> = used
        .into_iter()
        .filter(|v| !defined.contains(v) && !v.starts_with("Internal."))
        .map(|v| (v, "TODO".to_string()))
        .collect();
    // EKOS RFC 0288: every connection the package defines, with the sandbox engine its type runs
    // on; the database each one is given is a sandbox setting.
    let mut connections = serde_json::Map::new();
    for c in pk
        .transformations
        .iter()
        .flat_map(|t| t.connections.iter())
        .chain(pk.jobs.iter().flat_map(|j| j.connections.iter()))
        .chain(pk.shared_connections.iter())
    {
        let engine = match c.db_type.as_str() {
            "MYSQL" | "MARIADB" => "mysql".to_string(),
            "POSTGRESQL" | "GREENPLUM" | "REDSHIFT" => "postgres".to_string(),
            other => format!("TODO: `{other}` is not an engine the sandbox runs (postgres, mysql)"),
        };
        connections
            .entry(c.name.clone())
            .or_insert_with(|| json!({"engine": engine, "database": "TODO"}));
    }
    json!({
        "about": "EKOS RFC 0282: a proposed sandbox plan. Fill in every TODO; every value the package does not state is a sandbox setting.",
        "package": package,
        "entry": entry,
        "variables": variables,
        "connections": connections,
        "sql": [],
        "load": [],
        "inputs": [],
        "runs": [{"name": "r1"}],
        "data": "own",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_lakehouse_etl_rel::FileField;

    fn spec(options: &[(&str, &str)], fields: &[(&str, &str, Expr)]) -> FileSource {
        FileSource {
            name: "f".into(),
            path: "${in}/f.txt".into(),
            format: FileFormat::Delimited,
            options: options
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            fields: fields
                .iter()
                .map(|(n, s, e)| FileField {
                    name: n.to_string(),
                    source: s.to_string(),
                    expr: e.clone(),
                })
                .collect(),
        }
    }

    #[test]
    fn a_delimited_file_reads_back_as_written_with_enclosures() {
        let f = spec(
            &[
                ("separator", "|"),
                ("enclosure", "\""),
                ("header_lines", "1"),
            ],
            &[("a", "", Expr::col("a")), ("b", "", Expr::col("b"))],
        );
        let rows = vec![
            vec![Some("x|y".into()), Some("say \"hi\"".into())],
            vec![Some("plain".into()), None],
        ];
        let bytes = write_records(&f, &rows).unwrap();
        assert_eq!(
            String::from_utf8(bytes.clone()).unwrap(),
            "a|b\n\"x|y\"|\"say \"\"hi\"\"\"\nplain|\n"
        );
        let back = read_records(&f, &bytes).unwrap();
        assert_eq!(back, vec![vec!["x|y", "say \"hi\""], vec!["plain", ""]]);
    }

    #[test]
    fn a_fixed_width_file_reads_back_and_a_date_takes_its_mask() {
        let date = Expr::call(
            Func::ParseDatetime,
            vec![Expr::col("d"), Expr::str("yyyyMMdd")],
        );
        let f = spec(
            &[("file_type", "Fixed")],
            &[("id", "0:3", Expr::col("id")), ("d", "3:8", date)],
        );
        let bytes = write_records(
            &f,
            &[vec![Some("7".into()), Some("2024-02-29 00:00:00".into())]],
        )
        .unwrap();
        assert_eq!(bytes, b"7  20240229\n");
        assert_eq!(
            read_records(&f, &bytes).unwrap(),
            vec![vec!["7  ", "20240229"]]
        );
        let dos = spec(&[("line_format", "DOS")], &[("a", "", Expr::col("a"))]);
        let bytes = write_records(&dos, &[vec![Some("x".into())]]).unwrap();
        assert_eq!(bytes, b"x\r\n");
        assert_eq!(read_records(&dos, &bytes).unwrap(), vec![vec!["x"]]);
        assert!(write_records(&f, &[vec![Some("1234".into()), None]]).is_err());
    }

    #[test]
    fn masks_and_variables() {
        assert!(regex_lite_match(".*\\.csv", "a.csv"));
        assert!(!regex_lite_match(".*\\.csv", "a_csv"));
        let v = BTreeMap::from([("in".to_string(), "/data/in".to_string())]);
        assert_eq!(resolve("${in}\\Batch1/x.txt", &v), "/data/in/Batch1/x.txt");
        assert_eq!(normalize_path("t/dyn/../files/./c.txt"), "t/files/c.txt");
        assert_eq!(trino_type_of_pg("numeric(12,2)"), "decimal(12,2)");
        assert_eq!(trino_type_of_pg("character varying(30)"), "varchar");
        assert_eq!(
            trino_type_of_pg("timestamp without time zone"),
            "timestamp(6)"
        );
    }

    #[test]
    fn snapshot_files_are_nodes_and_the_surrogate_is_found() {
        let mut t = ekos_lakehouse_pentaho_dbt::Translation {
            files: BTreeMap::new(),
            report: Default::default(),
        };
        t.files.insert(
            "dbt/snapshots/p/s.sql".into(),
            "{% snapshot p__dim_snapshot %}\n{{ config(target_schema='snapshots_pentaho', unique_key='ekos_key', strategy='check', check_cols=['a']) }}\nSELECT 1\n{% endsnapshot %}\n".into(),
        );
        t.files.insert(
            "dbt/models/gold/p/gold__dim.sql".into(),
            "{{ config(materialized='table', schema='gold', alias='dim') }}\nSELECT s.dbt_scd_id AS \"sk_dim\" FROM {{ ref('p__dim_snapshot') }} AS s\n".into(),
        );
        t.report
            .models
            .push(ekos_lakehouse_pentaho_dbt::ModelReport {
                name: "gold__dim".into(),
                layer: ekos_lakehouse_pentaho_dbt::Layer::Gold,
                path: "dbt/models/gold/p/gold__dim.sql".into(),
                transformation: "t.ktr".into(),
                fidelity: ekos_lakehouse_etl_expr::Fidelity::Exact,
                enabled: true,
                materialization: "snapshot + table".into(),
                target: Some("dim".into()),
                steps: vec![],
                gaps: vec![],
                arrival: None,
            });
        let (nodes, targets, surrogates) = pentaho_nodes(&t);
        assert_eq!(nodes.len(), 2);
        let snap = nodes
            .iter()
            .find(|n| n.layer == NodeLayer::Snapshot)
            .unwrap();
        assert_eq!(
            snap.location,
            ("snapshots_pentaho".into(), "p__dim_snapshot".into())
        );
        let gold = nodes.iter().find(|n| n.layer == NodeLayer::Gold).unwrap();
        assert_eq!(gold.location, ("gold".into(), "dim".into()));
        assert_eq!(targets[0].jobs, vec!["t.ktr"]);
        assert!(surrogates.contains("sk_dim"));
    }

    /// RFC 0282 test 2, on the corpus (`EKOS_CORPUS_DIR`, skipped without it): TPC-DI's entries
    /// are the jobs nothing calls — its Launcher and the four incremental-update jobs, which run
    /// apart from it — with the `tpcdi.*` variables its README names (the password is never read
    /// through a variable).
    #[test]
    fn the_proposed_plan_for_tpc_di_starts_at_the_jobs_nothing_calls() {
        let Ok(dir) = std::env::var("EKOS_CORPUS_DIR") else {
            eprintln!("skipped: EKOS_CORPUS_DIR is not set");
            return;
        };
        let root = Path::new(&dir).join("pentaho/tpcdi-pdi");
        let pk = crate::pentaho_cmd::read_dir(&root, &Default::default());
        let plan = proposed_plan(&pk, "tpcdi-pdi");
        let entry: Vec<&str> = plan["entry"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["job"].as_str())
            .collect();
        assert_eq!(entry.len(), 5, "{entry:?}");
        assert!(entry.contains(&"ETLs/Launcher.kjb"));
        assert!(
            !entry.contains(&"ETLs/LoadDimensions.kjb"),
            "called by the Launcher"
        );
        for v in [
            "tpcdi.input.path",
            "tpcdi.dbname",
            "tpcdi.host",
            "tpcdi.username",
        ] {
            assert!(
                plan["variables"].get(v).is_some(),
                "{v}: {}",
                plan["variables"]
            );
        }
    }

    #[test]
    fn a_date_mask_is_found_inside_the_conversion() {
        let e = Expr::call(
            Func::NullIf,
            vec![
                Expr::call(
                    Func::ParseDatetime,
                    vec![Expr::col("d"), Expr::str("dd/MM/yyyy")],
                ),
                Expr::str(""),
            ],
        );
        assert_eq!(date_mask(&e).as_deref(), Some("dd/MM/yyyy"));
        assert_eq!(date_mask(&Expr::col("d")), None);
    }
}
