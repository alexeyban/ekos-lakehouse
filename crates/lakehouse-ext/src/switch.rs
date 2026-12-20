//! `lakehouse switch`: the same project on the other engine (EKOS RFC 0308, P4.19). The plan and the Iceberg
//! tables stay; `ekos.toml`, the generated files and the SQL people wrote into the silver project change.
//!
//! The change is made on a clone of the pipeline repository first, and checked there. Without `--apply`
//! that is all: what is told is what would be done, not a description of it.

use crate::plan_cmd::{self, edited_files, files, read_manifest};
use crate::settings::{Engine, Settings};
use crate::sync::git;
use crate::{native, pentaho_cmd, talend_cmd};
use anyhow::{Context, Result, bail, ensure};
use ekos_lakehouse_bronze::plan::{GoldEngine, Plan, SilverEngine};
use ekos_lakehouse_gold::duckdb::DuckDbGold;
use ekos_lakehouse_lake_sql::project as dialect;
use ekos_lakehouse_silver::SilverSettings;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The commit a switch makes. Going back looks for it: what people wrote is taken from before it.
fn message(to: Engine) -> String {
    format!("lakehouse: switch to {}", to.name())
}

/// What a switch does, or did.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub to: String,
    pub applied: bool,
    /// Lines of `ekos.toml`, with `-` or `+`.
    pub config: Vec<String>,
    /// A `lake.toml` to be written: there is none yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lake_toml: Option<String>,
    /// Files of the pipeline repository: changed, added, removed.
    pub files: [usize; 3],
    /// Written by people, and put into the engine's SQL.
    pub translated: Vec<String>,
    /// The same, taken back from before the last switch.
    pub restored: Vec<String>,
    /// Marts to be built by DuckDB, each proposed again from its description.
    pub marts: Vec<String>,
    /// Iceberg tables `ekos-lake` reads now; `None` when it was not asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tables: Option<Tables>,
    /// Good to know.
    pub notes: Vec<String>,
    /// Nothing is done while there is one.
    pub blockers: Vec<String>,
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Tables {
    pub read: usize,
    /// Not loaded yet.
    pub absent: usize,
}

/// A repository built for one engine is not regenerated for the other by the way: SQL that people wrote and
/// marts of the old engine would stay in it, and some of it would run.
pub fn same_engine(deployed: &Plan, s: &Settings) -> Result<()> {
    let is = |native: bool| if native { "native" } else { "trino" };
    let (was, now) = (
        !deployed.settings.silver_engine.is_trino(),
        s.runs_on() == Engine::Native,
    );
    ensure!(
        was == now,
        "ekos.toml says {} and the pipeline repository is built for {}: take the setting back and run \
         `lakehouse switch {}`, which changes both",
        is(now),
        is(was),
        is(now)
    );
    Ok(())
}

/// `ekos.toml` with the engine named, and the settings gone that say it in other words.
pub fn config_text(text: &str, to: Engine) -> Result<String> {
    use toml_edit::{DocumentMut, Item, value};
    let mut doc: DocumentMut = text.parse().context("ekos.toml")?;
    let root = doc
        .get_mut("extensions")
        .and_then(|e| e.get_mut("lakehouse"))
        .and_then(Item::as_table_like_mut)
        .context("ekos.toml has no [extensions.lakehouse]")?;
    let gold_was = root
        .get("gold")
        .and_then(|g| g.get("engine"))
        .and_then(Item::as_str)
        .map(str::to_string);
    let native_was = root.get("engine").and_then(Item::as_str) == Some("native");
    root.insert("engine", value(to.name()));
    if let Some(n) = root.get_mut("native").and_then(Item::as_table_like_mut) {
        n.remove("enabled");
        n.remove("silver");
        if n.is_empty() {
            root.remove("native");
        }
    }
    let gold = match to {
        Engine::Native => gold_was.filter(|g| g == "trino").map(|_| "duckdb"),
        // The marts are DuckDB's, said or not, and stay: Trino's profile builds those too.
        Engine::Trino => (native_was && gold_was.is_none()).then_some("duckdb"),
    };
    if let Some(engine) = gold {
        if root.get("gold").is_none() {
            root.insert("gold", Item::Table(Default::default()));
        }
        let g = root.get_mut("gold").and_then(Item::as_table_like_mut);
        g.context("[extensions.lakehouse] `gold` is not a table")?
            .insert("engine", value(engine));
    }
    Ok(doc.to_string())
}

/// Lines only one of the two texts has, in their order.
fn changed_lines(old: &str, new: &str) -> Vec<String> {
    let only = |a: &str, b: &str, sign: char| -> Vec<String> {
        let mut left: Vec<&str> = b.lines().collect();
        let mut out = vec![];
        for l in a.lines().filter(|l| !l.trim().is_empty()) {
            match left.iter().position(|x| *x == l) {
                Some(i) => drop(left.remove(i)),
                None => out.push(format!("{sign} {l}")),
            }
        }
        out
    };
    let mut out = only(old, new, '-');
    out.extend(only(new, old, '+'));
    out
}

/// `lake.toml` for the catalog and the storage the project's settings name.
pub fn lake_toml(s: &Settings) -> String {
    use toml_edit::{DocumentMut, Item, Table, value};
    let g = s.duckdb_gold();
    let s3 = s.s3_url.as_deref().unwrap_or("http://127.0.0.1:58333");
    let realm = s.cdc.realm.as_deref().unwrap_or("POLARIS");
    let mut catalog = Table::new();
    catalog["kind"] = value("rest");
    catalog["uri"] = value(g.catalog_url);
    catalog["warehouse"] = value(g.warehouse);
    catalog["client-id-env"] = value(g.client_id_env);
    catalog["client-secret-env"] = value(g.client_secret_env);
    if !realm.is_empty() {
        catalog["scope"] = value("PRINCIPAL_ROLE:ALL");
        let mut headers = Table::new();
        headers["Polaris-Realm"] = value(realm);
        catalog["headers"] = Item::Table(headers);
    }
    let mut storage = Table::new();
    storage["endpoint"] = value(s3);
    storage["region"] = value(g.s3_region);
    storage["path-style"] = value(true);
    storage["access-key-env"] = value(g.s3_key_id_env);
    storage["secret-key-env"] = value(g.s3_secret_env);
    let mut doc = DocumentMut::new();
    doc["catalog"] = Item::Table(catalog);
    doc["storage"] = Item::Table(storage);
    format!(
        "# Where the tables are, for ekos-lake (docs/native-engine.md). Written by `lakehouse switch`; yours to edit.\n\
         # A secret is named by its environment variable, never written here.\n{doc}"
    )
}

/// Columns ekos-cdc's readers leave out, so that the table could not be loaded.
fn unread(plan: &Plan) -> Vec<String> {
    const TYPES: &[(&str, &[&str])] = &[
        (
            "mysql",
            &[
                "geometry",
                "point",
                "linestring",
                "polygon",
                "multipoint",
                "multilinestring",
                "multipolygon",
                "geomcollection",
                "geometrycollection",
            ],
        ),
        ("oracle", &["rowid", "urowid", "xmltype"]),
    ];
    let engine = plan.settings.source_engine.as_str();
    let Some((_, types)) = TYPES.iter().find(|(e, _)| *e == engine) else {
        return vec![];
    };
    let mut out = vec![];
    for t in &plan.tables {
        for c in &t.columns {
            let name = c.pg_type.split('(').next().unwrap_or_default().trim();
            if types.contains(&name.to_lowercase().as_str()) {
                out.push(format!("{}.{}.{} ({name})", t.schema, t.table, c.column));
            }
        }
    }
    out
}

/// The queries of the silver project on disk, by path in the repository. Macros are not queries.
fn queries(repo: &Path) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut dirs = vec![repo.join("dbt")];
    while let Some(d) = dirs.pop() {
        let Ok(all) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in all {
            let p = e?.path();
            let rel = p.strip_prefix(repo)?.to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                let skip = [
                    "dbt/target",
                    "dbt/logs",
                    "dbt/dbt_packages",
                    "dbt/macros",
                    "dbt/tests/generic",
                ];
                if !skip.contains(&rel.as_str()) {
                    dirs.push(p);
                }
            } else if rel.ends_with(".sql") {
                out.push(rel);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The deployed plan, for the engine: its tables are not touched.
fn plan_for(plan: &Plan, to: Engine) -> Plan {
    let mut p = plan.clone();
    if to == Engine::Native {
        p.settings.silver_engine = SilverEngine::Native;
        p.settings.gold_engine = GoldEngine::Duckdb;
    } else {
        p.settings.silver_engine = SilverEngine::Trino;
    }
    p
}

struct Convert<'a> {
    repo: &'a Path,
    plan: &'a Plan,
    silver: &'a SilverSettings,
    gold: &'a DuckDbGold,
    to: Engine,
}

const PROJECT: &str = "dbt/dbt_project.yml";

impl Convert<'_> {
    /// Changes the repository's files. Nothing is committed; a blocker leaves them half changed, which is
    /// why this runs on a clone first.
    fn run(&self, r: &mut Report) -> Result<()> {
        let plan = plan_for(self.plan, self.to);
        let (generated, _) = files(&plan, self.silver, self.gold)?;
        let edited: BTreeSet<String> = edited_files(self.repo).into_iter().collect();
        for f in &edited {
            let used = f.starts_with("dbt/") || f.starts_with("gold-duckdb/");
            if f.starts_with("dagster/") || (!used && self.to == Engine::Native) {
                r.blockers.push(format!(
                    "{f} is edited by hand, and {} would not use the edit: take it back first",
                    self.to.name()
                ));
            }
        }
        let known = read_manifest(self.repo);
        // Not the generator's to write: a person's file, or a generated one that a person changed.
        let own = |f: &String| {
            edited.contains(f) || !(generated.contains_key(f) || known.contains_key(f))
        };
        let mut theirs: Vec<String> = queries(self.repo)?.into_iter().filter(own).collect();
        if edited.contains(PROJECT) {
            theirs.push(PROJECT.into());
        }
        match self.to {
            Engine::Native => self.translate(theirs, r)?,
            Engine::Trino => self.take_back(theirs, r)?,
        }
        plan_cmd::write(&plan, self.silver, self.gold, self.repo)?;
        Ok(())
    }

    fn translate(&self, theirs: Vec<String>, r: &mut Report) -> Result<()> {
        let etl = |f: &String| pentaho_cmd::is_pentaho_path(f) || talend_cmd::is_talend_path(f);
        let packages = theirs.iter().filter(|f| etl(f)).count();
        if packages > 0 || self.repo.join("dagster/etl.py").is_file() {
            r.blockers.push(format!(
                "translated Pentaho or Talend packages ({packages} models) are not run by the native engine yet"
            ));
        }
        let mut gone: BTreeSet<String> = BTreeSet::new();
        for f in &theirs {
            let mart = f
                .strip_prefix("dbt/models/gold/gold__")
                .and_then(|m| m.strip_suffix(".sql"));
            let Some(mart) = mart else { continue };
            if !self.repo.join(format!("marts/{mart}.md")).is_file() {
                r.blockers.push(format!(
                    "{f} has no description marts/{mart}.md to propose it again from, for DuckDB"
                ));
                continue;
            }
            let test = format!("dbt/tests/gold/gold__{mart}__");
            gone.extend(theirs.iter().filter(|t| t.starts_with(&test)).cloned());
            gone.insert(f.clone());
            let yml = format!("dbt/models/gold/_gold__{mart}.yml");
            if self.repo.join(&yml).is_file() {
                gone.insert(yml);
            }
            r.marts.push(mart.to_string());
        }
        for f in &gone {
            std::fs::remove_file(self.repo.join(f)).with_context(|| f.clone())?;
        }
        for f in theirs.into_iter().filter(|f| !gone.contains(f) && !etl(f)) {
            let path = self.repo.join(&f);
            let text = std::fs::read_to_string(&path).with_context(|| f.clone())?;
            let inside = f.trim_start_matches("dbt/").to_string();
            let one = BTreeMap::from([(inside.clone(), text.clone())]);
            let (new, left) = dialect::files(&one);
            match (new.get(&inside), left.first()) {
                (Some(t), None) => {
                    if *t != text {
                        std::fs::write(&path, t)?;
                    }
                    r.translated.push(f);
                }
                (_, why) => {
                    let why = why.map(|(_, w)| w.to_string()).unwrap_or_default();
                    r.blockers.push(format!("{f} has no native form: {why}"));
                }
            }
        }
        Ok(())
    }

    /// Native SQL is not translated back: what people wrote is as it was before the switch to native, when
    /// they have not changed it since.
    fn take_back(&self, mut theirs: Vec<String>, r: &mut Report) -> Result<()> {
        let pattern = format!("^{}$", message(Engine::Native));
        let at =
            git(self.repo, &["log", "-1", "--format=%H", "--grep", &pattern]).unwrap_or_default();
        if !at.is_empty() {
            // An edit whose native form is the generated text does not look like one any more.
            let was = changed_by_people(self.repo, &format!("{at}^"))?;
            let now = was.into_iter().filter(|f| self.repo.join(f).is_file());
            theirs.extend(now);
            theirs.sort();
            theirs.dedup();
        }
        for f in theirs {
            let same = !at.is_empty()
                && git(self.repo, &["diff", "--quiet", &at, "HEAD", "--", &f]).is_ok();
            let before = same
                .then(|| content(self.repo, &format!("{at}^:{f}")))
                .flatten();
            match before {
                Some(text) => {
                    std::fs::write(self.repo.join(&f), text)?;
                    r.restored.push(f);
                }
                None => r.blockers.push(format!(
                    "{f} is written for ekos-lake, with nothing from before to go back to: write it for Trino or remove it"
                )),
            }
        }
        Ok(())
    }
}

/// The silver project's queries that are not as they were generated, in an earlier commit.
fn changed_by_people(repo: &Path, commit: &str) -> Result<Vec<String>> {
    let manifest: BTreeMap<String, String> =
        content(repo, &format!("{commit}:{}", plan_cmd::MANIFEST))
            .and_then(|t| serde_json::from_slice(&t).ok())
            .unwrap_or_default();
    let all = git(repo, &["ls-tree", "-r", "--name-only", commit, "dbt/"])?;
    let mut out = vec![];
    for f in all.lines() {
        let query = f.ends_with(".sql") && !f.starts_with("dbt/macros/") || f == PROJECT;
        let Some(hash) = manifest.get(f).filter(|_| query) else {
            continue;
        };
        let text = content(repo, &format!("{commit}:{f}")).unwrap_or_default();
        if &plan_cmd::sha256(&String::from_utf8_lossy(&text)) != hash {
            out.push(f.to_string());
        }
    }
    Ok(out)
}

/// A file as a commit has it, byte for byte.
fn content(repo: &Path, what: &str) -> Option<Vec<u8>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["show", what])
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// `[changed, added, removed]` against the last commit.
fn counted(repo: &Path) -> Result<[usize; 3]> {
    git(repo, &["add", "-A"])?;
    let out = git(
        repo,
        &["diff", "--cached", "--name-status", "--no-renames", "HEAD"],
    )?;
    let n = |c: char| out.lines().filter(|l| l.starts_with(c)).count();
    Ok([n('M'), n('A'), n('D')])
}

/// The project as it is, and where its parts are.
pub struct Switch<'a> {
    pub to: Engine,
    pub config_path: PathBuf,
    /// The project's directory: what `lake.toml` is relative to.
    pub base: PathBuf,
    pub repo: PathBuf,
    pub plan: &'a Plan,
    pub silver: &'a SilverSettings,
    pub settings: &'a Settings,
    /// Reads settings out of a configuration's text.
    pub read: &'a (dyn Fn(&str) -> Result<Settings> + Sync),
    pub redaction: &'a ekos_common::redaction::RedactionConfig,
}

impl Switch<'_> {
    /// What would be done, made and checked beside the project; then done, when `apply` and nothing stands
    /// in the way.
    pub fn run(&self, apply: bool) -> Result<Report> {
        let mut r = Report {
            to: self.to.name().into(),
            ..Default::default()
        };
        if self.settings.runs_on() == self.to {
            bail!("the project runs on {} already", self.to.name());
        }
        same_engine(self.plan, self.settings)?;
        ensure!(
            self.repo.join(".git").exists(),
            "{} is not a git repository of its own: a switch is one commit there, and is tried on a clone of it",
            self.repo.display()
        );
        let old = std::fs::read_to_string(&self.config_path)
            .with_context(|| self.config_path.display().to_string())?;
        let new = config_text(&old, self.to)?;
        r.config = changed_lines(&old, &new);
        let mut settings = (self.read)(&new)?;
        settings.native.base.clone_from(&self.base);

        let dir = tempfile::tempdir()?;
        let lake = settings.native.config();
        if self.to == Engine::Native && !lake.is_file() {
            let text = lake_toml(&settings);
            let beside = dir.path().join("lake.toml");
            std::fs::write(&beside, &text)?;
            settings.native.config = Some(beside.display().to_string());
            r.lake_toml = Some(text);
        }
        if !git(&self.repo, &["status", "--porcelain"])?.is_empty() {
            r.blockers.push(format!(
                "{} has changes that are not committed",
                self.repo.display()
            ));
        }
        for b in git(
            &self.repo,
            &[
                "branch",
                "--no-merged",
                "HEAD",
                "--list",
                "--format=%(refname:short)",
                "ekos/gold/*",
            ],
        )?
        .lines()
        {
            r.blockers.push(format!(
                "the proposal {b} is written for the engine of now: merge it or delete it first"
            ));
        }

        let trial = dir.path().join("pipeline");
        git(
            &self.repo,
            &[
                "clone",
                "-q",
                "--shared",
                ".",
                trial.to_str().context("a path that is not UTF-8")?,
            ],
        )?;
        let gold = settings.duckdb_gold();
        self.convert(&trial, &gold).run(&mut r)?;
        r.files = counted(&trial)?;
        match self.to {
            Engine::Native => self.check_native(&settings, &trial, &mut r)?,
            Engine::Trino => {
                if settings.trino_connection().is_err() {
                    r.blockers
                        .push("`trino-url` is not set in [extensions.lakehouse]".into());
                } else if let Err(e) = settings
                    .bronze_reader()
                    .and_then(|t| Ok(t.query("SELECT 1")?))
                {
                    r.blockers.push(format!("Trino does not answer: {e:#}"));
                }
            }
        }
        if !apply || !r.blockers.is_empty() {
            return Ok(r);
        }
        let written = r.lake_toml.clone().map(|text| (lake, text));
        self.apply(&old, &new, written, &gold)?;
        r.applied = true;
        Ok(r)
    }

    fn convert<'b>(&'b self, repo: &'b Path, gold: &'b DuckDbGold) -> Convert<'b> {
        Convert {
            repo,
            plan: self.plan,
            silver: self.silver,
            gold,
            to: self.to,
        }
    }

    /// All of it, or nothing: the repository had no change of its own, so git undoes what was begun.
    fn apply(
        &self,
        old: &str,
        new: &str,
        lake: Option<(PathBuf, String)>,
        gold: &DuckDbGold,
    ) -> Result<()> {
        let _turn = native::turn(&self.repo, true)?;
        let done = (|| {
            if let Some((path, text)) = &lake {
                std::fs::write(path, text).with_context(|| path.display().to_string())?;
            }
            std::fs::write(&self.config_path, new)?;
            let mut again = Report::default();
            self.convert(&self.repo, gold).run(&mut again)?;
            ensure!(again.blockers.is_empty(), "{}", again.blockers.join("; "));
            crate::sync::commit_all_pub(&self.repo, &message(self.to))
        })();
        let Err(e) = done else { return Ok(()) };
        std::fs::write(&self.config_path, old)?;
        if let Some((path, _)) = &lake {
            let _ = std::fs::remove_file(path);
        }
        git(&self.repo, &["reset", "-q", "--hard", "HEAD"])?;
        git(&self.repo, &["clean", "-q", "-fd"])?;
        Err(e.context("not switched; ekos.toml and the repository are as they were"))
    }

    fn check_native(&self, s: &Settings, trial: &Path, r: &mut Report) -> Result<()> {
        if let Err(e) = native::source_properties(s, false) {
            r.blockers.push(format!("{e:#}"));
        }
        let columns = unread(self.plan);
        if !columns.is_empty() {
            r.blockers.push(format!(
                "ekos-lake has no reader for these columns, and their tables would not load: {}",
                columns.join(", ")
            ));
        }
        if !ekos_lakehouse_bronze::cdc::tables(self.plan).is_empty() {
            r.notes.push(
                "`lakehouse cdc run` still makes its tables ready through Trino: keep Trino for it"
                    .into(),
            );
        }
        let nodes = match native::nodes(s, trial) {
            Ok(n) => n,
            Err(e) => {
                r.blockers.push(format!("{e:#}"));
                return Ok(());
            }
        };
        let mut names: Vec<String> = self.plan.tables.iter().map(native::lake_name).collect();
        names.extend(
            nodes
                .iter()
                .filter_map(|n| n["table"].as_str().map(str::to_string)),
        );
        match native::readable(s, &names) {
            Ok((tables, bad)) => {
                for (t, why) in bad {
                    r.blockers
                        .push(format!("ekos-lake does not read {t}: {why}"));
                }
                r.tables = Some(tables);
            }
            Err(e) => r
                .blockers
                .push(format!("ekos-lake does not open the lake: {e:#}")),
        }
        // Planned without Trino, the source must look the same, or the next sync finds changes nobody made.
        match plan_cmd::build_plan(s, self.redaction) {
            Ok(live) => {
                let differ = differing(self.plan, &live);
                if !differ.is_empty() {
                    r.notes.push(format!(
                        "the source is not as it was when the plan was deployed, and the next `lakehouse sync` will say how: {}",
                        differ.join(", ")
                    ));
                }
            }
            Err(e) => r
                .blockers
                .push(format!("the source is not read without Trino: {e:#}")),
        }
        Ok(())
    }
}

/// Tables of both plans whose columns have another landing. What is measured (a NUMBER's scale) may move
/// with the data, but then it moves on Trino too.
fn differing(deployed: &Plan, live: &Plan) -> Vec<String> {
    let mut out = vec![];
    for t in &deployed.tables {
        let now = live
            .tables
            .iter()
            .find(|l| (&l.schema, &l.table) == (&t.schema, &t.table));
        if now.is_none_or(|l| l.columns != t.columns) {
            out.push(format!("{}.{}", t.schema, t.table));
        }
    }
    out
}

/// For a person.
pub fn render(r: &Report) -> String {
    let mut out = String::new();
    let mut list = |title: &str, items: &[String]| {
        if !items.is_empty() {
            out.push_str(&format!("{title}\n"));
            for i in items {
                out.push_str(&format!("    {i}\n"));
            }
        }
    };
    list("ekos.toml", &r.config);
    if let Some(t) = &r.lake_toml {
        let lines: Vec<String> = t.lines().map(str::to_string).collect();
        list("lake.toml, new", &lines);
    }
    let [changed, added, removed] = r.files;
    list(
        "pipeline repository",
        &[format!(
            "{changed} files changed, {added} added, {removed} removed"
        )],
    );
    list("written by people, put into native SQL", &r.translated);
    list(
        "written by people, as before the switch to native",
        &r.restored,
    );
    list("marts to propose again for DuckDB", &r.marts);
    if let Some(t) = &r.tables {
        list(
            "tables ekos-lake reads",
            &[format!("{} read, {} not loaded yet", t.read, t.absent)],
        );
    }
    list("note", &r.notes);
    list("in the way", &r.blockers);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_lakehouse_bronze::model::{SourceColumn, SourceTable, TypeKind};

    const CONFIG: &str = "# Ours.\n[extensions.lakehouse]\ntrino-url = \"http://t\"  # the old one\n\n\
                          [extensions.lakehouse.gold]\nengine = \"trino\"\n\n[observe]\npaths = [\".\"]\n";

    #[test]
    fn the_configuration_keeps_all_but_the_engine() {
        let n = config_text(CONFIG, Engine::Native).unwrap();
        assert_eq!(
            changed_lines(CONFIG, &n),
            [
                "- engine = \"trino\"",
                "+ engine = \"native\"",
                "+ engine = \"duckdb\""
            ]
        );
        assert!(n.contains("# Ours.") && n.contains("# the old one"), "{n}");
        // Back: the marts stay DuckDB's.
        let t = config_text(&n, Engine::Trino).unwrap();
        assert!(
            t.contains("engine = \"trino\"\n") && t.contains("engine = \"duckdb\""),
            "{t}"
        );
        // In other words before, and with no word for gold.
        let flags = "[extensions.lakehouse.native]\nenabled = true\nprogram = \"/opt/ekos-lake\"\n";
        let n = config_text(flags, Engine::Native).unwrap();
        assert!(
            !n.contains("enabled") && n.contains("/opt/ekos-lake"),
            "{n}"
        );
        let t = config_text(
            "[extensions.lakehouse]\nengine = \"native\"\n",
            Engine::Trino,
        )
        .unwrap();
        assert!(
            t.contains("[extensions.lakehouse.gold]\nengine = \"duckdb\""),
            "{t}"
        );
        assert!(config_text("[observe]\npaths = []\n", Engine::Native).is_err());
    }

    #[test]
    fn lake_toml_names_variables_and_is_read_by_the_engine_s_rules() {
        let t = lake_toml(&Settings::default());
        let v: toml::Value = toml::from_str(&t).unwrap();
        assert_eq!(v["catalog"]["kind"].as_str(), Some("rest"));
        assert_eq!(
            v["catalog"]["headers"]["Polaris-Realm"].as_str(),
            Some("POLARIS")
        );
        assert_eq!(
            v["storage"]["secret-key-env"].as_str(),
            Some("AWS_SECRET_ACCESS_KEY")
        );
    }

    fn table(name: &str) -> SourceTable {
        let col = |name: &str, t: &str, trino: &str, n: i32| SourceColumn {
            name: name.into(),
            pg_type: t.into(),
            kind: TypeKind::Base,
            not_null: n == 1,
            trino_type: Some(trino.into()),
            numeric_used: None,
            comment: None,
            enum_labels: vec![],
            pii_candidate: None,
            infinite_values: None,
            attnum: n,
            has_default: false,
        };
        SourceTable {
            schema: "public".into(),
            name: name.into(),
            oid: 1,
            columns: vec![
                col("id", "integer", "integer", 1),
                col("note", "text", "varchar", 2),
            ],
            primary_key: vec!["id".into()],
            row_estimate: 1,
            update_triggers: vec![],
            foreign_keys: vec![],
            comment: None,
        }
    }

    struct Repo {
        dir: tempfile::TempDir,
        plan: Plan,
    }

    impl Repo {
        /// A repository generated for Trino, as a project has it.
        fn new() -> Repo {
            let dir = tempfile::tempdir().unwrap();
            let plan = ekos_lakehouse_bronze::plan(&[table("a"), table("b")], &Default::default());
            let r = Repo { dir, plan };
            plan_cmd::write(&r.plan, &Default::default(), &Default::default(), r.path()).unwrap();
            crate::sync::commit_generated(r.path(), "lakehouse: generate").unwrap();
            r
        }
        fn path(&self) -> &Path {
            self.dir.path()
        }
        fn write(&self, f: &str, text: &str) {
            let p = self.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
            crate::sync::commit_all_pub(self.path(), "by hand").unwrap();
        }
        fn read(&self, f: &str) -> String {
            std::fs::read_to_string(self.path().join(f)).unwrap()
        }
        fn to(&self, to: Engine) -> Report {
            let mut r = Report::default();
            let c = Convert {
                repo: self.path(),
                plan: &plan_cmd::read_lock(self.path()).unwrap(),
                silver: &Default::default(),
                gold: &Default::default(),
                to,
            };
            c.run(&mut r).unwrap();
            if r.blockers.is_empty() {
                crate::sync::commit_all_pub(self.path(), &message(to)).unwrap();
            } else {
                git(self.path(), &["reset", "-q", "--hard", "HEAD"]).unwrap();
                git(self.path(), &["clean", "-q", "-fd"]).unwrap();
            }
            r
        }
    }

    const MODEL: &str = "dbt/models/silver/public/public__a.sql";

    /// There and back leaves what was there, with what people wrote, and a native project has no Trino in it.
    #[test]
    fn people_s_sql_goes_there_and_comes_back() {
        let r = Repo::new();
        let generated = r.read(MODEL);
        let edited = format!("{generated}-- note: 1.50 is the rate\n");
        r.write(MODEL, &edited);
        let own = "select id, round(id / 3) as third from {{ ref('public__a') }}\n";
        r.write("dbt/models/ours/mine.sql", own);
        let before = git(r.path(), &["rev-parse", "HEAD^{tree}"]).unwrap();

        let n = r.to(Engine::Native);
        assert!(n.blockers.is_empty(), "{:?}", n.blockers);
        assert_eq!(n.translated, ["dbt/models/ours/mine.sql", MODEL]);
        assert!(r.read("dbt/models/ours/mine.sql").contains("ekos_div"));
        assert!(r.read("dbt/dbt_project.yml").contains("profile: ekos_lake"));
        assert!(r.read("dagster/definitions.py").contains("load_bronze"));
        assert!(!r.path().join("dbt/profiles.yml").exists());

        let t = r.to(Engine::Trino);
        assert!(t.blockers.is_empty(), "{:?}", t.blockers);
        assert_eq!(t.restored, ["dbt/models/ours/mine.sql", MODEL]);
        assert_eq!(
            (r.read(MODEL), r.read("dbt/models/ours/mine.sql").as_str()),
            (edited, own)
        );
        // Only gold's engine is another: its marts stay with DuckDB.
        let left = git(r.path(), &["diff", "--name-only", &before, "HEAD"]).unwrap();
        for f in left.lines() {
            let of_gold = f.starts_with("gold-duckdb/");
            let says_gold = [
                "lakehouse.lock.json",
                "dagster/definitions.py",
                ".generated.json",
            ];
            assert!(of_gold || says_gold.contains(&f), "{f}");
        }
    }

    #[test]
    fn native_sql_written_since_is_not_lost_on_the_way_back() {
        let r = Repo::new();
        assert!(r.to(Engine::Native).blockers.is_empty());
        r.write("dbt/models/ours/new.sql", "select 1 as one\n");
        let t = r.to(Engine::Trino);
        assert_eq!(t.blockers.len(), 1, "{:?}", t.blockers);
        assert!(t.blockers[0].starts_with("dbt/models/ours/new.sql is written for ekos-lake"));
        assert_eq!(r.read("dbt/models/ours/new.sql"), "select 1 as one\n");
    }

    #[test]
    fn what_cannot_go_is_named() {
        let r = Repo::new();
        r.write("dbt/models/gold/gold__sales.sql", "select 1 as n\n");
        r.write(
            "dbt/models/ours/odd.sql",
            "select * from unnest(sequence(1, 3)) as t(n)\n",
        );
        let load = r.read("bronze/public/b/load.sql");
        r.write("bronze/public/b/load.sql", &format!("{load}-- mine\n"));
        r.write("dbt/models/silver/pentaho/p/x.sql", "select 1 as n\n");
        let mut b = r.to(Engine::Native).blockers;
        b.sort();
        assert_eq!(b.len(), 4, "{b:?}");
        assert!(b[0].starts_with("bronze/public/b/load.sql is edited by hand"));
        assert!(b[1].contains("no description marts/sales.md"));
        assert!(b[2].starts_with("dbt/models/ours/odd.sql has no native form"));
        assert!(b[3].starts_with("translated Pentaho or Talend packages (1 models)"));

        // With its description a mart goes, and what was generated of it.
        let r = Repo::new();
        r.write("marts/sales.md", "---\nmart: sales\n---\n");
        r.write("dbt/models/gold/gold__sales.sql", "select 1 as n\n");
        r.write("dbt/models/gold/_gold__sales.yml", "version: 2\n");
        r.write(
            "dbt/tests/gold/gold__sales__n_reconciles.sql",
            "select 1 as n\n",
        );
        let n = r.to(Engine::Native);
        assert_eq!((n.marts, n.blockers), (vec!["sales".to_string()], vec![]));
        assert!(
            queries(r.path())
                .unwrap()
                .iter()
                .all(|q| !q.contains("gold"))
        );
    }

    #[test]
    fn a_repository_is_not_regenerated_for_the_other_engine() {
        let r = Repo::new();
        let native = Settings {
            native: crate::settings::NativeSettings {
                enabled: true,
                silver: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(same_engine(&r.plan, &Settings::default()).is_ok());
        let e = same_engine(&r.plan, &native).unwrap_err().to_string();
        assert!(e.contains("lakehouse switch native"), "{e}");
    }

    #[test]
    fn columns_without_a_reader_are_found() {
        let mut p = ekos_lakehouse_bronze::plan(&[table("a")], &Default::default());
        assert!(unread(&p).is_empty());
        p.settings.source_engine = ekos_lakehouse_bronze::SourceEngine::MYSQL;
        p.tables[0].columns[1].pg_type = "POINT".into();
        assert_eq!(unread(&p), ["public.a.note (POINT)"]);
    }
}
