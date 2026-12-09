//! `lakehouse migration answer | sign-off | evidence` (EKOS RFC 0287). `answer` and `sign-off` are
//! a person's decisions (catalogue class `review`; no MCP tool reaches them); `evidence` writes the
//! customer pack from ledger facts only.

use crate::evidence;
use crate::migration_facts as mf;
use ekos::extension::CommandContext;
use serde_json::Value;
use std::path::PathBuf;

pub fn command() -> clap::Command {
    let engine = || {
        clap::Arg::new("engine")
            .required(true)
            .value_parser(["talend", "pentaho"])
            .help("talend or pentaho")
    };
    let project = || {
        clap::Arg::new("migration-project")
            .value_name("PROJECT")
            .required(true)
            .help("The Talend project or Pentaho package")
    };
    let by = || {
        clap::Arg::new("by")
            .long("as")
            .help("Who decides (default: $USER; the console sets it)")
    };
    clap::Command::new("migration")
        .about("A migration's answers, sign-offs and customer evidence pack (EKOS RFC 0287)")
        .subcommand_required(true)
        .subcommand(
            clap::Command::new("answer")
                .about("Answer a question the translation asked about a component; recorded in the ledger")
                .arg(engine())
                .arg(project())
                .arg(clap::Arg::new("component").value_name("JOB:COMPONENT").required(true).help("The job and component (or transformation and step) the question is about"))
                .arg(clap::Arg::new("kind").long("kind").help("The question's kind, when the component has more than one"))
                .arg(clap::Arg::new("text").long("text").required(true).help("The answer"))
                .arg(by()),
        )
        .subcommand(
            clap::Command::new("sign-off")
                .about("Sign off a job as migrated: binds the current translation and its verification runs, and goes stale when either changes")
                .arg(engine())
                .arg(project())
                .arg(clap::Arg::new("job").value_name("JOB").required(true).help("The job (or transformation)"))
                .arg(clap::Arg::new("role").long("role").required(true).help("The signer's role (data owner, architect, auditor, …)"))
                .arg(by()),
        )
        .subcommand(
            clap::Command::new("evidence")
                .about("Write the customer evidence pack (evidence.html, evidence.json, manifest.json) from ledger facts only")
                .arg(engine())
                .arg(project())
                .arg(clap::Arg::new("out").long("out").required(true).value_parser(clap::value_parser!(PathBuf)).help("The directory to write into"))
                .arg(clap::Arg::new("dbt-results").long("dbt-results").value_parser(clap::value_parser!(PathBuf)).help("A dbt run_results.json: the shipped tests' last results"))
                .arg(clap::Arg::new("with-source-text").long("with-source-text").action(clap::ArgAction::SetTrue).help("Show each step's own configuration text (only with the right to publish it)"))
                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
        )
}

pub fn current_objects(ctx: &CommandContext<'_>) -> anyhow::Result<Vec<ekos_kir::KirObject>> {
    let store = crate::facts::open_store_waiting(ctx.config, ctx.cwd)?;
    let all = store.all_objects()?;
    Ok(ekos::commands::talend::current_only(
        ctx.config, ctx.cwd, all,
    ))
}

fn pack(
    ctx: &CommandContext<'_>,
    engine: &str,
    project: &str,
    brand: &str,
) -> anyhow::Result<Value> {
    let objects = current_objects(ctx)?;
    evidence::build(
        &objects,
        &evidence::Input {
            engine,
            project,
            brand,
            with_source_text: false,
            dbt_results: None,
        },
    )
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn run(ctx: &CommandContext<'_>, m: &clap::ArgMatches, brand: &str) -> anyhow::Result<()> {
    let (sub, a) = m.subcommand().expect("subcommand_required");
    let engine = a.get_one::<String>("engine").expect("required").as_str();
    let project = a
        .get_one::<String>("migration-project")
        .expect("required")
        .as_str();
    match sub {
        "answer" => {
            let target = a.get_one::<String>("component").expect("required");
            let (job, component) = target
                .split_once(':')
                .ok_or_else(|| anyhow::anyhow!("name the component as JOB:COMPONENT"))?;
            let kind = a.get_one::<String>("kind");
            let d = pack(ctx, engine, project, brand)?;
            let found: Vec<&Value> = d["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|q| {
                    q["job"] == job
                        && q["item"] == component
                        && kind.is_none_or(|k| q["kind"] == k.as_str())
                })
                .collect();
            let q = match found.as_slice() {
                [q] => *q,
                [] => anyhow::bail!(
                    "the current translation asks no question about {target}{}",
                    kind.map(|k| format!(" of kind {k}")).unwrap_or_default()
                ),
                many => anyhow::bail!(
                    "{target} has {} questions: pass --kind ({})",
                    many.len(),
                    many.iter()
                        .map(|q| q["kind"].as_str().unwrap_or_default())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            };
            let by = crate::reviewer(a.get_one::<String>("by"))?;
            let store = crate::facts::open_store_waiting(ctx.config, ctx.cwd)?;
            let at = now();
            let id = mf::record_answer(
                store.as_ref(),
                &mf::Answer {
                    engine,
                    project,
                    job,
                    component,
                    kind: q["kind"].as_str().unwrap_or("question"),
                    question: q["question"].as_str().unwrap_or_default(),
                    text: a.get_one::<String>("text").expect("required"),
                    by: &by,
                    at: &at,
                },
            )?;
            println!("answer recorded ({}) by {by}", id.0);
            Ok(())
        }
        "sign-off" => {
            let job = a.get_one::<String>("job").expect("required");
            let d = pack(ctx, engine, project, brand)?;
            let Some(v) = d["verdicts"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|v| v["job"] == job.as_str())
            else {
                anyhow::bail!("the current translation of {project} has no job {job}");
            };
            // EKOS RFC 0288 §2: an open blocking question stops its job's sign-off.
            let blocking: Vec<String> = d["questions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|q| {
                    q["job"] == job.as_str() && q["answer"].is_null() && q["blocking"] == true
                })
                .map(|q| {
                    format!(
                        "{} ({}): {}",
                        q["item"].as_str().unwrap_or_default(),
                        q["kind"].as_str().unwrap_or_default(),
                        q["question"].as_str().unwrap_or_default()
                    )
                })
                .collect();
            if !blocking.is_empty() {
                anyhow::bail!(
                    "{job} has {} open blocking question(s); answer them first (`lakehouse migration answer`):\n  {}",
                    blocking.len(),
                    blocking.join("\n  ")
                );
            }
            let runs: Vec<String> = d["proof"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|r| r["current"] == true)
                .filter_map(|r| r["id"].as_str().map(str::to_string))
                .collect();
            let by = crate::reviewer(a.get_one::<String>("by"))?;
            let store = crate::facts::open_store_waiting(ctx.config, ctx.cwd)?;
            let at = now();
            mf::record_signoff(
                store.as_ref(),
                &mf::SignOff {
                    engine,
                    project,
                    job,
                    role: a.get_one::<String>("role").expect("required"),
                    by: &by,
                    at: &at,
                    verifications: runs,
                    translation: d["translation"].as_str().unwrap_or_default(),
                },
            )?;
            println!(
                "{job} signed off by {by}; it stands as «{}» ({})",
                v["status"].as_str().unwrap_or_default(),
                v["why"].as_str().unwrap_or_default()
            );
            Ok(())
        }
        "evidence" => {
            let out = a.get_one::<PathBuf>("out").expect("required");
            let out = ctx.invoked_from.join(out);
            let results: Option<Value> = match a.get_one::<PathBuf>("dbt-results") {
                Some(p) => Some(serde_json::from_str(&std::fs::read_to_string(
                    ctx.invoked_from.join(p),
                )?)?),
                None => None,
            };
            let objects = current_objects(ctx)?;
            let d = evidence::build(
                &objects,
                &evidence::Input {
                    engine,
                    project,
                    brand,
                    with_source_text: a.get_flag("with-source-text"),
                    dbt_results: results.as_ref(),
                },
            )?;
            let files = write(&out, &d)?;
            if a.get_flag("json") {
                println!(
                    "{}",
                    serde_json::json!({"out": out, "files": files, "summary": d["summary"]})
                );
            } else {
                let sm = &d["summary"];
                println!(
                    "evidence pack for {project} in {}: {} of {} jobs proven by execution ({}%), {} not migrated, {}/{} questions answered",
                    out.display(),
                    sm["proven"],
                    sm["jobs"],
                    sm["proven_share"],
                    sm["not_migrated"],
                    sm["answered"],
                    sm["questions"]
                );
            }
            Ok(())
        }
        other => anyhow::bail!("unknown migration command {other}"),
    }
}

/// Writes the pack; `manifest.json` holds each file's SHA-256. Returns (file, sha256).
pub fn write(out: &std::path::Path, d: &Value) -> anyhow::Result<Vec<(String, String)>> {
    std::fs::create_dir_all(out)?;
    let html = evidence::render_html(d);
    let json = serde_json::to_string_pretty(d)? + "\n";
    let mut files = Vec::new();
    for (name, text) in [("evidence.html", &html), ("evidence.json", &json)] {
        std::fs::write(out.join(name), text)?;
        files.push((name.to_string(), mf::sha256_hex(text.as_bytes())));
    }
    let manifest = serde_json::json!({
        "pack_version": evidence::PACK_VERSION,
        "project": d["project"], "engine": d["engine"], "translation": d["translation"],
        "facts_sha256": d["facts_sha256"],
        "files": files.iter().map(|(n, h)| serde_json::json!({"file": n, "sha256": h})).collect::<Vec<_>>(),
    });
    std::fs::write(
        out.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    Ok(files)
}
