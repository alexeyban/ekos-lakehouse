//! The project as it is on disk: models, snapshots, sources and tests, with dbt's names and ids.

use crate::PROFILE;
use crate::jinja::{self, Scope, Used};
use anyhow::{Context, Result, anyhow, bail, ensure};
use md5::{Digest, Md5};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Model,
    Snapshot,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Model => "model",
            Kind::Snapshot => "snapshot",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub schema: String,
    pub alias: String,
    /// The template, without a snapshot's block around it.
    pub raw: String,
    /// Under the project.
    pub path: String,
    pub config: Map<String, Value>,
    pub description: String,
    /// Each with its name, type and description, as dbt's manifest has them.
    pub columns: Vec<Map<String, Value>>,
    /// Ids of models, snapshots and sources.
    pub depends_on: Vec<String>,
}

impl Node {
    pub fn relation(&self) -> String {
        relation(&self.schema, &self.alias)
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.config.get(key).and_then(Value::as_str)
    }
    /// One name or a list of them, as the engine has names.
    pub fn names(&self, key: &str) -> Result<Vec<String>> {
        let all: Vec<&str> = match self.config.get(key) {
            None | Some(Value::Null) => vec![],
            Some(Value::String(s)) => vec![s],
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
            Some(_) => bail!("{}: `{key}` is not a name or a list of names", self.name),
        };
        all.into_iter()
            .map(|n| column_name(n).with_context(|| format!("{}: `{key}`", self.name)))
            .collect()
    }
}

/// A table's name in SQL. Names are in lower case in the lake, as Trino makes them.
pub fn relation(schema: &str, table: &str) -> String {
    format!("iceberg.{}.{}", quoted(schema), quoted(table))
}

pub fn quoted(name: &str) -> String {
    format!("\"{}\"", name.to_lowercase().replace('"', "\"\""))
}

/// A column as a config names it, bare or quoted. dbt would take an expression, which is not a name.
pub fn column_name(n: &str) -> Result<String> {
    let t = n.trim();
    if let Some(q) = t.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return Ok(q.replace("\"\"", "\"").to_lowercase());
    }
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '#');
    ensure!(
        !t.is_empty() && t.chars().all(plain),
        "`{n}` is an expression, and a column's name is needed"
    );
    Ok(t.to_lowercase())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warn,
}

#[derive(Debug, Clone)]
pub enum TestKind {
    NotNull {
        column: String,
    },
    Unique {
        column: String,
    },
    UniqueCombination {
        columns: Vec<String>,
    },
    AcceptedValues {
        column: String,
        values: Vec<String>,
        quote: bool,
    },
    Relationships {
        column: String,
        to: String,
        field: String,
    },
    /// A query whose rows are the failures.
    Query {
        raw: String,
    },
}

#[derive(Debug, Clone)]
pub struct Test {
    pub id: String,
    pub name: String,
    pub kind: TestKind,
    /// The node or source whose rows are tested; none for a query.
    pub on: Option<String>,
    pub depends_on: Vec<String>,
    pub severity: Severity,
    pub config: Map<String, Value>,
    /// dbt's `test_metadata`.
    pub metadata: Option<Value>,
    pub column: Option<String>,
    pub path: String,
}

#[derive(Debug)]
pub struct Project {
    pub name: String,
    pub root: PathBuf,
    pub vars: Map<String, Value>,
    pub nodes: BTreeMap<String, Node>,
    pub tests: Vec<Test>,
    /// Id → the source's name, the table's name, the relation, its description.
    pub sources: BTreeMap<String, (String, String, String, String)>,
    /// Read by [`Project::read_structure`]: any profile, the environment not needed. Not for building.
    pub structure_only: bool,
}

/// Project keys that run SQL around a build rather than describe it.
const HOOKS: &[&str] = &["on-run-start", "on-run-end", "dispatch", "query-comment"];

/// Files that may be in a project and change nothing here.
const CONFIGS: &[&str] = &[
    "materialized",
    "schema",
    "alias",
    "database",
    "target_schema",
    "target_database",
    "enabled",
    "tags",
    "meta",
    "docs",
    "group",
    "unique_key",
    "incremental_strategy",
    "merge_update_columns",
    "merge_exclude_columns",
    "on_schema_change",
    "full_refresh",
    "strategy",
    "updated_at",
    "check_cols",
    "hard_deletes",
    "invalidate_hard_deletes",
    "severity",
    "description",
    "views_enabled",
];

fn object(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn yaml(path: &Path) -> Result<Value> {
    let t = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
    let v: serde_yaml::Value =
        serde_yaml::from_str(&t).with_context(|| path.display().to_string())?;
    let v = serde_json::to_value(v).with_context(|| path.display().to_string())?;
    Ok(if v.is_null() {
        Value::Object(Map::new())
    } else {
        v
    })
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for e in std::fs::read_dir(dir).with_context(|| dir.display().to_string())? {
        let p = e?.path();
        if p.is_dir() {
            files(&p, out)?;
        } else {
            out.push(p);
        }
    }
    Ok(())
}

/// A macro file's text without its comments and spacing: what is compared with ours.
fn essence(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("{#") {
        out.push_str(&rest[..i]);
        rest = rest[i..].find("#}").map_or("", |j| &rest[i + j + 2..]);
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn md5(s: &str) -> String {
    Md5::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `str()` of a YAML value in Python, which dbt puts in a test's name and hash.
fn python_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Null => "None".into(),
        v => v.to_string(),
    }
}

/// `repr()` in Python of text, lists and dictionaries of them.
fn python_repr(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut k: Vec<_> = m.iter().collect();
            k.sort_by_key(|(k, _)| *k);
            let all: Vec<String> = k
                .into_iter()
                .map(|(k, v)| {
                    format!(
                        "{}: {}",
                        python_repr(&Value::from(k.as_str())),
                        python_repr(v)
                    )
                })
                .collect();
            format!("{{{}}}", all.join(", "))
        }
        Value::Array(a) => {
            let all: Vec<String> = a.iter().map(python_repr).collect();
            format!("[{}]", all.join(", "))
        }
        v => {
            let s = python_str(v);
            let q = if s.contains('\'') && !s.contains('"') {
                '"'
            } else {
                '\''
            };
            let mut out = String::from(q);
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c == q => {
                        out.push('\\');
                        out.push(c);
                    }
                    c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push(q);
            out
        }
    }
}

/// dbt's name for a test made from YAML.
fn test_name(kind: &str, on: &str, args: &Map<String, Value>) -> String {
    let mut keys: Vec<&String> = args.keys().collect();
    keys.sort();
    let mut parts = vec![];
    for k in keys {
        match &args[k] {
            Value::Array(a) => parts.extend(a.iter().map(python_str)),
            Value::Object(o) => parts.extend(o.values().map(python_str)),
            v => parts.push(python_str(v)),
        }
    }
    let clean = |s: &String| {
        let mut out = String::new();
        for c in s.chars() {
            if c.is_ascii_alphanumeric() || c == '_' {
                out.push(c);
            } else if !out.ends_with('\u{0}') {
                out.push('\u{0}');
            }
        }
        out.replace('\u{0}', "_")
    };
    let unique: Vec<String> = parts.iter().map(clean).collect();
    format!("{kind}_{on}_{}", unique.join("__"))
}

impl Project {
    pub fn read(root: &Path, vars: Map<String, Value>) -> Result<Project> {
        Self::read_with(root, vars, false)
    }

    /// The project's models, snapshots, sources, tests and edges, read as [`Project::read`] reads them, for a
    /// project on any profile and without its environment (an unset `env_var` is `<env:NAME>`). For the
    /// orchestrator's graph (EKOS RFC 0312 §3), which must not disagree with the build on what a model reads; the
    /// result is not for building.
    pub fn read_structure(root: &Path, vars: Map<String, Value>) -> Result<Project> {
        Self::read_with(root, vars, true)
    }

    fn read_with(root: &Path, vars: Map<String, Value>, structure_only: bool) -> Result<Project> {
        let at = root.join("dbt_project.yml");
        let mut main = yaml(&at)?;
        if structure_only && let Some(m) = main.as_object_mut() {
            // Run hooks and macro dispatch run SQL around a build; they add no model and no edge.
            for k in HOOKS {
                m.remove(*k);
            }
        }
        let main = jinja_values(main, structure_only).with_context(|| at.display().to_string())?;
        let name = text(&main["name"]);
        ensure!(
            !name.is_empty(),
            "{}: the project has no name",
            at.display()
        );
        let profile = text(&main["profile"]);
        ensure!(
            structure_only || profile == PROFILE,
            "{}: `profile: {profile}`. The SQL of this project is for another engine, and some of it would \
             run here with other answers. `ekos-lake translate` writes the project for this one \
             (`profile: {PROFILE}`)",
            at.display()
        );
        for k in HOOKS {
            ensure!(
                main[k].is_null(),
                "{}: `{k}` is not supported",
                at.display()
            );
        }
        for f in ["packages.yml", "dependencies.yml"] {
            ensure!(!root.join(f).exists(), "{f}: packages are not supported");
        }
        let mut p = Project {
            name,
            root: root.into(),
            vars: object(&main["vars"]),
            nodes: BTreeMap::new(),
            tests: vec![],
            sources: BTreeMap::new(),
            structure_only,
        };
        p.vars.extend(vars);
        let under = |key: &str, default: &str| -> Result<Vec<PathBuf>> {
            let mut out = vec![];
            let dirs: Vec<String> = match &main[key] {
                Value::Array(a) => a.iter().map(text).collect(),
                _ => vec![default.into()],
            };
            for d in dirs {
                files(&root.join(d), &mut out)?;
            }
            out.sort();
            Ok(out)
        };
        p.macros(&under("macro-paths", "macros")?)?;
        if let Some(f) = under("seed-paths", "seeds")?.iter().find(|f| has(f, "csv")) {
            bail!("{}: seeds are not supported", f.display());
        }

        let models = under("model-paths", "models")?;
        let snapshots = under("snapshot-paths", "snapshots")?;
        let mut described = vec![];
        for f in models.iter().chain(&snapshots) {
            if has(f, "yml") || has(f, "yaml") {
                described.push((p.rel(f), yaml(f)?));
            } else if has(f, "sql") || has(f, "md") || has(f, "gitkeep") {
            } else if has(f, "py") {
                bail!("{}: Python models are not supported", p.rel(f));
            }
        }
        let mut props: BTreeMap<String, (String, Value)> = BTreeMap::new();
        for (path, y) in &described {
            for k in ["unit_tests", "seeds", "semantic_models", "saved_queries"] {
                ensure!(y[k].is_null(), "{path}: `{k}` is not supported");
            }
            for key in ["models", "snapshots"] {
                for m in list(&y[key]) {
                    let n = text(&m["name"]);
                    let was = props.insert(n.clone(), (path.clone(), m.clone()));
                    ensure!(was.is_none(), "{path}: `{n}` is described twice");
                }
            }
        }
        for f in models.iter().filter(|f| has(f, "sql")) {
            let raw = std::fs::read_to_string(f)?;
            let name = f
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            p.node(Kind::Model, name, raw, p.rel(f), &main["models"], &props)?;
        }
        for f in snapshots.iter().filter(|f| has(f, "sql")) {
            let raw = std::fs::read_to_string(f)?;
            for (name, body) in blocks(&raw).with_context(|| p.rel(f))? {
                p.node(
                    Kind::Snapshot,
                    name,
                    body,
                    p.rel(f),
                    &main["snapshots"],
                    &props,
                )?;
            }
        }
        // A snapshot may be YAML alone, over a relation.
        for (name, (path, y)) in &props {
            if let Some(r) = y["relation"].as_str() {
                let raw = format!("select * from {{{{ {r} }}}}");
                p.node(
                    Kind::Snapshot,
                    name.clone(),
                    raw,
                    path.clone(),
                    &main["snapshots"],
                    &props,
                )?;
            }
        }
        for (path, y) in &described {
            for s in list(&y["sources"]) {
                p.source(path, s)?;
            }
        }
        p.resolve()?;
        for (name, (path, y)) in &props {
            let Some(id) = p
                .nodes
                .values()
                .find(|n| n.name == *name)
                .map(|n| n.id.clone())
            else {
                // dbt warns of a patch for a model that is not there.
                tracing::warn!("{path}: there is no model `{name}`");
                continue;
            };
            p.tests_of(path, name, &id, &format!("ref('{name}')"), y, "")?;
        }
        for (path, y) in &described {
            for s in list(&y["sources"]) {
                for t in list(&s["tables"]) {
                    let (a, b) = (text(&s["name"]), text(&t["name"]));
                    let id = format!("source.{}.{a}.{b}", p.name);
                    p.tests_of(
                        path,
                        &format!("{a}_{b}"),
                        &id,
                        &format!("source('{a}', '{b}')"),
                        t,
                        "source_",
                    )?;
                }
            }
        }
        for f in under("test-paths", "tests")? {
            if has(&f, "sql") && !f.components().any(|c| c.as_os_str() == "generic") {
                p.query_test(&f)?;
            }
        }
        p.check()?;
        Ok(p)
    }

    fn rel(&self, f: &Path) -> String {
        let r = f.strip_prefix(&self.root).unwrap_or(f);
        r.to_string_lossy().replace('\\', "/")
    }

    /// The macros of a generated project are built in here. One of another text is not run.
    fn macros(&self, all: &[PathBuf]) -> Result<()> {
        if self.structure_only {
            // The structure needs no macro: what a model reads is in its own text.
            return Ok(());
        }
        let mut all: Vec<PathBuf> = all.to_vec();
        files(&self.root.join("tests/generic"), &mut all)?;
        let known = [
            ekos_lakehouse_silver::SCHEMA_MACRO,
            ekos_lakehouse_silver::UNIQUE_COMBINATION,
            ekos_lakehouse_etl_dbt::orchestration::MACRO,
        ]
        .map(essence);
        for f in all.iter().filter(|f| has(f, "sql")) {
            let t = essence(&std::fs::read_to_string(f)?);
            ensure!(
                t.is_empty() || known.contains(&t),
                "{}: this runner has its own copies of the macros EKOS generates, and runs no other",
                self.rel(f)
            );
        }
        Ok(())
    }

    fn node(
        &mut self,
        kind: Kind,
        name: String,
        raw: String,
        path: String,
        defaults: &Value,
        props: &BTreeMap<String, (String, Value)>,
    ) -> Result<()> {
        let scope = Scope {
            vars: self.vars.clone(),
            this: "this".into(),
            placeholder_env: self.structure_only,
            ..Default::default()
        };
        let (_, used) = jinja::render(&raw, scope).with_context(|| path.clone())?;
        let mut config = self.defaults(defaults, &path, &name);
        let y = props
            .get(&name)
            .map(|(_, y)| y.clone())
            .unwrap_or(Value::Null);
        config.extend(object(&y["config"]));
        config.extend(used.config.clone());
        if let Some(k) = config.keys().find(|k| !CONFIGS.contains(&k.as_str())) {
            bail!("{path}: the config `{k}` is not supported");
        }
        let get = |k: &str| config.get(k).and_then(Value::as_str);
        // A model's `schema` is the whole name (`generate_schema_name`), and a snapshot's was once
        // called `target_schema`.
        let schema = get("schema")
            .or(get("target_schema"))
            .unwrap_or("silver_default");
        let alias = get("alias").unwrap_or(&name);
        let id = format!("{}.{}.{name}", kind.name(), self.name);
        if config.get("enabled") == Some(&Value::Bool(false)) {
            return Ok(());
        }
        let node = Node {
            id: id.clone(),
            schema: schema.trim().into(),
            alias: alias.trim().into(),
            kind,
            raw,
            path: path.clone(),
            description: text(&y["description"]),
            columns: list(&y["columns"]).iter().map(object).collect(),
            depends_on: edges(&used, &self.name),
            config,
            name,
        };
        ensure!(
            self.nodes.insert(id, node).is_none(),
            "{path}: there is another one of this name"
        );
        Ok(())
    }

    /// `dbt_project.yml`'s configs for a path: `+key` on the way down to it, the nearest last.
    fn defaults(&self, v: &Value, path: &str, name: &str) -> Map<String, Value> {
        let mut out = Map::new();
        let mut at = v;
        let dirs: Vec<&str> = path.split('/').skip(1).collect();
        let dirs = &dirs[..dirs.len().saturating_sub(1)];
        let way = std::iter::once(self.name.as_str())
            .chain(dirs.iter().copied())
            .chain([name]);
        let take = |at: &Value, out: &mut Map<String, Value>| {
            for (k, v) in at.as_object().into_iter().flatten() {
                if let Some(k) = k.strip_prefix('+') {
                    out.insert(k.into(), v.clone());
                }
            }
        };
        take(at, &mut out);
        for d in way {
            at = &at[d];
            take(at, &mut out);
        }
        out
    }

    fn source(&mut self, path: &str, s: &Value) -> Result<()> {
        let name = text(&s["name"]);
        let schema = s["schema"].as_str().unwrap_or(&name);
        for t in list(&s["tables"]) {
            let table = text(&t["name"]);
            let real = t["identifier"].as_str().unwrap_or(&table);
            let id = format!("source.{}.{name}.{table}", self.name);
            let of = (
                name.clone(),
                table.clone(),
                relation(schema, real),
                text(&t["description"]),
            );
            let was = self.sources.insert(id, of);
            ensure!(
                was.is_none(),
                "{path}: the source `{name}.{table}` is there twice"
            );
        }
        Ok(())
    }

    /// A `ref` may be to a snapshot; only now are all of them known.
    fn resolve(&mut self) -> Result<()> {
        let known: BTreeSet<String> = self
            .nodes
            .keys()
            .chain(self.sources.keys())
            .cloned()
            .collect();
        let p = &self.name;
        for n in self.nodes.values_mut() {
            for d in &mut n.depends_on {
                *d = found(d, &known, p).with_context(|| n.path.clone())?;
            }
        }
        Ok(())
    }

    fn known(&self) -> BTreeSet<String> {
        self.nodes
            .keys()
            .chain(self.sources.keys())
            .cloned()
            .collect()
    }

    fn tests_of(
        &mut self,
        path: &str,
        on: &str,
        id: &str,
        model: &str,
        y: &Value,
        prefix: &str,
    ) -> Result<()> {
        let of = |v: &Value| -> Vec<Value> {
            let t = if v["data_tests"].is_null() {
                &v["tests"]
            } else {
                &v["data_tests"]
            };
            list(t).to_vec()
        };
        let mut all: Vec<(Value, Option<(String, bool)>)> =
            of(y).into_iter().map(|t| (t, None)).collect();
        for c in list(&y["columns"]) {
            let quote = c["quote"] == Value::Bool(true);
            all.extend(
                of(c)
                    .into_iter()
                    .map(|t| (t, Some((text(&c["name"]), quote)))),
            );
        }
        for (t, column) in all {
            let t = self
                .test(path, on, id, model, &t, column, prefix)
                .with_context(|| format!("{path}: a test of {on}"))?;
            self.tests.extend(t);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn test(
        &self,
        path: &str,
        on: &str,
        id: &str,
        model: &str,
        t: &Value,
        column: Option<(String, bool)>,
        prefix: &str,
    ) -> Result<Option<Test>> {
        let (kind, body) = match t {
            Value::String(s) => (s.clone(), Map::new()),
            Value::Object(m) if m.len() == 1 => {
                let (k, v) = m.iter().next().context("a test has no name")?;
                (k.clone(), object(v))
            }
            _ => bail!("a test is a name, or a name with its arguments"),
        };
        let mut config = object(body.get("config").unwrap_or(&Value::Null));
        let mut args = object(body.get("arguments").unwrap_or(&Value::Null));
        let mut own_name = None;
        for (k, v) in body {
            match k.as_str() {
                "config" | "arguments" | "description" => {}
                "name" => own_name = Some(text(&v)),
                "severity" | "tags" | "enabled" | "where" | "limit" | "warn_if" | "error_if"
                | "fail_calc" | "store_failures" | "meta" => {
                    config.insert(k, v);
                }
                _ => {
                    args.insert(k, v);
                }
            }
        }
        if config.get("enabled") == Some(&Value::Bool(false)) {
            return Ok(None);
        }
        for k in config.keys() {
            ensure!(
                matches!(k.as_str(), "severity" | "tags" | "enabled" | "meta"),
                "the config `{k}` of a test is not supported"
            );
        }
        let severity = match config
            .get("severity")
            .map(text)
            .unwrap_or_default()
            .to_lowercase()
            .as_str()
        {
            "" | "error" => Severity::Error,
            "warn" => Severity::Warn,
            s => bail!("the severity `{s}`"),
        };
        let given: BTreeSet<String> = args.keys().cloned().collect();
        // dbt passes a quoted name quoted, and the test's name and hash have it so.
        let shown = column
            .as_ref()
            .map(|(c, q)| if *q { format!("\"{c}\"") } else { c.clone() });
        if let Some(c) = &shown {
            args.insert("column_name".into(), c.as_str().into());
        }
        let the_column = || -> Result<String> {
            Ok(column
                .as_ref()
                .context("this test is of a column")?
                .0
                .to_lowercase())
        };
        let mut depends = vec![id.to_string()];
        let takes = |names: &[&str]| -> Result<()> {
            match given.iter().find(|k| !names.contains(&k.as_str())) {
                Some(k) => bail!("the test `{kind}` has no argument `{k}`"),
                None => Ok(()),
            }
        };
        let what = match kind.as_str() {
            "not_null" => {
                takes(&[])?;
                TestKind::NotNull {
                    column: the_column()?,
                }
            }
            "unique" => {
                takes(&[])?;
                TestKind::Unique {
                    column: the_column()?,
                }
            }
            "ekos_unique_combination" => {
                takes(&["columns"])?;
                let c: Result<Vec<String>> = list(&args["columns"])
                    .iter()
                    .map(|c| column_name(&text(c)))
                    .collect();
                TestKind::UniqueCombination { columns: c? }
            }
            "accepted_values" => {
                takes(&["values", "quote"])?;
                TestKind::AcceptedValues {
                    column: the_column()?,
                    values: list(&args["values"]).iter().map(python_str).collect(),
                    quote: args.get("quote") != Some(&Value::Bool(false)),
                }
            }
            "relationships" => {
                takes(&["to", "field"])?;
                let scope = Scope {
                    vars: self.vars.clone(),
                    placeholder_env: self.structure_only,
                    ..Default::default()
                };
                let to = args.get("to").map(text).unwrap_or_default();
                let (_, used) = jinja::render(&format!("{{{{ {to} }}}}"), scope)?;
                let to = edges(&used, &self.name);
                let [to] = to.as_slice() else {
                    bail!("`to` is one ref or one source");
                };
                let to = found(to, &self.known(), &self.name)?;
                depends.insert(0, to.clone());
                TestKind::Relationships {
                    column: the_column()?,
                    field: column_name(&args.get("field").map(text).unwrap_or_default())?,
                    to,
                }
            }
            k => bail!("the test `{k}` is not one this runner has"),
        };
        depends.dedup();
        let name = own_name.unwrap_or_else(|| test_name(&format!("{prefix}{kind}"), on, &args));
        args.insert(
            "model".into(),
            format!("{{{{ get_where_subquery({model}) }}}}").into(),
        );
        let metadata = serde_json::json!({"name": kind, "namespace": null, "kwargs": args});
        let hash = md5(&format!("{name}{}", python_repr(&metadata)));
        Ok(Some(Test {
            id: format!("test.{}.{name}.{}", self.name, &hash[hash.len() - 10..]),
            name,
            kind: what,
            on: Some(id.into()),
            depends_on: depends,
            severity,
            config,
            metadata: Some(metadata),
            column: shown,
            path: path.into(),
        }))
    }

    fn query_test(&mut self, f: &Path) -> Result<()> {
        let path = self.rel(f);
        let raw = std::fs::read_to_string(f)?;
        let scope = Scope {
            vars: self.vars.clone(),
            placeholder_env: self.structure_only,
            ..Default::default()
        };
        let (_, used) = jinja::render(&raw, scope).with_context(|| path.clone())?;
        if let Some(k) = used
            .config
            .keys()
            .find(|k| !matches!(k.as_str(), "severity" | "tags" | "meta" | "enabled"))
        {
            bail!("{path}: the config `{k}` of a test is not supported");
        }
        if used.config.get("enabled") == Some(&Value::Bool(false)) {
            return Ok(());
        }
        let warn = used.config.get("severity").map(text).unwrap_or_default();
        let known = self.known();
        let depends: Result<Vec<String>> = edges(&used, &self.name)
            .iter()
            .map(|d| found(d, &known, &self.name).with_context(|| path.clone()))
            .collect();
        let name = f
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.tests.push(Test {
            id: format!("test.{}.{name}", self.name),
            name,
            kind: TestKind::Query { raw },
            on: None,
            depends_on: depends?,
            severity: if warn.eq_ignore_ascii_case("warn") {
                Severity::Warn
            } else {
                Severity::Error
            },
            config: used.config,
            metadata: None,
            column: None,
            path,
        });
        Ok(())
    }

    fn check(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        for t in &self.tests {
            ensure!(
                ids.insert(&t.id),
                "{}: the test `{}` is there twice",
                t.path,
                t.name
            );
        }
        let mut tables: BTreeMap<String, &str> = BTreeMap::new();
        for n in self.nodes.values() {
            if let Some(o) = tables.insert(n.relation(), &n.path) {
                bail!("{} and {o} both write {}", n.path, n.relation());
            }
        }
        // dbt refuses a circle too; here it would wait for ever.
        let mut done: BTreeSet<&str> = self.sources.keys().map(String::as_str).collect();
        let mut left: Vec<&Node> = self.nodes.values().collect();
        while !left.is_empty() {
            let (ready, wait): (Vec<&Node>, Vec<&Node>) = left
                .iter()
                .partition(|n| n.depends_on.iter().all(|d| done.contains(d.as_str())));
            if ready.is_empty() {
                let names: Vec<&str> = wait.iter().take(5).map(|n| n.name.as_str()).collect();
                bail!("models wait for each other: {}", names.join(", "));
            }
            done.extend(ready.iter().map(|n| n.id.as_str()));
            left = wait;
        }
        Ok(())
    }

    pub fn relations(&self) -> BTreeMap<String, String> {
        let r = self.nodes.values().map(|n| (n.name.clone(), n.relation()));
        r.collect()
    }

    pub fn source_relations(&self) -> BTreeMap<(String, String), String> {
        let s = self.sources.values();
        s.map(|(a, b, r, _)| ((a.clone(), b.clone()), r.clone()))
            .collect()
    }

    /// The relation of a node or a source.
    pub fn relation_of(&self, id: &str) -> Result<String> {
        if let Some(n) = self.nodes.get(id) {
            return Ok(n.relation());
        }
        let s = self.sources.get(id);
        s.map(|s| s.2.clone())
            .ok_or_else(|| anyhow!("{id} is not in the project"))
    }
}

fn has(f: &Path, ext: &str) -> bool {
    f.extension().is_some_and(|e| e == ext)
}

fn edges(u: &Used, project: &str) -> Vec<String> {
    let s = u
        .sources
        .iter()
        .map(|(a, b)| format!("source.{project}.{a}.{b}"));
    s.chain(u.refs.iter().map(|r| format!("model.{project}.{r}")))
        .collect()
}

/// An edge's real end: a `ref` is to a model or to a snapshot.
fn found(id: &str, known: &BTreeSet<String>, project: &str) -> Result<String> {
    if known.contains(id) {
        return Ok(id.into());
    }
    let model = format!("model.{project}.");
    if let Some(n) = id.strip_prefix(&model) {
        let s = format!("snapshot.{project}.{n}");
        if known.contains(&s) {
            return Ok(s);
        }
        bail!("ref('{n}'): the project has no such model, or it is disabled");
    }
    bail!("{id} is not declared")
}

/// `{% snapshot name %}…{% endsnapshot %}`.
fn blocks(raw: &str) -> Result<Vec<(String, String)>> {
    let mut out = vec![];
    let mut rest = raw;
    while let Some(i) = rest.find("{% snapshot ") {
        let after = &rest[i + "{% snapshot ".len()..];
        let (name, body) = after.split_once("%}").context("an open block")?;
        let (body, next) = body
            .split_once("{% endsnapshot %}")
            .context("a snapshot's block has no end")?;
        out.push((name.trim().to_string(), body.to_string()));
        rest = next;
    }
    // A file of comments alone is a snapshot the translator disabled (EKOS RFC 0204): dbt reads no snapshot from it.
    let only_comments = raw
        .lines()
        .all(|l| l.trim().is_empty() || l.trim_start().starts_with("--"));
    ensure!(
        !out.is_empty() || only_comments,
        "there is no snapshot in it"
    );
    Ok(out)
}

/// Every text in a YAML value that names the environment.
fn jinja_values(v: Value, placeholder: bool) -> Result<Value> {
    Ok(match v {
        Value::String(s) if s.contains("{{") => {
            Value::String(jinja::of_environment(&s, placeholder)?)
        }
        Value::Array(a) => Value::Array(
            a.into_iter()
                .map(|v| jinja_values(v, placeholder))
                .collect::<Result<_>>()?,
        ),
        Value::Object(m) => {
            let m: Result<Map<String, Value>> = m
                .into_iter()
                .map(|(k, v)| Ok((k, jinja_values(v, placeholder)?)))
                .collect();
            Value::Object(m?)
        }
        v => v,
    })
}
