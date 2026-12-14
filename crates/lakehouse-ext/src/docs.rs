//! EKOS RFC 0230: step 2 — the project's documentation, generated and published to the
//! documentation store the project names.
//!
//! EKOS RFC 0292: the documentation is one tree (`ekos docs generate --layout data-project`): the
//! source estate, plus lakehouse-docs' pages once the pipeline repository exists. lakehouse-docs is
//! compiled into the binary like the publishers, written to the state directory and run into a
//! staging directory, which the composer takes as `--include lakehouse-docs=<dir>`.
//!
//! The publishers are lakehouse-docs' (RFC 0208), compiled into the binary and written to the
//! state directory before each run, so an installed binary carries the version it was built with.
//! Credentials stay in the environment: each publisher reads its own variables.

use ekos::extension::CommandContext;
use ekos_compiler_core::TwinPublish;
use ekos_semantic::workflow::{Step, StepState};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The publishers, as lakehouse-docs ships them.
pub const PUBLISHERS: &[(&str, &str)] = &[
    (
        "wiki_common.py",
        include_str!("../../../tools/lakehouse-docs/publish/wiki_common.py"),
    ),
    (
        "publish_github_wiki.py",
        include_str!("../../../tools/lakehouse-docs/publish/publish_github_wiki.py"),
    ),
    (
        "publish_azure_devops_wiki.py",
        include_str!("../../../tools/lakehouse-docs/publish/publish_azure_devops_wiki.py"),
    ),
    (
        "publish_confluence.py",
        include_str!("../../../tools/lakehouse-docs/publish/publish_confluence.py"),
    ),
];

/// lakehouse-docs' generator package (RFC 0208), as this binary was built with it.
pub const GENERATOR: &[(&str, &str)] = &[
    (
        "__init__.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/__init__.py"),
    ),
    (
        "__main__.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/__main__.py"),
    ),
    (
        "collect.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/collect.py"),
    ),
    (
        "config.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/config.py"),
    ),
    (
        "generate.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/generate.py"),
    ),
    (
        "governance.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/governance.py"),
    ),
    (
        "ids.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/ids.py"),
    ),
    (
        "lineage.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/lineage.py"),
    ),
    (
        "md.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/md.py"),
    ),
    (
        "models.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/models.py"),
    ),
    (
        "pages.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/pages.py"),
    ),
    (
        "project.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/project.py"),
    ),
    (
        "solution.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/solution.py"),
    ),
    (
        "twin.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/twin.py"),
    ),
    (
        "specs.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/specs.py"),
    ),
    (
        "steps.py",
        include_str!("../../../tools/lakehouse-docs/lakehouse_docs/steps.py"),
    ),
];

/// The modules lakehouse-docs imports beyond the standard library (`tomllib` needs Python 3.11).
const GENERATOR_MODULES: &[&str] = &["yaml", "sqlglot", "tomllib"];

/// Where `ekos docs generate --layout estate` records its latest run (EKOS RFC 0218); read for a
/// project whose last generation predates the data-project layout.
pub const ESTATE_RECORD: &str = "docs/estate.json";

/// `[extensions.lakehouse.docs]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct DocsSettings {
    /// Relative to the project directory. Default `docs/estate` (the directory step 2 always
    /// wrote; the composed tree replaces the estate pages there).
    pub output: Option<String>,
    /// EKOS RFC 0292 profile level: `auto` (default), `must`, `should` or `enterprise`.
    pub profile: Option<String>,
    pub target: Option<Target>,
    /// The interpreter that runs the publisher. Default `python3`.
    pub python: Option<String>,
    // github
    pub repo: Option<String>,
    pub host: Option<String>,
    pub prefix: Option<String>,
    /// `replace` (the publisher's default: the wiki's `_Sidebar.md` becomes this tree) or `keep`
    /// (leave a sidebar the wiki already has).
    pub sidebar: Option<String>,
    // azure-devops
    pub org_url: Option<String>,
    pub project: Option<String>,
    pub wiki: Option<String>,
    pub root_path: Option<String>,
    // confluence
    pub space: Option<String>,
    pub parent_id: Option<String>,
    pub title_prefix: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    Github,
    AzureDevops,
    Confluence,
}

impl Target {
    pub fn name(self) -> &'static str {
        match self {
            Target::Github => "github",
            Target::AzureDevops => "azure-devops",
            Target::Confluence => "confluence",
        }
    }

    fn script(self) -> &'static str {
        match self {
            Target::Github => "publish_github_wiki.py",
            Target::AzureDevops => "publish_azure_devops_wiki.py",
            Target::Confluence => "publish_confluence.py",
        }
    }

    /// The Python modules its publisher imports beyond the standard library.
    fn modules(self) -> &'static [&'static str] {
        match self {
            Target::Github => &["yaml"],
            Target::AzureDevops => &["yaml", "requests"],
            Target::Confluence => &["yaml", "requests", "markdown"],
        }
    }

    /// The variables its publisher reads its credentials from (names only).
    fn credentials(self) -> &'static str {
        match self {
            Target::Github => "GITHUB_TOKEN",
            Target::AzureDevops => "AZDO_PAT",
            Target::Confluence => {
                "CONFLUENCE_URL with CONFLUENCE_PAT, or CONFLUENCE_USER and CONFLUENCE_API_TOKEN"
            }
        }
    }
}

/// Pure: the publisher script and its arguments for `docs`, or what is missing.
pub fn publisher_args(
    s: &DocsSettings,
    docs: &Path,
    dry_run: bool,
    twin: Option<TwinPublish>,
) -> anyhow::Result<(&'static str, Vec<String>)> {
    let Some(target) = s.target else {
        anyhow::bail!(
            "no documentation store: set `target` (github, azure-devops or confluence) in \
             [extensions.lakehouse.docs]"
        );
    };
    let mut args = vec!["--docs".to_string(), docs.display().to_string()];
    let mut missing = Vec::new();
    let mut need = |key: &str, flag: &str, v: &Option<String>| match v {
        Some(v) if !v.trim().is_empty() => args.extend([flag.to_string(), v.clone()]),
        _ => missing.push(key.to_string()),
    };
    match target {
        Target::Github => need("repo", "--repo", &s.repo),
        Target::AzureDevops => {
            need("org-url", "--org-url", &s.org_url);
            need("project", "--project", &s.project);
            need("wiki", "--wiki", &s.wiki);
        }
        Target::Confluence => need("space", "--space", &s.space),
    }
    if !missing.is_empty() {
        anyhow::bail!(
            "{} needs {} in [extensions.lakehouse.docs]",
            target.name(),
            missing.join(", ")
        );
    }
    let optional = [
        ("--host", &s.host, Target::Github),
        ("--prefix", &s.prefix, Target::Github),
        ("--sidebar", &s.sidebar, Target::Github),
        ("--root-path", &s.root_path, Target::AzureDevops),
        ("--parent-id", &s.parent_id, Target::Confluence),
        ("--title-prefix", &s.title_prefix, Target::Confluence),
    ];
    for (flag, v, t) in optional {
        if let (true, Some(v)) = (t == target, v) {
            args.extend([flag.to_string(), v.clone()]);
        }
    }
    // EKOS RFC 0297: the twin reaches a wiki only when `[docs.twin] publish` says so.
    let attach = twin.is_some_and(TwinPublish::to_wiki);
    args.extend([
        "--twin".into(),
        if attach { "attach" } else { "skip" }.into(),
    ]);
    if dry_run {
        args.push("--dry-run".into());
    }
    Ok((target.script(), args))
}

/// Pure: where a publish goes, in words.
pub fn destination(s: &DocsSettings) -> Option<String> {
    let t = s.target?;
    Some(match t {
        Target::Github => format!(
            "{}/{}/wiki{}",
            s.host
                .as_deref()
                .unwrap_or("https://github.com")
                .trim_end_matches('/'),
            s.repo.as_deref().unwrap_or("?"),
            s.prefix
                .as_deref()
                .map(|p| format!(" (pages prefixed {p})"))
                .unwrap_or_default()
        ),
        Target::AzureDevops => format!(
            "{}/{}/_wiki/wikis/{}{}",
            s.org_url.as_deref().unwrap_or("?").trim_end_matches('/'),
            s.project.as_deref().unwrap_or("?"),
            s.wiki.as_deref().unwrap_or("?"),
            s.root_path.as_deref().unwrap_or("")
        ),
        Target::Confluence => format!(
            "Confluence space {}{}",
            s.space.as_deref().unwrap_or("?"),
            s.parent_id
                .as_deref()
                .map(|p| format!(", under page {p}"))
                .unwrap_or_default()
        ),
    })
}

/// One publish or dry run, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Published {
    pub target: String,
    pub destination: String,
    pub at: String,
    pub dry_run: bool,
    pub ok: bool,
    /// The generation it published (the estate record's `at`).
    pub generated_at: String,
    pub pages: u64,
    /// The publisher's last line.
    pub summary: String,
}

/// Pure: step 2 from the latest generation and the latest real publish.
pub fn step(record: Option<&Value>, published: Option<&Published>) -> Step {
    let Some(r) = record else {
        return Step::new(
            2,
            StepState::Todo,
            "generate the documentation: Generate on the Documentation page, or \
             `lakehouse docs generate`",
        );
    };
    let pages = r["pages"].as_u64().unwrap_or(0);
    let at = r["at"].as_str().unwrap_or("?");
    match published {
        Some(p) if p.ok && !p.dry_run && p.generated_at == at => Step::new(
            2,
            StepState::Done,
            format!(
                "{pages} page(s) generated {at}, published {} to {}",
                p.at, p.destination
            ),
        ),
        Some(p) if p.ok && !p.dry_run => Step::new(
            2,
            StepState::Partial,
            format!(
                "{pages} page(s) generated {at}, after the last publish ({}): publish again",
                p.at
            ),
        ),
        _ => Step::new(
            2,
            StepState::Partial,
            format!(
                "{pages} page(s) generated {at} into {}; not published",
                r["output"].as_str().unwrap_or("?")
            ),
        ),
    }
}

/// `<state>/lakehouse/docs/`.
pub fn state_dir(config: &ekos_compiler_core::EkosConfig, cwd: &Path) -> PathBuf {
    config.ekos_dir(cwd).join("lakehouse/docs")
}

/// The latest generation's record: the data-project layout's, else (a generation from before it)
/// the estate's.
pub fn read_record(config: &ekos_compiler_core::EkosConfig, cwd: &Path) -> Option<Value> {
    [ekos::commands::docs_project::RECORD, ESTATE_RECORD]
        .iter()
        .find_map(|r| std::fs::read_to_string(config.ekos_dir(cwd).join(r)).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
}

pub fn read_published(dir: &Path, dry_run: bool) -> Option<Published> {
    std::fs::read_to_string(dir.join(if dry_run {
        "dry-run.json"
    } else {
        "publish.json"
    }))
    .ok()
    .and_then(|t| serde_json::from_str(&t).ok())
}

/// The output directory: `output` under the project directory (a home project's own directory,
/// else the workspace).
fn output_dir(ctx: &CommandContext<'_>, s: &DocsSettings) -> PathBuf {
    let base = ctx
        .config
        .location
        .as_ref()
        .map(|l| l.dir())
        .unwrap_or_else(|| ctx.cwd.to_path_buf());
    base.join(s.output.as_deref().unwrap_or("docs/estate"))
}

/// Whether the publisher can run: the interpreter and the modules its target needs.
fn check(python: &str, target: Option<Target>) -> Value {
    check_modules(python, target.map(Target::modules).unwrap_or(&["yaml"]))
}

/// Whether `python` runs and has `modules`.
fn check_modules(python: &str, modules: &[&str]) -> Value {
    let code = format!(
        "import importlib.util,sys; m=[x for x in {:?} if importlib.util.find_spec(x) is None]; \
         print(sys.version.split()[0]); print(','.join(m))",
        modules
    );
    match std::process::Command::new(python)
        .args(["-c", &code])
        .output()
    {
        Ok(o) if o.status.success() => {
            let out = String::from_utf8_lossy(&o.stdout);
            let mut lines = out.lines();
            let version = lines.next().unwrap_or("").to_string();
            let missing: Vec<&str> = lines
                .next()
                .unwrap_or("")
                .split(',')
                .filter(|s| !s.is_empty())
                .collect();
            json!({
                "ok": missing.is_empty(),
                "text": if missing.is_empty() {
                    format!("{python} {version}: ready")
                } else {
                    format!("{python} {version}: missing {}", missing.join(", "))
                },
            })
        }
        _ => json!({ "ok": false, "text": format!("{python}: not found") }),
    }
}

/// The page's Home: `index.md` without its front matter and without the manual-section markers
/// (HTML comments, which the console shows as text).
fn home_page(dir: &Path) -> String {
    let text = std::fs::read_to_string(dir.join("index.md")).unwrap_or_default();
    let mut body = match text
        .strip_prefix("---\n")
        .and_then(|r| r.split_once("\n---\n"))
    {
        Some((_, body)) => body.trim_start().to_string(),
        None => text,
    };
    for open in ["<!-- ekos:manual", "<!-- /ekos:manual"] {
        while let Some(i) = body.find(open) {
            let end = body[i..].find("-->").map_or(body.len(), |j| i + j + 3);
            body.replace_range(i..end, "");
        }
    }
    body
}

/// The interpreter that runs lakehouse-docs: the `python` setting when given, else the first of
/// `python3`, `python3.13`, `python3.12`, `python3.11` that has its modules.
fn generator_python(s: &DocsSettings) -> Result<String, String> {
    let candidates: Vec<String> = match &s.python {
        Some(p) => vec![p.clone()],
        None => ["python3", "python3.13", "python3.12", "python3.11"]
            .iter()
            .map(|p| p.to_string())
            .collect(),
    };
    let mut why = Vec::new();
    for p in candidates {
        let r = check_modules(&p, GENERATOR_MODULES);
        if r["ok"].as_bool() == Some(true) {
            return Ok(p);
        }
        why.push(r["text"].as_str().unwrap_or("").to_string());
    }
    Err(format!(
        "{} (lakehouse-docs needs Python 3.11+ with PyYAML and sqlglot; set `python` in \
         [extensions.lakehouse.docs])",
        why.join("; ")
    ))
}

/// Run lakehouse-docs on the pipeline repository into `<state>/lakehouse/docs/staging`, for the
/// composer. `None`, with the reason printed, when there is no pipeline yet or no interpreter for
/// it: the documentation then covers the source only.
/// Table → column → code → label (lower-case names).
type Labels = BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>;

/// Table → column → code → label, from the ledger's application model (lower-case names); `None`
/// without a ledger or without labels.
fn code_labels(ctx: &CommandContext<'_>) -> anyhow::Result<Option<Labels>> {
    let Ok(store) = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd) else {
        return Ok(None);
    };
    Ok(labels_of(&crate::facts::ledger_facts(store.as_ref())?.code))
}

/// Pure: the labels of every coded column that has some.
fn labels_of(code: &crate::facts::CodeFactsByTable) -> Option<Labels> {
    let out: BTreeMap<_, BTreeMap<_, _>> = code
        .iter()
        .map(|(t, cols)| {
            let with: BTreeMap<String, BTreeMap<String, String>> = cols
                .iter()
                .filter(|(_, f)| !f.labels.is_empty())
                .map(|(c, f)| (c.clone(), f.labels.clone()))
                .collect();
            (t.clone(), with)
        })
        .filter(|(_, cols)| !cols.is_empty())
        .collect();
    (!out.is_empty()).then_some(out)
}

fn stage_lakehouse_docs(
    ctx: &CommandContext<'_>,
    settings: &crate::settings::Settings,
    s: &DocsSettings,
    dir: &Path,
) -> anyhow::Result<Option<PathBuf>> {
    let pipeline = crate::pipeline_dir(settings, ctx);
    if !pipeline.join("lakehouse.lock.json").is_file() {
        println!(
            "no pipeline repository at {} yet: the documentation covers the source",
            pipeline.display()
        );
        return Ok(None);
    }
    let python = match generator_python(s) {
        Ok(p) => p,
        Err(why) => {
            eprintln!(
                "warning: lakehouse-docs cannot run: {why}. The documentation covers the source."
            );
            return Ok(None);
        }
    };
    let package = dir.join("generator").join("lakehouse_docs");
    std::fs::create_dir_all(&package)?;
    for (name, text) in GENERATOR {
        std::fs::write(package.join(name), text)?;
    }
    let staging = dir.join("staging");
    let project = ctx
        .config
        .location
        .as_ref()
        .map(|l| l.dir())
        .unwrap_or_else(|| ctx.cwd.to_path_buf());
    let mut args = vec![
        "-m".to_string(),
        "lakehouse_docs".into(),
        "generate".into(),
        "--project".into(),
        project.display().to_string(),
        "--pipeline".into(),
        pipeline.display().to_string(),
        "--out".into(),
        staging.display().to_string(),
    ];
    // `lakehouse_docs collect` writes run evidence beside the pipeline's own docs.
    let evidence = pipeline.join("docs").join("_evidence");
    if evidence.is_dir() {
        args.extend(["--evidence".into(), evidence.display().to_string()]);
    }
    // EKOS RFC 0298 R2: the code labels the ledger holds, for a pipeline generated before its
    // tests carried them.
    if let Some(labels) = code_labels(ctx)? {
        let file = dir.join("labels.json");
        std::fs::write(&file, serde_json::to_string(&labels)?)?;
        args.extend(["--labels".into(), file.display().to_string()]);
    }
    let o = std::process::Command::new(&python)
        .args(&args)
        .env("PYTHONPATH", dir.join("generator"))
        .output()?;
    eprint!("{}", String::from_utf8_lossy(&o.stderr));
    anyhow::ensure!(
        o.status.success(),
        "lakehouse-docs failed ({python}): {}",
        String::from_utf8_lossy(&o.stderr)
            .lines()
            .last()
            .unwrap_or("")
    );
    print!("lakehouse-docs: {}", String::from_utf8_lossy(&o.stdout));
    Ok(Some(staging))
}

/// The latest `docs check`, in words.
fn check_line(dir: &Path) -> Option<String> {
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("check.json")).ok()?).ok()?;
    let findings = v["findings"].as_array().cloned().unwrap_or_default();
    Some(if findings.is_empty() {
        format!(
            "ok — no finding (ledger {})",
            v["ledger_commit_now"].as_str().unwrap_or("?")
        )
    } else {
        let first: Vec<String> = findings
            .iter()
            .take(3)
            .map(|f| {
                format!(
                    "{} {}: {}",
                    f["check"].as_str().unwrap_or(""),
                    f["subject"].as_str().unwrap_or(""),
                    f["detail"].as_str().unwrap_or("")
                )
            })
            .collect();
        format!("{} finding(s): {}", findings.len(), first.join("; "))
    })
}

/// EKOS RFC 0297 `--live`: the deployed plan against the source as it is now — the comparison a
/// run starts with, without recording anything.
fn live_findings(
    settings: &crate::settings::Settings,
    ctx: &CommandContext<'_>,
) -> anyhow::Result<Vec<ekos::commands::docs_check::Finding>> {
    let repo = crate::pipeline_dir(settings, ctx);
    let deployed = crate::plan_cmd::read_lock(&repo)?;
    let ledger = crate::facts::plan_facts(settings, ctx)?;
    let redaction = ctx.config.redaction_config();
    let (mut live, _, _) = crate::off_runtime(|| {
        crate::plan_cmd::build_plan_checked(settings, &redaction, &ledger.write)
    })?;
    ekos_lakehouse_bronze::carry_renames(&mut live, &deployed);
    Ok(
        ekos_lakehouse_changes::diff(&deployed, &live, &settings.policy)
            .into_iter()
            .map(|c| ekos::commands::docs_check::Finding {
                check: "live".into(),
                subject: match &c.column {
                    Some(col) => format!("{}.{col}", c.table),
                    None => c.table.clone(),
                },
                detail: format!(
                    "{}{}: the source differs from the documented physical model",
                    c.class.name().replace('_', " "),
                    match (&c.from, &c.to) {
                        (Some(a), Some(b)) => format!(" ({a} → {b})"),
                        _ => String::new(),
                    }
                ),
            })
            .collect(),
    )
}

/// The project's config for the estate: the tables the pipeline writes (its Iceberg catalog,
/// compiled from its own bronze SQL) are the target, which lakehouse-docs documents — not the
/// source estate. Adds `<target catalog>.*` to `[docs-estate] exclude` unless the project names
/// it already; the catalog comes from the deployed plan (`iceberg` before the first generate).
fn estate_config(
    settings: &crate::settings::Settings,
    ctx: &CommandContext<'_>,
) -> ekos_compiler_core::EkosConfig {
    let catalog = crate::plan_cmd::read_lock(&crate::pipeline_dir(settings, ctx))
        .map(|plan| plan.settings.target_catalog)
        .unwrap_or_else(|_| "iceberg".into());
    let mut config = ctx.config.clone();
    target_excluded(&mut config.docs_estate.exclude, &catalog);
    config
}

fn target_excluded(exclude: &mut Vec<String>, catalog: &str) {
    let pattern = format!("{catalog}.*");
    if !exclude.iter().any(|p| p.eq_ignore_ascii_case(&pattern)) {
        exclude.push(pattern);
    }
}

/// `lakehouse docs show|generate|publish`.
pub fn cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &crate::engines::Engines,
) -> anyhow::Result<()> {
    let settings = crate::settings::load_with(ctx.config, engines)?;
    let s = settings.docs.clone();
    let dir = state_dir(ctx.config, ctx.cwd);
    let python = s.python.clone().unwrap_or_else(|| "python3".into());
    match m.subcommand() {
        Some(("show", m)) => {
            let record = read_record(ctx.config, ctx.cwd);
            let published = read_published(&dir, false);
            let dry = read_published(&dir, true);
            let st = step(record.as_ref(), published.as_ref());
            let out = record
                .as_ref()
                .and_then(|r| r["output"].as_str().map(PathBuf::from))
                .unwrap_or_else(|| output_dir(ctx, &s));
            let ready = check(&python, s.target);
            let line = |p: &Option<Published>| {
                p.as_ref().map(|p| {
                    format!(
                        "{} {} — {} page(s) of {} — {}",
                        if p.ok { "ok" } else { "failed" },
                        p.at,
                        p.pages,
                        p.generated_at,
                        p.summary
                    )
                })
            };
            let state = serde_json::to_value(st.state)?;
            let v = json!({
                "state": state,
                "detail": st.detail,
                "summary": {
                    "state": state,
                    "pages": record.as_ref().map(|r| r["pages"].clone()),
                    "generated_at": record.as_ref().map(|r| r["at"].clone()),
                    "output": out.display().to_string(),
                    "target": s.target.map(Target::name),
                    "destination": destination(&s),
                    "credentials": s.target.map(Target::credentials),
                    "published": line(&published),
                    "dry_run": line(&dry),
                    "publisher": ready["text"],
                    "twin": ctx.config.docs.twin.as_ref().map_or_else(
                        || "not chosen: choose where the machine-readable twin goes (actions below)".to_string(),
                        |t| format!("{} — {}", t.publish.as_str(), t.publish.meaning()),
                    ),
                    "check": check_line(&dir),
                    "generator": generator_python(&s)
                        .map(|p| format!("lakehouse-docs runs with {p}"))
                        .unwrap_or_else(|why| why),
                },
                "home": home_page(&out),
            });
            if m.get_flag("json") {
                println!("{v}");
            } else {
                println!("step 2: {} — {}", state.as_str().unwrap_or("?"), st.detail);
                for (k, val) in v["summary"].as_object().into_iter().flatten() {
                    if !val.is_null() {
                        println!(
                            "  {k}: {}",
                            val.as_str().map(String::from).unwrap_or(val.to_string())
                        );
                    }
                }
            }
            Ok(())
        }
        Some(("generate", m)) => {
            let out = output_dir(ctx, &s);
            let level =
                ekos::commands::docs_project::Level::parse(s.profile.as_deref().unwrap_or("auto"))
                    .map_err(anyhow::Error::msg)?;
            let includes: Vec<(String, PathBuf)> = stage_lakehouse_docs(ctx, &settings, &s, &dir)?
                .map(|staged| ("lakehouse-docs".to_string(), staged))
                .into_iter()
                .collect();
            let config = estate_config(&settings, ctx);
            // EKOS RFC 0298: narration through the same composer call, so the target-catalog
            // exclusion `estate_config` adds holds for a narrated run too.
            let narration =
                m.get_flag("narrate")
                    .then(|| ekos::commands::docs_project::Narration {
                        allow_metered: m.get_flag("allow-metered"),
                    });
            ekos::commands::docs_project::generate_with(
                &config, ctx.cwd, &out, level, &includes, None, narration,
            )?;
            // EKOS RFC 0297: the check runs after every generation; the page shows its result.
            // RFC 0298: with the readability rules, as warnings.
            let opts = ekos::commands::docs_check::Options {
                readability: true,
                ..Default::default()
            };
            let report = ekos::commands::docs_check::check(&config, ctx.cwd, None, &opts)?;
            ekos::commands::docs_check::print(&report);
            std::fs::write(
                dir.join("check.json"),
                serde_json::to_string_pretty(&report)?,
            )?;
            Ok(())
        }
        Some(("check", m)) => {
            let opts = ekos::commands::docs_check::Options {
                min_must: m.get_one::<f64>("min-must").copied(),
                readability: m.get_flag("readability"),
                strict: m.get_flag("strict"),
                reader_eval: m.get_one::<PathBuf>("reader-eval").cloned(),
            };
            let config = estate_config(&settings, ctx);
            let mut report = ekos::commands::docs_check::check(&config, ctx.cwd, None, &opts)?;
            if m.get_flag("live") {
                report.findings.extend(live_findings(&settings, ctx)?);
            }
            std::fs::write(
                dir.join("check.json"),
                serde_json::to_string_pretty(&report)?,
            )?;
            if m.get_flag("json") {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                ekos::commands::docs_check::print(&report);
            }
            if !report.ok() {
                std::process::exit(1);
            }
            Ok(())
        }
        Some(("twin", m)) => {
            let choice = TwinPublish::ALL
                .into_iter()
                .find(|c| m.get_flag(c.as_str()))
                .expect("clap requires one");
            let path = ekos::commands::docs_twin::set(ctx.config, ctx.cwd, choice)?;
            println!(
                "[docs.twin] publish = \"{}\" in {}: {}",
                choice.as_str(),
                path.display(),
                choice.meaning()
            );
            Ok(())
        }
        Some(("publish", m)) => {
            let dry_run = m.get_flag("dry-run");
            let Some(record) = read_record(ctx.config, ctx.cwd) else {
                anyhow::bail!("nothing generated yet: `lakehouse docs generate` first");
            };
            let docs = PathBuf::from(record["output"].as_str().unwrap_or_default());
            anyhow::ensure!(
                docs.join("index.md").is_file(),
                "{} holds no generated pages: generate again",
                docs.display()
            );
            let twin = ctx.config.docs.twin.as_ref().map(|t| t.publish);
            let (script, args) = publisher_args(&s, &docs, dry_run, twin)?;
            let target = s.target.expect("checked by publisher_args");
            let ready = check(&python, Some(target));
            anyhow::ensure!(
                ready["ok"].as_bool() == Some(true),
                "the publisher cannot run: {}",
                ready["text"].as_str().unwrap_or("")
            );
            let tools = dir.join("publish");
            std::fs::create_dir_all(&tools)?;
            for (name, text) in PUBLISHERS {
                std::fs::write(tools.join(name), text)?;
            }
            println!(
                "{} {} page(s) to {} with {script}{}",
                if dry_run { "dry run:" } else { "publishing" },
                record["pages"],
                destination(&s).unwrap_or_default(),
                if dry_run { " (nothing is sent)" } else { "" }
            );
            let o = std::process::Command::new(&python)
                .arg(tools.join(script))
                .args(&args)
                .output()?;
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            print!("{stdout}");
            eprint!("{stderr}");
            let summary = stdout
                .lines()
                .chain(stderr.lines())
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .chars()
                .take(300)
                .collect::<String>();
            let p = Published {
                target: target.name().into(),
                destination: destination(&s).unwrap_or_default(),
                at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                dry_run,
                ok: o.status.success(),
                generated_at: record["at"].as_str().unwrap_or_default().into(),
                pages: record["pages"].as_u64().unwrap_or(0),
                summary,
            };
            std::fs::write(
                dir.join(if dry_run {
                    "dry-run.json"
                } else {
                    "publish.json"
                }),
                serde_json::to_string_pretty(&p)? + "\n",
            )?;
            ekos_common::run_log::emit(
                "docs",
                if dry_run { "dry run" } else { "published" },
                &json!({ "target": p.target, "pages": p.pages, "ok": p.ok }),
            );
            anyhow::ensure!(p.ok, "the publisher failed: {}", p.summary);
            Ok(())
        }
        _ => anyhow::bail!("lakehouse docs: show, generate or publish"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_labels_file_holds_only_coded_columns_with_labels() {
        let mut code = crate::facts::CodeFactsByTable::new();
        code.entry("c_order".into()).or_default().insert(
            "docstatus".into(),
            ekos_lakehouse_bronze::CodeFacts {
                values: vec!["CO".into()],
                labels: [("CO".to_string(), "Completed".to_string())].into(),
                ..Default::default()
            },
        );
        code.entry("c_order".into()).or_default().insert(
            "issotrx".into(),
            ekos_lakehouse_bronze::CodeFacts {
                boolean: true,
                ..Default::default()
            },
        );
        code.entry("m_product".into()).or_default().insert(
            "isactive".into(),
            ekos_lakehouse_bronze::CodeFacts {
                boolean: true,
                ..Default::default()
            },
        );
        let l = labels_of(&code).unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l["c_order"]["docstatus"]["CO"], "Completed");
        assert!(labels_of(&crate::facts::CodeFactsByTable::new()).is_none());
    }

    /// The pipeline's own target catalog leaves the source estate; a pattern the project already
    /// names is not repeated.
    #[test]
    fn the_target_catalog_is_excluded_from_the_estate_once() {
        let mut exclude = vec![];
        target_excluded(&mut exclude, "iceberg");
        target_excluded(&mut exclude, "iceberg");
        assert_eq!(exclude, ["iceberg.*"]);
        let mut named = vec!["ICEBERG.*".to_string(), "tmp_*".to_string()];
        target_excluded(&mut named, "iceberg");
        assert_eq!(named.len(), 2);
    }
    use super::*;

    fn github() -> DocsSettings {
        DocsSettings {
            target: Some(Target::Github),
            repo: Some("o/r".into()),
            prefix: Some("iDempiere".into()),
            sidebar: Some("keep".into()),
            space: Some("ignored for github".into()),
            ..Default::default()
        }
    }

    #[test]
    fn a_target_gives_its_publisher_and_only_its_own_settings() {
        let (script, args) = publisher_args(&github(), Path::new("/d"), true, None).unwrap();
        assert_eq!(script, "publish_github_wiki.py");
        assert_eq!(
            args,
            [
                "--docs",
                "/d",
                "--repo",
                "o/r",
                "--prefix",
                "iDempiere",
                "--sidebar",
                "keep",
                "--twin",
                "skip",
                "--dry-run"
            ]
        );
        for (choice, flag) in [
            (TwinPublish::Repo, "skip"),
            (TwinPublish::None, "skip"),
            (TwinPublish::Wiki, "attach"),
            (TwinPublish::Both, "attach"),
        ] {
            let (_, args) =
                publisher_args(&github(), Path::new("/d"), false, Some(choice)).unwrap();
            assert_eq!(
                args[args.len() - 1],
                flag,
                "{choice:?}: repo and none never reach a wiki"
            );
        }
        assert_eq!(
            destination(&github()).unwrap(),
            "https://github.com/o/r/wiki (pages prefixed iDempiere)"
        );
    }

    #[test]
    fn what_is_missing_is_named() {
        let e = publisher_args(&DocsSettings::default(), Path::new("/d"), false, None).unwrap_err();
        assert!(e.to_string().contains("set `target`"), "{e}");
        let azdo = DocsSettings {
            target: Some(Target::AzureDevops),
            project: Some("p".into()),
            ..Default::default()
        };
        let e = publisher_args(&azdo, Path::new("/d"), false, None).unwrap_err();
        assert_eq!(
            e.to_string(),
            "azure-devops needs org-url, wiki in [extensions.lakehouse.docs]"
        );
    }

    #[test]
    fn step_2_is_done_only_when_the_latest_generation_was_published() {
        assert_eq!(step(None, None).state, StepState::Todo);
        let r = json!({ "pages": 1060, "at": "T2", "output": "/d" });
        assert_eq!(step(Some(&r), None).state, StepState::Partial);
        let mut p = Published {
            target: "github".into(),
            destination: "w".into(),
            at: "T3".into(),
            dry_run: true,
            ok: true,
            generated_at: "T2".into(),
            pages: 1060,
            summary: String::new(),
        };
        assert_eq!(
            step(Some(&r), Some(&p)).state,
            StepState::Partial,
            "a dry run"
        );
        p.dry_run = false;
        assert_eq!(step(Some(&r), Some(&p)).state, StepState::Done);
        p.generated_at = "T1".into();
        let s = step(Some(&r), Some(&p));
        assert_eq!(s.state, StepState::Partial, "generated again since");
        assert!(s.detail.contains("publish again"), "{}", s.detail);
        p.generated_at = "T2".into();
        p.ok = false;
        assert_eq!(
            step(Some(&r), Some(&p)).state,
            StepState::Partial,
            "a failed publish"
        );
    }

    #[test]
    fn the_compiled_in_generator_is_the_whole_lakehouse_docs_package() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lakehouse-docs/lakehouse_docs");
        let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".py"))
            .collect();
        on_disk.sort();
        let mut compiled: Vec<String> = GENERATOR.iter().map(|(n, _)| n.to_string()).collect();
        compiled.sort();
        assert_eq!(compiled, on_disk, "add the new module to GENERATOR");
    }

    #[test]
    fn the_settings_table_reads_and_refuses_unknown_keys() {
        let s: DocsSettings =
            toml::from_str("target = \"azure-devops\"\norg-url = \"https://dev.azure.com/x\"")
                .unwrap();
        assert_eq!(s.target, Some(Target::AzureDevops));
        assert!(toml::from_str::<DocsSettings>("token = \"x\"").is_err());
        let s: DocsSettings = toml::from_str("profile = \"should\"").unwrap();
        assert_eq!(s.profile.as_deref(), Some("should"));
    }

    #[test]
    fn the_home_page_loses_its_front_matter_and_the_manual_markers() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("index.md"),
            "---\ntitle: \"x\"\n---\n\n# Home\n<!-- ekos:manual id=\"home.purpose\" -->\nNotes.\n<!-- /ekos:manual -->\n",
        )
        .unwrap();
        assert_eq!(home_page(d.path()), "# Home\n\nNotes.\n\n");
    }
}
