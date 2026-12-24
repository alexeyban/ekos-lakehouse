//! EKOS Lakehouse as an EKOS extension (RFC 0190, seam: RFC 0149 / 0191).
//!
//! EKOS stays in the control plane: it reads the source, generates pipeline code into a Git
//! repository the user owns and records every run and check as ledger facts. Trino moves the
//! data and the orchestrator schedules it; nothing here ever moves a row.

pub mod ask_cmd;
pub mod bi_assets;
pub mod capabilities;
pub mod cdc;
pub mod check;
pub mod console;
pub mod dashboard_adopt;
pub mod dashboard_change;
mod dashboard_cli;
pub mod dashboard_tool;
pub mod dashboards;
pub mod dataset_sync;
pub mod deletes;
pub mod docs;
pub mod doctor;
pub mod engines;
pub mod evidence;
pub mod extraction;
pub mod facts;
pub mod flow_page;
mod gold_cmd;
pub mod gold_duckdb;
pub mod graph_check;
pub mod install;
pub mod kettle_tables;
pub mod mart_assist;
pub mod mart_edit;
pub mod mart_graph;
pub mod mart_rows;
pub mod marts;
pub mod migrate_cmd;
pub mod migration_cmd;
pub mod migration_facts;
pub mod monitor;
pub mod native;
pub mod pentaho_cmd;
pub mod pentaho_verify;
pub mod plan_cmd;
pub mod policies;
pub mod reconcile;
pub mod requirements;
pub mod run_cmd;
pub mod settings;
pub mod source;
pub mod source_mysql;
pub mod source_oracle;
pub mod source_sqlserver;
pub mod spec;
pub mod sql_fixture;
pub mod superset_access;
pub mod switch;
pub mod sync;
pub mod talend_cmd;
pub mod talend_plan;
pub mod trace;
pub mod verify_run;
pub mod workflow;
pub mod writer_warnings;

use async_trait::async_trait;
use ekos::commands::catalogue::Class;
use ekos::extension::{CommandContext, EkosExtension};

/// The extension's name, and the `[extensions.<name>]` table its settings live in.
pub const NAME: &str = "lakehouse";

/// The Lakehouse as an EKOS extension, with the source engines it can read (RFC 0255 §3.3).
#[derive(Clone, Default)]
pub struct LakehouseExtension {
    engines: engines::Engines,
    /// The pipeline repository `ekos_dashboard_compile` reads, found when the tools are listed
    /// (the tool call itself is not handed the configuration).
    mcp_repo: std::sync::Arc<std::sync::OnceLock<std::path::PathBuf>>,
    /// The configuration and workspace the migration tools read the current compile with.
    mcp_ctx:
        std::sync::Arc<std::sync::OnceLock<(ekos_compiler_core::EkosConfig, std::path::PathBuf)>>,
}

impl LakehouseExtension {
    /// The Lakehouse with the built-in engines, PostgreSQL and Oracle.
    pub fn new() -> Self {
        Self::default()
    }

    /// With one more source engine. A name already registered stops startup with a message
    /// naming both providers (RFC 0255 §3.3); [`Self::try_with_engine`] returns it instead.
    pub fn with_engine(self, provider: std::sync::Arc<dyn engines::SourceProvider>) -> Self {
        match self.try_with_engine(provider) {
            Ok(s) => s,
            Err(e) => panic!("{e}"),
        }
    }

    pub fn try_with_engine(
        self,
        provider: std::sync::Arc<dyn engines::SourceProvider>,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            engines: self.engines.try_with(provider)?,
            mcp_repo: self.mcp_repo,
            mcp_ctx: self.mcp_ctx,
        })
    }

    pub fn engines(&self) -> &engines::Engines {
        &self.engines
    }
}

#[async_trait(?Send)]
impl EkosExtension for LakehouseExtension {
    fn name(&self) -> &'static str {
        NAME
    }

    fn mcp_tools(&self, config: &ekos_compiler_core::EkosConfig) -> Vec<serde_json::Value> {
        if let (Ok(s), Ok(cwd)) = (
            settings::load_with(config, &self.engines),
            std::env::current_dir(),
        ) {
            let config_path = config
                .location
                .as_ref()
                .map(|l| l.config_path())
                .unwrap_or_else(|| cwd.join("ekos.toml"));
            let repo = settings::pipeline_base(&cwd, &config_path)
                .join(s.pipeline_dir.as_deref().unwrap_or("pipeline"));
            let _ = self.mcp_repo.set(repo);
            let _ = self.mcp_ctx.set((config.clone(), cwd.clone()));
        }
        vec![
            serde_json::json!({
                "name": dashboard_tool::NAME,
                "description": dashboard_tool::DESCRIPTION,
                "inputSchema": dashboard_tool::schema(),
            }),
            serde_json::json!({
                "name": "ekos_pipeline_status",
                "description": "EKOS Lakehouse: every table's health per layer (bronze, silver, gold) — healthy, late, unverified (a planted reconciliation control missed), failing, or schema_pending (a source change awaits approval) — with the facts that put it there and, for a failing table, the probable cause. Read-only: it cannot rerun, merge or approve anything.",
                "inputSchema": {"type": "object", "properties": {
                    "late_after_minutes": {"type": "integer", "description": "A table with no successful run for this long is late (default 120)"},
                    "only_unhealthy": {"type": "boolean", "description": "Leave out healthy tables"}
                }}
            }),
            serde_json::json!({
                "name": "ekos_pentaho_translation",
                "description": "EKOS Lakehouse: the latest translation of each Pentaho package into silver and gold dbt models — per model its layer, materialization, fidelity (exact, rewritten, llm-drafted, gap) and whether it is enabled; per step its notes, gap reason, original Kettle text and generated SQL; the open questions. Read-only: it cannot translate, merge or approve.",
                "inputSchema": {"type": "object", "properties": {
                    "package": {"type": "string", "description": "Only this package"},
                    "step": {"type": "string", "description": "Only steps with this name (with original text and SQL)"}
                }}
            }),
            serde_json::json!({
                "name": "ekos_dashboard_health",
                "description": "EKOS Lakehouse (RFC 0258): every published Superset dashboard's health — trusted, late, unverified or failing — per chart, with the facts that put it there (the table, the run, the divergence), the chain chart → mart → silver → bronze, and data as of (the earliest last successful source load on the chain). The state of the data pipeline behind the numbers, not whether they answer the business question. Read-only: it cannot rerun, republish or certify anything.",
                "inputSchema": {"type": "object", "properties": {
                    "dashboard": {"type": "string", "description": "Only this dashboard, by Superset id or title"},
                    "only_untrusted": {"type": "boolean", "description": "Leave out trusted dashboards"},
                    "late_after_minutes": {"type": "integer", "description": "A table with no successful run for this long is late (default 120)"}
                }}
            }),
            serde_json::json!({
                "name": "ekos_migration_status",
                "description": "EKOS Lakehouse (RFC 0288): where a Talend project or Pentaho package stands in the migration workflow — scan, assess, plan sources, translate, draft gaps, review, verify, evidence — each step done, needing attention, waiting for a person (with what to do) or pending, and the share of jobs proven by execution. Read-only: it cannot run a step, answer a question or sign off.",
                "inputSchema": {"type": "object", "required": ["engine", "project"], "properties": {
                    "engine": {"type": "string", "enum": ["talend", "pentaho"]},
                    "project": {"type": "string", "description": "The Talend project or Pentaho package"}
                }}
            }),
            serde_json::json!({
                "name": "ekos_migration_evidence",
                "description": "EKOS Lakehouse (RFC 0287): a migration's evidence pack as JSON, from ledger facts only — per job proven by execution / migrated, not proven / not migrated with why, the mapping of every component, questions and answers, every verification run per table (never a row value), findings, sign-offs. A job is proven only when the latest run of the current translation compared all its tables equal with the control passed. Read-only. `section` returns one part (verdicts, mapping, questions, proof, findings, reproduce).",
                "inputSchema": {"type": "object", "required": ["engine", "project"], "properties": {
                    "engine": {"type": "string", "enum": ["talend", "pentaho"]},
                    "project": {"type": "string"},
                    "section": {"type": "string", "description": "Only this section"}
                }}
            }),
            serde_json::json!({
                "name": "ekos_table_health",
                "description": "EKOS Lakehouse: one table's health per layer with its evidence, recent runs, reconciliations (tiers, divergences, planted control) and schema changes. Read-only.",
                "inputSchema": {"type": "object", "required": ["table"], "properties": {
                    "table": {"type": "string", "description": "schema.table, e.g. public.orders"},
                    "late_after_minutes": {"type": "integer"}
                }}
            }),
        ]
    }

    fn mcp_tool_is_scoped(&self, name: &str) -> bool {
        // All read only through the store they are handed (RFC 0191).
        matches!(
            name,
            "ekos_pipeline_status"
                | "ekos_table_health"
                | "ekos_pentaho_translation"
                | "ekos_dashboard_health"
                | "ekos_migration_status"
                | "ekos_migration_evidence"
        )
    }

    fn call_mcp_tool(
        &self,
        name: &str,
        args: &serde_json::Value,
        ledger: &dyn ekos_ledger::KnowledgeStore,
    ) -> Option<anyhow::Result<serde_json::Value>> {
        let late = args["late_after_minutes"].as_i64().unwrap_or(120);
        match name {
            "ekos_pipeline_status" => Some((|| {
                let h = monitor::health(ledger, late)?;
                let only = args["only_unhealthy"].as_bool().unwrap_or(false);
                let shown: Vec<_> = h
                    .iter()
                    .filter(|x| !only || x.state != ekos_lakehouse_health::State::Healthy)
                    .collect();
                Ok(
                    serde_json::json!({"tables": shown, "summary": monitor::render(&h).lines().last()}),
                )
            })()),
            "ekos_dashboard_health" => Some(dashboards::mcp_answer(ledger, args, late)),
            "ekos_migration_status" | "ekos_migration_evidence" => Some((|| {
                let engine = args["engine"].as_str().unwrap_or_default();
                let project = args["project"].as_str().unwrap_or_default();
                if !matches!(engine, "talend" | "pentaho") || project.is_empty() {
                    anyhow::bail!("give engine (talend or pentaho) and project");
                }
                let objects = match self.mcp_ctx.get() {
                    Some((config, cwd)) => {
                        ekos::commands::talend::current_only(config, cwd, ledger.all_objects()?)
                    }
                    None => ledger.all_objects()?,
                };
                if name == "ekos_migration_status" {
                    let state = self.mcp_ctx.get().map(|(c, cwd)| c.ekos_dir(cwd));
                    return Ok(migrate_cmd::mcp_status(
                        &objects,
                        engine,
                        project,
                        state.as_deref(),
                    ));
                }
                let d = evidence::build(
                    &objects,
                    &evidence::Input {
                        engine,
                        project,
                        brand: "EKOS",
                        with_source_text: false,
                        dbt_results: None,
                    },
                )?;
                Ok(match args["section"].as_str() {
                    Some(sec) => serde_json::json!({"summary": d["summary"], sec: d[sec]}),
                    None => d,
                })
            })()),
            dashboard_tool::NAME => Some(match self.mcp_repo.get() {
                Some(repo) => dashboard_tool::answer(repo, args),
                None => Err(anyhow::anyhow!(
                    "the pipeline repository is not known: [extensions.lakehouse] is not set up"
                )),
            }),
            "ekos_pentaho_translation" => Some((|| {
                let package = args["package"].as_str();
                let step = args["step"].as_str();
                let mut out = Vec::new();
                for mut t in facts::translations(ledger)? {
                    if package.is_some_and(|p| t["package"].as_str() != Some(p)) {
                        continue;
                    }
                    if let Some(steps) = t["report"]["steps"].as_array_mut() {
                        match step {
                            Some(name) => steps.retain(|s| s["step"].as_str() == Some(name)),
                            // Without a step: no code and SQL, to keep the answer short.
                            None => {
                                for s in steps.iter_mut() {
                                    if let Some(o) = s.as_object_mut() {
                                        o.remove("original");
                                        o.remove("sql");
                                    }
                                }
                            }
                        }
                    }
                    out.push(t);
                }
                Ok(serde_json::json!({ "translations": out }))
            })()),
            "ekos_table_health" => Some((|| {
                let table = args["table"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("`table` is required"))?;
                let f = monitor::facts(ledger)?;
                let h: Vec<_> = ekos_lakehouse_health::evaluate(&f, monitor::now(), late)
                    .into_iter()
                    .filter(|x| x.table == table)
                    .collect();
                anyhow::ensure!(!h.is_empty(), "no lakehouse facts for {table}");
                let mut runs: Vec<_> = f.runs.iter().filter(|r| r.table == table).collect();
                runs.sort_by_key(|r| std::cmp::Reverse(r.at));
                let mut recon: Vec<_> = f
                    .reconciliations
                    .iter()
                    .filter(|r| r.table == table)
                    .collect();
                recon.sort_by_key(|r| std::cmp::Reverse(r.at));
                let changes: Vec<_> = f.changes.iter().filter(|c| c.table == table).collect();
                Ok(serde_json::json!({
                    "health": h,
                    "recent_runs": runs.into_iter().take(10).collect::<Vec<_>>(),
                    "recent_reconciliations": recon.into_iter().take(5).collect::<Vec<_>>(),
                    "schema_changes": changes,
                }))
            })()),
            _ => None,
        }
    }

    fn commands(&self) -> Vec<clap::Command> {
        vec![
            clap::Command::new(NAME)
                .about("EKOS Lakehouse: PostgreSQL → Iceberg pipelines (RFC 0190)")
                .subcommand_required(true)
                .subcommand(
                    clap::Command::new("plan")
                        .about(
                            "Read the source and show what bronze would be: each table's \
                                mode, mappings and refusals (RFC 0192)",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("The full plan, as lakehouse.lock.json would hold it"),
                        ),
                )
                .subcommand(
                    clap::Command::new("generate")
                        .about(
                            "Write bronze's SQL and lakehouse.lock.json into a pipeline \
                                repository (RFC 0192)",
                        )
                        .arg(
                            clap::Arg::new("out")
                                .long("out")
                                .value_parser(clap::value_parser!(std::path::PathBuf))
                                .help("The pipeline repository (default: `pipeline-dir`)"),
                        )
                        .arg(
                            clap::Arg::new("from-lock")
                                .long("from-lock")
                                .action(clap::ArgAction::SetTrue)
                                .help(
                                    "Re-render from the deployed plan (lakehouse.lock.json) without \
                                     reading the source: after an upgrade (RFC 0199)",
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("reconcile")
                        .about(
                            "Reconcile bronze against the source at V1-V3 with a planted \
                                control, and record the result (RFC 0192)",
                        )
                        .arg(
                            clap::Arg::new("table")
                                .long("table")
                                .action(clap::ArgAction::Append)
                                .help("schema.table; repeat it. Default: every planned table"),
                        )
                        .arg(
                            clap::Arg::new("run-id")
                                .long("run-id")
                                .help("The orchestrator's run id (default: manual-<time>)"),
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("switch")
                        .about(
                            "Change the engine the project runs on, keeping its plan and its tables: says \
                                what would change and what stands in the way, and does it with --apply",
                        )
                        .arg(
                            clap::Arg::new("engine")
                                .required(true)
                                .value_parser(["native", "trino"])
                                .help("native: ekos-lake and DuckDB; trino: Trino and dbt-trino"),
                        )
                        .arg(
                            clap::Arg::new("apply")
                                .long("apply")
                                .action(clap::ArgAction::SetTrue)
                                .help("Do it: ekos.toml, lake.toml and one commit of the pipeline repository"),
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("load")
                        .about(
                            "Load bronze with ekos-lake: the rows, the rows deleted at the source, the \
                                comparison with the source, and the facts of it (native engine)",
                        )
                        .arg(
                            clap::Arg::new("table")
                                .long("table")
                                .action(clap::ArgAction::Append)
                                .help("schema.table; may be given again (default: every table)"),
                        )
                        .arg(
                            clap::Arg::new("run-id")
                                .long("run-id")
                                .help("The orchestrator's run id (default: manual-<time>)"),
                        )
                        .arg(jobs_arg("Tables at the same time"))
                        .arg(json_lines_arg("One JSON line for each table")),
                )
                .subcommand(
                    clap::Command::new("build")
                        .about(
                            "Build and test silver with ekos-lake, and record each model (native engine)",
                        )
                        .arg(
                            clap::Arg::new("select")
                                .long("select")
                                .action(clap::ArgAction::Append)
                                .help(
                                    "A model by name; +name with all it reads, name+ with all that \
                                        reads it; may be given again (default: every model)",
                                ),
                        )
                        .arg(
                            clap::Arg::new("run-id")
                                .long("run-id")
                                .help("The orchestrator's run id (default: manual-<time>)"),
                        )
                        .arg(
                            clap::Arg::new("full-refresh")
                                .long("full-refresh")
                                .action(clap::ArgAction::SetTrue)
                                .help("Make incremental tables anew"),
                        )
                        .arg(
                            clap::Arg::new("vars")
                                .long("vars")
                                .help("Variables of the models, as one JSON object"),
                        )
                        .arg(
                            clap::Arg::new("list")
                                .long("list")
                                .action(clap::ArgAction::SetTrue)
                                .help("Build nothing: the models and what they read, as JSON"),
                        )
                        .arg(jobs_arg("Models at the same time"))
                        .arg(json_lines_arg("One JSON line for each model and test")),
                )
                .subcommand(
                    clap::Command::new("catalog")
                        .about("The Iceberg catalog of this project's tables (native engine)")
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("move")
                                .about(
                                    "Give the tables to another catalog by name alone, no data rewritten: \
                                        says which would go, and does it with --apply",
                                )
                                .arg(
                                    clap::Arg::new("to")
                                        .long("to")
                                        .required(true)
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("A lake.toml of the new catalog, with a `name` in [catalog]"),
                                )
                                .arg(
                                    clap::Arg::new("copy-files")
                                        .long("copy-files")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Copy the files too, to the new configuration's storage"),
                                )
                                .arg(
                                    clap::Arg::new("forget")
                                        .long("forget")
                                        .action(clap::ArgAction::SetTrue)
                                        .help(
                                            "Then take the names out of the old catalog, so that nobody \
                                                reads the tables as they were; the files stay",
                                        ),
                                )
                                .arg(
                                    clap::Arg::new("apply")
                                        .long("apply")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Do it, and make the new lake.toml the project's"),
                                )
                                .arg(jobs_arg("Tables at the same time")),
                        ),
                )
                .subcommand(
                    clap::Command::new("maintain")
                        .about(
                            "Compact this project's bronze and silver tables, expire old snapshots, \
                                remove files of none (native engine)",
                        )
                        .arg(days_arg("expire-days", "Snapshots older than this go (default: 7)"))
                        .arg(days_arg(
                            "retain-last",
                            "Snapshots that stay whatever their age (default: 5)",
                        ))
                        .arg(days_arg(
                            "orphan-days",
                            "Files of no snapshot go when older than this (default: 3)",
                        ))
                        .arg(jobs_arg("Tables at the same time"))
                        .arg(
                            clap::Arg::new("dry-run")
                                .long("dry-run")
                                .action(clap::ArgAction::SetTrue)
                                .help("Say what would be done, and do nothing"),
                        ),
                )
                .subcommand(
                    clap::Command::new("deletes")
                        .about(
                            "Find rows deleted at the source by a bucketed key diff, tombstone them \
                                in bronze, record the counts (RFC 0225)",
                        )
                        .arg(
                            clap::Arg::new("table")
                                .long("table")
                                .required(true)
                                .help("schema.table"),
                        )
                        .arg(
                            clap::Arg::new("run-id")
                                .long("run-id")
                                .help("The orchestrator's run id (default: manual-<time>)"),
                        )
                        .arg(
                            clap::Arg::new("accept")
                                .long("accept")
                                .action(clap::ArgAction::SetTrue)
                                .help("Apply what the mass-delete guard stopped: a person knows why"),
                        )
                        .arg(
                            clap::Arg::new("force")
                                .long("force")
                                .action(clap::ArgAction::SetTrue)
                                .help("Check now, even when an audited table is not due"),
                        ),
                )
                .subcommand(
                    clap::Command::new("sync")
                        .about(
                            "Compare the live source with the deployed plan: commit safe \
                                changes, propose the rest on branches (RFC 0194)",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("requirements")
                        .about(
                            "Step 4: mart requirements — drafted from text by the configured model \
                             or written as a description, resolved against the deployed plan, \
                             changed by the operator, approved (EKOS RFC 0215)",
                        )
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("show")
                                .about("Every requirement with its state, and one in full")
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                )
                                .arg(clap::Arg::new("mart").long("mart").help("Show this mart in full")),
                        )
                        .subcommand(
                            clap::Command::new("draft")
                                .about(
                                    "A requirement from text (drafted by the `requirements` model \
                                     task, then resolved by EKOS) or from a description file; \
                                     replaces the mart's draft",
                                )
                                .arg(
                                    clap::Arg::new("mart")
                                        .long("mart")
                                        .required(true)
                                        .help("The mart's name: lowercase letters, digits and _"),
                                )
                                .arg(clap::Arg::new("text").long("text").help("What the mart should show, in plain words"))
                                .arg(
                                    clap::Arg::new("file")
                                        .long("file")
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("A description in RFC 0195's format, used as written"),
                                )
                                .group(
                                    clap::ArgGroup::new("from")
                                        .args(["text", "file"])
                                        .required(true),
                                )
                                .arg(
                                    clap::Arg::new("allow-metered")
                                        .long("allow-metered")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Allow a metered model route for the `requirements` task"),
                                )
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who (default: $USER; the console sets it)"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("edit")
                                .about(
                                    "Change a requirement: a term's definition (an answer to its \
                                     question), a new dimension or measure, a filter added or removed",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(clap::Arg::new("term").long("term").help("The dimension or measure"))
                                .arg(clap::Arg::new("value").long("value").help("Its new definition"))
                                .arg(
                                    clap::Arg::new("dimension")
                                        .long("dimension")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Add the term as a dimension (and to the grain)"),
                                )
                                .arg(
                                    clap::Arg::new("measure")
                                        .long("measure")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Add the term as a measure"),
                                )
                                .arg(clap::Arg::new("drop-term").long("drop-term").help("A dimension or measure to remove"))
                                .arg(clap::Arg::new("filter").long("filter").help("A filter to add"))
                                .arg(clap::Arg::new("drop-filter").long("drop-filter").help("A filter to remove, as written"))
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who (default: $USER; the console sets it)"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("approve")
                                .about(
                                    "Approve a requirement whose every term resolves: committed to \
                                     marts/<mart>.md and recorded in the ledger; `gold draft` under \
                                     require-plan-approval builds only an approved one",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(clap::Arg::new("note").long("note").help("A note kept with it"))
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who approves (default: $USER; the console sets it)"),
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("gold")
                        .about("Gold marts from written descriptions (RFC 0195)")
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("draft")
                                .about(
                                    "Resolve a mart description's terms; ask about what does \
                                        not resolve, or propose the mart on a branch",
                                )
                                .arg(
                                    clap::Arg::new("description")
                                        .required(true)
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("marts/<name>.md"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("publish")
                                .about(
                                    "Gold on DuckDB (EKOS RFC 0259): build every mart into \
                                     marts.next.duckdb, run its tests, reconcile each measure \
                                     with silver in Trino, then replace the published marts \
                                     file; any failure leaves it as it was",
                                )
                                .arg(
                                    clap::Arg::new("run-id")
                                        .long("run-id")
                                        .help("The orchestrator's run (default: publish-<time>)"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("ask")
                                .about(
                                    "Triage a question's terms (EKOS RFC 0248) against the \
                                     deployed plan and the existing marts; show the SQL they \
                                     compile to. Read-only",
                                )
                                .arg(
                                    clap::Arg::new("request")
                                        .required(true)
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("A JSON request: measures, dimensions, filters (terms, never SQL)"),
                                )
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        ),
                )
                .subcommand(
                    clap::Command::new("talend")
                        .about("Talend projects into silver and gold dbt models (EKOS RFC 0268)")
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("translate")
                                .about(
                                    "Translate a Talend project into silver and gold dbt models and \
                                     propose them on a branch (EKOS RFC 0268); Trino plans every model first",
                                )
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name (see `talend scan`)"))
                                .arg(
                                    clap::Arg::new("faithful")
                                        .long("faithful")
                                        .value_name("JOB")
                                        .action(clap::ArgAction::Append)
                                        .help("Translate this job without pattern recognition, one model per output (repeatable; `all` for every job)"),
                                )
                                .arg(
                                    clap::Arg::new("locale")
                                        .long("locale")
                                        .value_name("TAG")
                                        .help("The JVM locale the jobs ran under (fr_FR, de_DE, en_GB, en_US, …): week numbers and month and day names follow it"),
                                )
                                .arg(
                                    clap::Arg::new("allow-metered")
                                        .long("allow-metered")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Let a paid model draft the gaps the translator cannot follow (RFC 0205); an Ollama route needs no flag"),
                                )
                                .arg(
                                    clap::Arg::new("out")
                                        .long("out")
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("Write into this directory instead of proposing a branch"),
                                )
                                .arg(
                                    clap::Arg::new("no-explain")
                                        .long("no-explain")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Do not plan the models on Trino"),
                                )
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("scan")
                                .about("The Talend projects under the workspace's sources, with their jobs")
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("verify")
                                .about("Compare the models' first build with what the project's own jobs wrote in the sandbox (EKOS RFC 0268 phase 3)")
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name"))
                                .arg(clap::Arg::new("run").long("run").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox runner's output directory (scripts/talend-sandbox/run.sh)"))
                                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").required(true).help("A Trino used only for this: the files and models go into its memory catalog, and are dropped after"))
                                .arg(clap::Arg::new("faithful").long("faithful").value_name("JOB").action(clap::ArgAction::Append).help("As for translate"))
                                .arg(clap::Arg::new("locale").long("locale").value_name("TAG").help("As for translate"))
                                .arg(clap::Arg::new("decimals").long("decimals").value_name("N").value_parser(clap::value_parser!(u32)).help("Round numbers half-even to N decimals on both sides before comparing; written into the report with how many values it changed (default: exact)"))
                                .arg(clap::Arg::new("fraction-digits").long("fraction-digits").value_name("N").value_parser(clap::value_parser!(u32)).help("Truncate timestamp fractions to N digits on both sides; written into the report (default: exact)"))
                                .arg(clap::Arg::new("no-mutants").long("no-mutants").action(clap::ArgAction::SetTrue).help("Skip the mutation check (EKOS RFC 0281): wrong versions of each equal model's SQL that the data must tell apart"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("gen-inputs")
                                .about("Write a project's input files again from rows generated from its jobs' IR: every filter's boundary, every join's hit and miss, the traps of each type (EKOS RFC 0281)")
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name"))
                                .arg(clap::Arg::new("plan").long("plan").value_name("FILE").requires("root").conflicts_with("like").value_parser(clap::value_parser!(std::path::PathBuf)).help("A sandbox plan (EKOS RFC 0290): <out> becomes a project root for run.py — the root's entries linked in, the plan's inputs generated, <out>/plan.json rewritten for it (run 1, `data: generated`, created tables and loads); --create-in defaults to the plan's `create_in`"))
                                .arg(clap::Arg::new("root").long("root").value_name("DIR").requires("plan").value_parser(clap::value_parser!(std::path::PathBuf)).help("The project root the plan is for (with --plan)"))
                                .arg(clap::Arg::new("like").long("like").value_name("DIR").required_unless_present_any(["catalog", "plan"]).value_parser(clap::value_parser!(std::path::PathBuf)).help("The inputs as the sandbox plan names them: each file a job reads is generated again under the same name, other files are copied"))
                                .arg(clap::Arg::new("catalog").long("catalog").value_name("FILE").value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox databases' relations (scripts/talend-sandbox/run.py --catalog): every table the jobs read and do not write gets rows in <out>/tables/<database>/ (EKOS RFC 0284)"))
                                .arg(clap::Arg::new("create-in").long("create-in").value_name("DATABASE").requires("catalog").help("The sandbox database a relation no catalog database holds is created in, by <out>/tables/<database>/create.sql"))
                                .arg(clap::Arg::new("out").long("out").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("Where the files go, in the same layout, with generated.json"))
                                .arg(clap::Arg::new("max-rows").long("max-rows").value_name("N").value_parser(clap::value_parser!(usize)).default_value("500").help("At most this many rows per source; probes past it are listed"))
                                .arg(clap::Arg::new("locale").long("locale").value_name("TAG").help("As for translate"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("land")
                                .about("Land one partition's files into the lakehouse's talend_files tables, each replaced, parsed as the project's file components read them (EKOS RFC 0285; what a Dagster partition run calls)")
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name"))
                                .arg(clap::Arg::new("folder").long("folder").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The partition's folder: every file a component's masks match is landed"))
                                .arg(clap::Arg::new("as").long("as").value_name("DIR").help("The folder as the jobs would have read it (each row's `ekos_file`); default: --folder"))
                                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").required(true).help("The lakehouse's Trino"))
                                .arg(clap::Arg::new("catalog").long("catalog").value_name("NAME").default_value("iceberg").help("The catalog dbt writes to"))
                                .arg(clap::Arg::new("locale").long("locale").value_name("TAG").help("As for translate"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("check-built")
                                .about("Compare the tables dbt built in the lakehouse with the tables the project's own jobs left in a sandbox run (EKOS RFC 0285); nothing is built")
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name"))
                                .arg(clap::Arg::new("run").long("run").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox runner's output directory"))
                                .arg(clap::Arg::new("legacy-run").long("legacy-run").value_name("RUN").default_value("r1").value_parser(["r1", "r2"]).help("Which run of the sandbox run to compare with"))
                                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").required(true).help("The lakehouse's Trino"))
                                .arg(clap::Arg::new("catalog").long("catalog").value_name("NAME").default_value("iceberg").help("The catalog dbt writes to"))
                                .arg(clap::Arg::new("locale").long("locale").value_name("TAG").help("As for translate"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("build-inventory")
                                .about("Per job, how the Linux runner would build it: a jar the Studio built, unpackaged classes, the Java the Studio generated, or not without the Studio (EKOS RFC 0284); nothing is built")
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("plan-verify")
                                .about("Print a starting sandbox plan for a project: its jobs in the order their tRunJob calls run them, the databases, inputs and context defaults they name (EKOS RFC 0284); nothing is run")
                                .arg(clap::Arg::new("talend-project").value_name("PROJECT").required(true).help("The Talend project's name"))
                                .arg(clap::Arg::new("probe").long("probe").value_name("JOB:COMPONENT").action(clap::ArgAction::Append).help("Compare the file this tFileOutputDelimited writes with the translation of the rows it receives (EKOS RFC 0286)")),
                        )
                        .subcommand(
                            clap::Command::new("report")
                                .about("The latest translation of each Talend project: models, patterns, questions, components (EKOS RFC 0268)")
                                .arg(clap::Arg::new("talend-project").long("talend-project").value_name("PROJECT").help("One project"))
                                .arg(clap::Arg::new("component").long("component").value_name("JOB:COMPONENT").help("One component of that project, with its models' SQL"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        ),
                )
                .subcommand(migration_cmd::command())
                .subcommand(migrate_cmd::command())
                .subcommand(cdc::command())
                .subcommand(
                    clap::Command::new("pentaho")
                        .about("Pentaho packages into silver and gold dbt models (RFC 0200)")
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("translate")
                                .about(
                                    "Translate a package into silver and gold dbt models and propose \
                                     them on a branch (RFC 0204); Trino plans every model first",
                                )
                                .arg(clap::Arg::new("package").required(true).help("The package's name (see `pentaho scan`)"))
                                .arg(
                                    clap::Arg::new("out")
                                        .long("out")
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("Write into this directory instead of proposing a branch"),
                                )
                                .arg(
                                    clap::Arg::new("allow-metered")
                                        .long("allow-metered")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Let a paid model draft the code steps the translator cannot follow (RFC 0205); an Ollama route needs no flag"),
                                )
                                .arg(
                                    clap::Arg::new("no-explain")
                                        .long("no-explain")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Do not plan the models on Trino"),
                                )
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("verify")
                                .about("Compare the models' first build with what Kettle wrote in the Docker sandbox (EKOS RFC 0282)")
                                .arg(clap::Arg::new("package").required(true).help("The package's name (see `pentaho scan`)"))
                                .arg(clap::Arg::new("run").long("run").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox runner's output directory (scripts/pentaho-sandbox/run.py)"))
                                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").required(true).help("A Trino used only for this: the sources and models go into its memory catalog, and are dropped after"))
                                .arg(clap::Arg::new("decimals").long("decimals").value_name("N").value_parser(clap::value_parser!(u32)).help("Round numbers half-even to N decimals on both sides before comparing; written into the report with how many values it changed (default: exact)"))
                                .arg(clap::Arg::new("fraction-digits").long("fraction-digits").value_name("N").value_parser(clap::value_parser!(u32)).help("Truncate timestamp fractions to N digits on both sides; written into the report (default: exact)"))
                                .arg(clap::Arg::new("no-mutants").long("no-mutants").action(clap::ArgAction::SetTrue).help("Skip the mutation check (EKOS RFC 0281)"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("repo")
                                .about("Write the pipeline repository `verify` checks: the translation made with a sandbox run's catalog, with the bronze lock, Dagster definitions and silver dbt project of its sources (EKOS RFC 0291)")
                                .arg(clap::Arg::new("package").required(true).help("The package's name (see `pentaho scan`)"))
                                .arg(clap::Arg::new("run").long("run").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox runner's output directory"))
                                .arg(clap::Arg::new("out").long("out").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("A new directory for the repository")),
                        )
                        .subcommand(
                            clap::Command::new("land")
                                .about("Land a sandbox run's inputs into the lakehouse, each replaced: source tables under their silver models' names, files as pentaho_files tables (EKOS RFC 0291)")
                                .arg(clap::Arg::new("package").required(true).help("The package's name (see `pentaho scan`)"))
                                .arg(clap::Arg::new("run").long("run").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox runner's output directory"))
                                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").required(true).help("The lakehouse's Trino"))
                                .arg(clap::Arg::new("catalog").long("catalog").value_name("NAME").default_value("iceberg").help("The catalog dbt writes to"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("check-built")
                                .about("Compare the tables dbt built in the lakehouse with the tables Kettle left in a sandbox run (EKOS RFC 0291); nothing is built")
                                .arg(clap::Arg::new("package").required(true).help("The package's name (see `pentaho scan`)"))
                                .arg(clap::Arg::new("run").long("run").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox runner's output directory"))
                                .arg(clap::Arg::new("trino-url").long("trino-url").value_name("URL").required(true).help("The lakehouse's Trino"))
                                .arg(clap::Arg::new("catalog").long("catalog").value_name("NAME").default_value("iceberg").help("The catalog dbt writes to"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("gen-inputs")
                                .about("Write a package's input files and source table rows from rows generated from its IR (EKOS RFC 0281/0282)")
                                .arg(clap::Arg::new("package").required(true).help("The package's name"))
                                .arg(clap::Arg::new("plan").long("plan").value_name("FILE").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox plan: its variables and inputs say where each file goes"))
                                .arg(clap::Arg::new("out").long("out").value_name("DIR").required(true).value_parser(clap::value_parser!(std::path::PathBuf)).help("Where the files go (<from>/… per input, tables/<schema>.<table>.csv), with generated.json and purposes.json"))
                                .arg(clap::Arg::new("max-rows").long("max-rows").value_name("N").value_parser(clap::value_parser!(usize)).default_value("500").help("At most this many rows per source; probes past it are listed"))
                                .arg(clap::Arg::new("catalog").long("catalog").value_name("FILE").value_parser(clap::value_parser!(std::path::PathBuf)).help("The sandbox database's column types (scripts/pentaho-sandbox/run.py --catalog), over the IR's guesses"))
                                .arg(clap::Arg::new("create").long("create").action(clap::ArgAction::SetTrue).help("Put each table in its connection's database (tables/<database>/) and create, by create.sql, every relation the queries read or the package writes that no catalog holds (EKOS RFC 0288)"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("plan-verify")
                                .about("Print a starting sandbox plan for a package: its entry jobs and the variables it reads (EKOS RFC 0282); nothing is run")
                                .arg(clap::Arg::new("package").required(true).help("The package's name"))
                                .arg(clap::Arg::new("probe").long("probe").value_name("FILE:STEP").action(clap::ArgAction::Append).help("Capture this step's output rows in the run and compare them with the step's translation (EKOS RFC 0286)")),
                        )
                        .subcommand(
                            clap::Command::new("report")
                                .about("The latest translation of each package: models, steps, fidelity, gaps (RFC 0204)")
                                .arg(clap::Arg::new("package").long("package").help("One package: its models, steps, graph and proposal"))
                                .arg(clap::Arg::new("step").long("step").requires("package").help("With --package: one step's original text and SQL (its id, transformation:step)"))
                                .arg(clap::Arg::new("json").long("json").action(clap::ArgAction::SetTrue).help("Machine-readable output")),
                        )
                        .subcommand(
                            clap::Command::new("scan")
                                .about(
                                    "Read every Pentaho package: transformations, jobs, steps by \
                                     category, links between files and what could not be read",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("reload")
                        .about(
                            "Load a table again from scratch on its next run: bronze is \
                                emptied and every source row loaded (RFC 0194)",
                        )
                        .arg(
                            clap::Arg::new("table")
                                .long("table")
                                .required(true)
                                .action(clap::ArgAction::Append)
                                .help("schema.table; repeat it"),
                        )
                        .arg(
                            clap::Arg::new("cancel")
                                .long("cancel")
                                .action(clap::ArgAction::SetTrue)
                                .help("Withdraw a reload not yet run"),
                        ),
                )
                .subcommand(
                    clap::Command::new("runs")
                        .about(
                            "Every recorded run per table and layer: time, outcome, rows, duration \
                             (EKOS RFC 0295: run history for the runbooks and NFR pages)",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("status")
                        .about(
                            "Every table's health per layer, with the facts behind it (RFC 0196)",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("install")
                        .about(
                            "Install the stack, a first project and the web console under the EKOS \
                             home, in one command (RFC 0199). Without --source: a sample `shop` \
                             database in the stack's own PostgreSQL",
                        )
                        .arg(
                            clap::Arg::new("engine")
                                .long("engine")
                                .value_parser(["trino", "native"])
                                .default_value("trino")
                                .help("trino: Trino, Polaris and SeaweedFS; native: ekos-lake, Lakekeeper and RustFS"),
                        )
                        .arg(clap::Arg::new("source").long("source").value_name("HOST:PORT/DATABASE")
                            .help("Your PostgreSQL. The password comes from --source-password-env"))
                        .arg(clap::Arg::new("source-user").long("source-user").default_value("ekos")
                            .help("A role that can read the source (a read-only one is the guarantee)"))
                        .arg(clap::Arg::new("source-password-env").long("source-password-env")
                            .default_value("EKOS_LH_SOURCE_PASSWORD")
                            .help("The variable holding the source password during the install"))
                        .arg(clap::Arg::new("name").long("name")
                            .help("The project's name (default: the database's)"))
                        .arg(clap::Arg::new("schemas").long("schemas").value_delimiter(',')
                            .help("Only these schemas (comma-separated; default: all)"))
                        .arg(clap::Arg::new("no-console").long("no-console").action(clap::ArgAction::SetTrue)
                            .help("Do not set up the web console"))
                        .arg(clap::Arg::new("no-open").long("no-open").action(clap::ArgAction::SetTrue)
                            .help("Do not open the browser"))
                        .arg(clap::Arg::new("at-login").long("at-login").action(clap::ArgAction::SetTrue)
                            .help("Start the console when you log in"))
                        .arg(clap::Arg::new("no-first-run").long("no-first-run").action(clap::ArgAction::SetTrue)
                            .help("Do not run the pipeline once after installing"))
                        .arg(clap::Arg::new("console-port").long("console-port").default_value("8000")
                            .value_parser(clap::value_parser!(u16)))
                        .arg(clap::Arg::new("uninstall").long("uninstall").action(clap::ArgAction::SetTrue)
                            .help("Stop and remove the stack (projects stay)"))
                        .arg(clap::Arg::new("purge").long("purge").action(clap::ArgAction::SetTrue)
                            .requires("uninstall")
                            .help("With --uninstall: also delete the stack's data volumes")),
                )
                .subcommand(
                    clap::Command::new("run")
                        .about(
                            "Launch the pipeline's Dagster job (default `bronze`: bronze, silver \
                             and gold) through `dagster-url` (EKOS RFC 0227)",
                        )
                        .arg(
                            clap::Arg::new("job")
                                .long("job")
                                .default_value("bronze")
                                .help("The job"),
                        )
                        .arg(
                            clap::Arg::new("location")
                                .long("location")
                                .help("The code location, when several have the job"),
                        )
                        .arg(
                            clap::Arg::new("in-process")
                                .long("in-process")
                                .action(clap::ArgAction::SetTrue)
                                .help(
                                    "Run every step in the run's process, one after another \
                                     (for pipelines of hundreds of tables)",
                                ),
                        )
                        .arg(
                            clap::Arg::new("wait")
                                .long("wait")
                                .action(clap::ArgAction::SetTrue)
                                .help("Follow the run to its end; fail unless it succeeded"),
                        )
                        .arg(
                            clap::Arg::new("asset")
                                .long("asset")
                                .help("Only this asset, by its name (a dbt model, e.g. gold__sales) — EKOS RFC 0228"),
                        ),
                )
                .subcommand(
                    clap::Command::new("marts")
                        .about(
                            "Step 7: each approved requirement's mart — proposed, merged, built \
                             through Dagster and reconciled with silver (EKOS RFC 0228)",
                        )
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("show")
                                .about("Every mart with its state, and one in full")
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                )
                                .arg(clap::Arg::new("mart").long("mart").help("Show this mart in full")),
                        )
                        .subcommand(
                            clap::Command::new("dashboards")
                                .about(
                                    "The BI dashboards that read a gold mart, each with its link into the \
                                     console's BI page (EKOS RFC 0320; reads the ledger only)",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("graph")
                                .about(
                                    "The mart as a chain of steps, each joined to the term it was \
                                     compiled from (EKOS RFC 0257)",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(
                                    clap::Arg::new("proposed")
                                        .long("proposed")
                                        .action(clap::ArgAction::SetTrue)
                                        .help(
                                            "Draw what the compiler writes from the description now, \
                                             not the committed model",
                                        ),
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output (ekos.transformation-graph/1)"),
                                ),
                        )
                        .subcommand({
                            let opt = |id: &'static str, help: &'static str| {
                                clap::Arg::new(id).long(id).help(help)
                            };
                            clap::Command::new("edit")
                                .about(
                                    "Change a mart on a step of its chain: a filter, a join's path, a \
                                     dimension or a measure — previewed, gated, and recorded as a change \
                                     to its requirement (EKOS RFC 0257)",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(
                                    clap::Arg::new("step")
                                        .long("step")
                                        .required(true)
                                        .value_parser(clap::value_parser!(u32))
                                        .help("The step the edit is made on (its number in `marts graph`)"),
                                )
                                .arg(opt("edit", "The edit as JSON (the assistant's form)"))
                                .arg(opt("add-filter", "A filter to add: table.column <op> value"))
                                .arg(opt("change-filter", "A filter to change, as written (with --to)"))
                                .arg(opt("to", "The changed filter"))
                                .arg(opt("drop-filter", "A filter to remove, as written"))
                                .arg(opt("join-term", "The term whose join path changes (with --via)"))
                                .arg(opt("via", "The declared foreign key to join along: table.column"))
                                .arg(opt("add-dimension", "A dimension to add (with --definition)"))
                                .arg(opt("drop-dimension", "A dimension to remove"))
                                .arg(opt("add-measure", "An additive measure to add (with --definition)"))
                                .arg(opt("drop-measure", "A measure to remove"))
                                .arg(opt("change-measure", "A measure whose definition changes (with --definition): modifying"))
                                .arg(opt("definition", "The new term's definition"))
                                .arg(
                                    clap::Arg::new("preview")
                                        .long("preview")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Show the chain before and after, the counts and the gates; change nothing"),
                                )
                                .arg(
                                    clap::Arg::new("confirm")
                                        .long("confirm")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Confirm a modifying change (existing rows or values change)"),
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                )
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who (default: $USER; the console sets it)"),
                                )
                        })
                        .subcommand(
                            clap::Command::new("suggest")
                                .about(
                                    "Ask the local assistant to turn what you want on a step into one \
                                     proposed edit, a question, or \"not expressible\" (EKOS RFC 0257; \
                                     a local Ollama only; nothing is recorded)",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(
                                    clap::Arg::new("step")
                                        .long("step")
                                        .required(true)
                                        .value_parser(clap::value_parser!(u32))
                                        .help("The step (its number in `marts graph`)"),
                                )
                                .arg(clap::Arg::new("request").long("request").required(true).help("What you want, in your words"))
                                .arg(clap::Arg::new("model").long("model").help("The Ollama model (default: gold-model, else llama3)"))
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("rows")
                                .about(
                                    "The mart's chain with the rows each step passes, counted on \
                                     the engine now: aggregates only, small cells hidden, not stored \
                                     (EKOS RFC 0257)",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(
                                    clap::Arg::new("proposed")
                                        .long("proposed")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Count what the compiler writes now, not the committed model"),
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("propose")
                                .about("Draft the mart from its approved requirement onto a proposal branch")
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart")),
                        )
                        .subcommand(
                            clap::Command::new("merge")
                                .about(
                                    "Merge the mart's proposal into the pipeline: the approval of the \
                                     generated model (a ledger fact)",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(clap::Arg::new("note").long("note").help("A note kept with it"))
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who approves (default: $USER; the console sets it)"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("build")
                                .about("Build the mart and run its tests through Dagster")
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart"))
                                .arg(
                                    clap::Arg::new("wait")
                                        .long("wait")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Follow the run to its end"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("reconcile")
                                .about(
                                    "Each additive measure's total in the mart and the same aggregate \
                                     over silver, read on Trino and recorded",
                                )
                                .arg(clap::Arg::new("mart").long("mart").required(true).help("The mart")),
                        ),
                )
                .subcommand(
                    clap::Command::new("docs")
                        .about(
                            "Step 2: the source-estate documentation, generated from the ledger and \
                             published to the project's documentation store (EKOS RFC 0230)",
                        )
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("show")
                                .about("The latest generation, the store, the latest publish and dry run")
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("generate")
                                .about(
                                    "Write the project's documentation into [docs] output: the \
                                     estate from the ledger and lakehouse-docs' pages, composed \
                                     (EKOS RFC 0292)",
                                )
                                .arg(
                                    clap::Arg::new("narrate")
                                        .long("narrate")
                                        .action(clap::ArgAction::SetTrue)
                                        .help(
                                            "EKOS RFC 0298: a model rewrites the guide's \"what it \
                                             is\" paragraphs from their facts ([llm] in ekos.toml); \
                                             every sentence must cite them, or the template text \
                                             stays. Answers are cached by their facts",
                                        ),
                                )
                                .arg(
                                    clap::Arg::new("allow-metered")
                                        .long("allow-metered")
                                        .action(clap::ArgAction::SetTrue)
                                        .requires("narrate")
                                        .help("With --narrate: allow a model that is not local (the call may be billed)"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("check")
                                .about(
                                    "EKOS RFC 0297: is the generated documentation still true — \
                                     ledger, twin and manual-section drift, coverage; with --live \
                                     also the source against the documented physical model. Exit \
                                     1 on any finding",
                                )
                                .arg(
                                    clap::Arg::new("live")
                                        .long("live")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Also read the source catalog and compare it with the deployed plan"),
                                )
                                .arg(
                                    clap::Arg::new("min-must")
                                        .long("min-must")
                                        .value_name("PCT")
                                        .value_parser(clap::value_parser!(f64))
                                        .help("A finding when fewer Must artifacts are generated"),
                                )
                                .arg(
                                    clap::Arg::new("readability")
                                        .long("readability")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("EKOS RFC 0298: also run the readability rules R1–R15 (warnings)"),
                                )
                                .arg(
                                    clap::Arg::new("strict")
                                        .long("strict")
                                        .action(clap::ArgAction::SetTrue)
                                        .requires("readability")
                                        .help("With --readability: every warning is a failure"),
                                )
                                .arg(
                                    clap::Arg::new("reader-eval")
                                        .long("reader-eval")
                                        .value_name("FILE")
                                        .value_parser(clap::value_parser!(std::path::PathBuf))
                                        .help("EKOS RFC 0298: newcomer questions, each answered near the top of a page"),
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("twin")
                                .about(
                                    "EKOS RFC 0297: where the machine-readable twin (_model/) goes, \
                                     saved as [docs.twin] publish in ekos.toml",
                                )
                                .args(["repo", "wiki", "both", "none"].map(|c| {
                                    clap::Arg::new(c).long(c).action(clap::ArgAction::SetTrue).help(match c {
                                        "repo" => "Keep it in the repository; no wiki receives it",
                                        "wiki" => "Let the publishers attach it to the wiki",
                                        "both" => "Keep it in the repository and attach it to the wiki",
                                        _ => "Write none",
                                    })
                                }))
                                .group(
                                    clap::ArgGroup::new("choice")
                                        .args(["repo", "wiki", "both", "none"])
                                        .required(true),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("publish")
                                .about("Publish the generated pages to the documentation store")
                                .arg(
                                    clap::Arg::new("dry-run")
                                        .long("dry-run")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Show what would change; send nothing"),
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("extraction")
                        .about(
                            "Step 5: the extraction plan with step 3's decisions, the operator's \
                             changes per table, and its approval (EKOS RFC 0226)",
                        )
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("show")
                                .about(
                                    "The proposed plan as it would be built, the changes and the \
                                     approval, from the state directory (no source read)",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                )
                                .arg(
                                    clap::Arg::new("table")
                                        .long("table")
                                        .help("Also show this table's evidence and columns"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("change")
                                .about(
                                    "Change how one table is extracted; applied to every later \
                                     plan until undone, used once the plan is approved",
                                )
                                .arg(
                                    clap::Arg::new("table")
                                        .long("table")
                                        .required(true)
                                        .help("`schema.table`, or the table's name when it is unique"),
                                )
                                .arg(
                                    clap::Arg::new("full")
                                        .long("full")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Load the table in full"),
                                )
                                .arg(
                                    clap::Arg::new("incremental")
                                        .long("incremental")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Load it incrementally on the application watermark (needs --reason when the facts keep it full)"),
                                )
                                .arg(
                                    clap::Arg::new("cdc")
                                        .long("cdc")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Stream it with ekos-cdc (EKOS RFC 0303; needs [extensions.lakehouse.cdc], a key and no LOB column)"),
                                )
                                .arg(
                                    clap::Arg::new("deletes-every-run")
                                        .long("deletes-every-run")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Look for its deletes on every run"),
                                )
                                .arg(
                                    clap::Arg::new("deletes-audit")
                                        .long("deletes-audit")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Audit its deletes periodically"),
                                )
                                .arg(
                                    clap::Arg::new("keep-purged")
                                        .long("keep-purged")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Keep rows the source purges"),
                                )
                                .arg(
                                    clap::Arg::new("remove-purged")
                                        .long("remove-purged")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Remove rows the source purges"),
                                )
                                .arg(
                                    clap::Arg::new("keep")
                                        .long("keep")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Keep the planned mode: answers the table's writer warnings (EKOS RFC 0256) so they do not return until their evidence changes"),
                                )
                                .arg(
                                    clap::Arg::new("undo")
                                        .long("undo")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Remove every change to the table"),
                                )
                                .group(
                                    clap::ArgGroup::new("what")
                                        .args([
                                            "full",
                                            "incremental",
                                            "cdc",
                                            "deletes-every-run",
                                            "deletes-audit",
                                            "keep-purged",
                                            "remove-purged",
                                            "keep",
                                            "undo",
                                        ])
                                        .required(true),
                                )
                                .arg(clap::Arg::new("reason").long("reason").help("Why"))
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who decides (default: $USER; the console sets it)"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("approve")
                                .about(
                                    "Approve the plan as it would be built now: a ledger fact with \
                                     its digest; `generate` under require-plan-approval builds only it",
                                )
                                .arg(
                                    clap::Arg::new("table")
                                        .long("table")
                                        .action(clap::ArgAction::Append)
                                        .help(
                                            "Approve only this table (schema.table; repeatable); the \
                                             others keep the last approval (EKOS RFC 0260 X5)",
                                        ),
                                )
                                .arg(clap::Arg::new("note").long("note").help("A note kept with it"))
                                .arg(
                                    clap::Arg::new("by")
                                        .long("as")
                                        .help("Who approves (default: $USER; the console sets it)"),
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("graph")
                        .about("ekos-flow's graph of the pipeline repository (EKOS RFC 0312 §3)")
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("show")
                                .about(
                                    "The graph's assets by kind, its schedules and the pipeline's steps with what \
                                     each needs (EKOS RFC 0320's Flow page). Reads only",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("health")
                                .about("Whether there is a pipeline repository to read: `{ok, reason}` (the Flow page's check)")
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("runs")
                                .about(
                                    "ekos-flow's runs from its state store (EKOS_FLOW_STATE, else the pipeline \
                                     repository's .ekos-flow/state.sqlite): status, steps, the first failure. Reads only",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("check")
                                .about(
                                    "The graph against the lineage EKOS compiled from the same files: \
                                     edges only one side has, with the line the ledger read. Reads only",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("tables")
                        .about(
                            "The deployed plan: each table's load mode, watermark and columns not \
                             landed exactly, the refused tables and where the stack is (RFC 0199)",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("policies")
                        .about(
                            "EKOS RFC 0318 §5.1: the catalog's approved policies as the SQL endpoint \
                             applies them (row filters, column masks; labelled columns masked unless granted)",
                        )
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("compile")
                                .about(
                                    "Compile the approved policies with the catalog's labels and write the \
                                     endpoint's document (`[endpoint] policies`), tables named as the lake serves them",
                                )
                                .arg(clap::Arg::new("out").long("out").help(
                                    "Where to write it (default <state>/lakehouse/endpoint-policies.json)",
                                ))
                                .arg(clap::Arg::new("as-of").long("as-of").help(
                                    "The day expiry is decided against (YYYY-MM-DD; default today)",
                                ))
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Print the document"),
                                ),
                        ),
                )
                .subcommand(
                    clap::Command::new("trace")
                        .about(
                            "One measure from a chart to the mart, silver, bronze, the source column, \
                             the code that writes it and the migration scripts that changed it \
                             (EKOS RFC 0326). Reads only",
                        )
                        .arg(clap::Arg::new("mart").long("mart").help("The mart (or give --dashboard)"))
                        .arg(clap::Arg::new("measure").long("measure").help(
                            "The measure (default with --chart: the chart's only measure)",
                        ))
                        .arg(
                            clap::Arg::new("dashboard")
                                .long("dashboard")
                                .requires("chart")
                                .help("A published dashboard's key: start the trace at its chart"),
                        )
                        .arg(clap::Arg::new("chart").long("chart").help("The chart's title or key"))
                        .arg(
                            clap::Arg::new("superset-chart")
                                .long("superset-chart")
                                .conflicts_with_all(["dashboard", "mart"])
                                .help(
                                    "A Superset chart's id: trace every measure it shows, from \
                                     `dashboards sync`'s record (EKOS RFC 0319)",
                                ),
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("spec")
                        .about(
                            "The specification as one Markdown document: marts, sources, extraction, \
                             schedule, checks, review, approvals with dates, open items (RFC 0260)",
                        )
                        .arg(
                            clap::Arg::new("out")
                                .long("out")
                                .value_name("FILE")
                                .help("Write the document here instead of printing it"),
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("The gathered inputs as JSON"),
                        ),
                )
                .subcommand(
                    clap::Command::new("proposals")
                        .about(
                            "Schema changes and gold marts waiting for a merge, from the pipeline \
                             repository's branches (RFC 0199)",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("dashboards")
                        .about(
                            "Whether each published Superset dashboard can be trusted today: the \
                             state of the data behind every chart (EKOS RFC 0258)",
                        )
                        .subcommand_required(true)
                        .subcommand(
                            clap::Command::new("status")
                                .about("Dashboards and charts with their state, evidence and data as of")
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(clap::Command::new("sync").about(
                            "Read the dashboards, charts and datasets from Superset (reads only) and \
                             record which tables each chart reads",
                        ))
                        .subcommand(
                            clap::Command::new("publish-health")
                                .about(
                                    "Write each dashboard's state onto it in Superset: a header and \
                                     the certification (needs superset-header = true)",
                                )
                                .arg(
                                    clap::Arg::new("dry-run")
                                        .long("dry-run")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Say what would change; write nothing"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("access")
                                .about(
                                    "The catalog's grants as Superset roles `ekos:<group>`: access to the SQL \
                                     endpoint's connection and the datasets the grants reach; drift put back \
                                     (EKOS RFC 0318; needs superset-access = true)",
                                )
                                .arg(clap::Arg::new("policies").long("policies").help(
                                    "The endpoint's policy document (default <state>/lakehouse/endpoint-policies.json)",
                                ))
                                .arg(
                                    clap::Arg::new("dry-run")
                                        .long("dry-run")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Say what would change; write nothing"),
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("list")
                                .about(
                                    "Every Superset dashboard with its bundle key (if any), author and \
                                     open change branches (EKOS RFC 0319; reads the ledger and the \
                                     pipeline repository)",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("charts")
                                .about(
                                    "Every recorded chart with the mart and measures its trace \
                                     follows (EKOS RFC 0319; reads the ledger only)",
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommand(
                            clap::Command::new("datasets")
                                .about(
                                    "Give each gold mart its dataset in Superset with descriptions, \
                                     metrics, owners and certification from the ledger (EKOS RFC \
                                     0319; needs superset-datasets = true)",
                                )
                                .arg(
                                    clap::Arg::new("dry-run")
                                        .long("dry-run")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Say what would change; write nothing"),
                                )
                                .arg(
                                    clap::Arg::new("json")
                                        .long("json")
                                        .action(clap::ArgAction::SetTrue)
                                        .help("Machine-readable output"),
                                ),
                        )
                        .subcommands(dashboard_cli::commands()),
                )
                .subcommand(
                    clap::Command::new("alert")
                        .about("Post each health transition once to the alert webhook (RFC 0196)"),
                )
                .subcommand(
                    clap::Command::new("metrics").about(
                        "Push health as OpenTelemetry metrics to the OTLP endpoint (RFC 0196)",
                    ),
                )
                .subcommand(
                    clap::Command::new("check")
                        .about(
                            "Measure the generated project: lineage through the compiled \
                                ledger, test and documentation coverage, drift from generated, \
                                lint (RFC 0193)",
                        )
                        .arg(
                            clap::Arg::new("lint")
                                .long("lint")
                                .action(clap::ArgAction::SetTrue)
                                .help("Also lint: sqlfluff (must be on PATH), or the engine's parser for a native project"),
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                )
                .subcommand(
                    clap::Command::new("run-report")
                        .about("Record one load run reported by the orchestrator (RFC 0192)")
                        .arg(
                            clap::Arg::new("table")
                                .long("table")
                                .required_unless_present("dbt-results")
                                .help("schema.table"),
                        )
                        .arg(
                            clap::Arg::new("run-id")
                                .long("run-id")
                                .required(true)
                                .help("The run id"),
                        )
                        .arg(
                            clap::Arg::new("status")
                                .long("status")
                                .required_unless_present("dbt-results")
                                .value_parser(["ok", "failed"])
                                .help("How the load ended"),
                        )
                        .arg(
                            clap::Arg::new("layer")
                                .long("layer")
                                .default_value("bronze")
                                .value_parser(["bronze", "silver", "gold"])
                                .help("The layer the run wrote"),
                        )
                        .arg(
                            clap::Arg::new("dbt-results")
                                .long("dbt-results")
                                .value_parser(clap::value_parser!(std::path::PathBuf))
                                .help(
                                    "dbt's target/ directory: record every model's build and tests",
                                ),
                        )
                        .arg(
                            clap::Arg::new("rows")
                                .long("rows")
                                .value_parser(clap::value_parser!(i64))
                                .help("Rows written"),
                        )
                        .arg(
                            clap::Arg::new("duration-ms")
                                .long("duration-ms")
                                .value_parser(clap::value_parser!(u64))
                                .help("Load duration"),
                        )
                        .arg(
                            clap::Arg::new("snapshot-id")
                                .long("snapshot-id")
                                .help("Iceberg snapshot written"),
                        )
                        .arg(
                            clap::Arg::new("message")
                                .long("message")
                                .help("Error text for a failed run"),
                        ),
                )
                .subcommand(
                    clap::Command::new("doctor")
                        .about(
                            "Check that every service of the lakehouse stack in \
                             [extensions.lakehouse] answers",
                        )
                        .arg(
                            clap::Arg::new("json")
                                .long("json")
                                .action(clap::ArgAction::SetTrue)
                                .help("Machine-readable output"),
                        ),
                ),
        ]
    }

    /// RFC 0199: the Lakehouse tab of the web console (EKOS RFC 0198).
    fn console_pages(&self) -> Vec<ekos::extension::ConsolePage> {
        console::pages()
    }

    /// RFC 0199: `ekos-lakehouse --version` names this binary, then the EKOS it is built on.
    fn binary(&self) -> Option<(&'static str, &'static str)> {
        Some(("ekos-lakehouse", env!("CARGO_PKG_VERSION")))
    }

    fn workflow_steps(
        &self,
        ctx: &ekos::extension::WorkflowContext<'_>,
    ) -> Vec<ekos_semantic::workflow::Step> {
        workflow::workflow_steps(ctx, &self.engines)
    }

    fn command_classes(&self) -> Vec<(&'static str, Class, bool)> {
        // Reaches services outside the EKOS home (RFC 0186): the source database among them.
        vec![
            ("lakehouse doctor", Class::External, false),
            // Both read the live source catalog.
            ("lakehouse plan", Class::External, false),
            ("lakehouse generate", Class::External, false),
            // Reads the source and bronze, writes facts to the project's ledger.
            ("lakehouse reconcile", Class::External, false),
            ("lakehouse run-report", Class::Write, false),
            // Reads the source, writes tombstones to bronze; `--accept` overrides the mass-delete
            // guard, a person's decision.
            ("lakehouse deletes", Class::Admin, false),
            // The native engine's steps: the source is read, the lake and the ledger written. Nothing a
            // person decides is in them; the mass-delete guard stops `load` too.
            ("lakehouse load", Class::External, false),
            // Rewrites ekos.toml and the pipeline repository with `--apply`.
            ("lakehouse switch", Class::Admin, false),
            ("lakehouse build", Class::External, false),
            ("lakehouse maintain", Class::External, false),
            // Changes whose the tables are, and the project's lake.toml.
            ("lakehouse catalog move", Class::Admin, false),
            ("lakehouse status", Class::Read, false),
            ("lakehouse runs", Class::Read, false),
            // EKOS RFC 0287: an answer and a sign-off are a person's; the pack is written from
            // ledger facts into a directory.
            ("lakehouse migration answer", Class::Review, false),
            ("lakehouse migration sign-off", Class::Review, false),
            ("lakehouse migration evidence", Class::Write, false),
            // EKOS RFC 0288: status reads the ledger and the state directory; run compiles the
            // ledger, translates, verifies on a throwaway Trino and writes the pack.
            ("lakehouse migrate status", Class::Read, false),
            ("lakehouse migrate run", Class::External, false),
            // EKOS RFC 0303: preflight and run reach the source; run also writes bronze (through
            // ekos-cdc) and progress facts; status reads bronze's table properties.
            ("lakehouse cdc preflight", Class::External, false),
            ("lakehouse cdc run", Class::External, false),
            ("lakehouse cdc status", Class::Read, false),
            // EKOS RFC 0320 (P7.13): the console's Capture page and its module check.
            ("lakehouse cdc overview", Class::Read, false),
            ("lakehouse cdc health", Class::Read, false),
            // EKOS RFC 0304: writes one row to the source's signal table (as the capture user).
            ("lakehouse cdc resnapshot", Class::External, false),
            ("lakehouse tables", Class::Read, false),
            ("lakehouse trace", Class::Read, false),
            // EKOS RFC 0318 §5.1 (P6.17): writes the endpoint's policy file in the project's state.
            ("lakehouse policies compile", Class::Write, false),
            // EKOS RFC 0312 P5.5: the repository's files and the compiled model, read only.
            ("lakehouse graph check", Class::Read, false),
            ("lakehouse graph show", Class::Read, false),
            ("lakehouse graph runs", Class::Read, false),
            ("lakehouse graph health", Class::Read, false),
            // Starts a Dagster run: the source is read and bronze written (RFC 0227).
            ("lakehouse run", Class::External, false),
            // RFC 0226: the state directory only. A change and an approval are a person's.
            ("lakehouse extraction show", Class::Read, false),
            ("lakehouse extraction change", Class::Review, false),
            ("lakehouse extraction approve", Class::Review, false),
            // RFC 0215: the state directory and the deployed plan. A draft from text calls the
            // `requirements` model task, which may be metered. A change (an answer to a
            // question) and an approval are a person's, as in step 5; an approval commits
            // marts/<mart>.md to the pipeline repository.
            ("lakehouse requirements show", Class::Read, false),
            ("lakehouse requirements draft", Class::External, true),
            ("lakehouse requirements edit", Class::Review, false),
            ("lakehouse requirements approve", Class::Review, false),
            // RFC 0228: show reads the repository and the state dir; propose plans on Trino (and
            // may call the local model for a prose term); merging the proposal is the approval;
            // build launches Dagster; reconcile reads aggregates on Trino.
            ("lakehouse docs show", Class::Read, false),
            ("lakehouse docs generate", Class::Write, false),
            ("lakehouse docs publish", Class::External, false),
            // EKOS RFC 0297: `--live` reads the source catalog.
            ("lakehouse docs check", Class::External, false),
            // Edits ekos.toml: where the machine-readable twin may go.
            ("lakehouse docs twin", Class::Admin, false),
            ("lakehouse marts show", Class::Read, false),
            // EKOS RFC 0320 (P7.16): the mart's dashboards, from the ledger.
            ("lakehouse marts dashboards", Class::Read, false),
            // EKOS RFC 0257: reads the repository and the deployed plan only.
            ("lakehouse marts graph", Class::Read, false),
            // EKOS RFC 0257 §3.3: counts on the engine (aggregates only, never stored).
            ("lakehouse marts rows", Class::External, false),
            // EKOS RFC 0257 §3.5: changes a requirement after the engine gates; a person's act.
            ("lakehouse marts edit", Class::Review, false),
            // EKOS RFC 0257 §3.6: a local model proposes; nothing is recorded.
            ("lakehouse marts suggest", Class::External, true),
            ("lakehouse marts propose", Class::External, true),
            ("lakehouse marts merge", Class::Review, false),
            ("lakehouse marts build", Class::External, false),
            ("lakehouse marts reconcile", Class::External, false),
            ("lakehouse install", Class::Local, false),
            ("lakehouse proposals", Class::Read, false),
            // RFC 0260 §2.4: reads the requirements, the plans, the ledger's review; writes only
            // the file it is given.
            ("lakehouse spec", Class::Read, false),
            // Reach a webhook / a collector outside the home.
            ("lakehouse alert", Class::External, false),
            // EKOS RFC 0258: status reads the ledger only; sync reads Superset and records facts;
            // publish-health writes a header and the certification onto dashboards in Superset.
            ("lakehouse dashboards status", Class::Read, false),
            ("lakehouse dashboards sync", Class::External, false),
            (
                "lakehouse dashboards publish-health",
                Class::External,
                false,
            ),
            // EKOS RFC 0319 (P7.9): the recorded charts, from the ledger and the marts' files.
            ("lakehouse dashboards charts", Class::Read, false),
            // EKOS RFC 0319 (P7.11): the dashboards a change can start from.
            ("lakehouse dashboards list", Class::Read, false),
            // EKOS RFC 0318 §5.1 (P6.18, P7.15): writes roles in Superset.
            ("lakehouse dashboards access", Class::External, false),
            // EKOS RFC 0319 (P7.8): writes datasets in Superset from the ledger.
            ("lakehouse dashboards datasets", Class::External, false),
            // EKOS RFC 0258 phases 1, 2, 4, 5 (and RFC 0248 §2.4's bundle): every write reaches
            // Superset (and the engine for a sandbox mart build); a merge is a person's decision.
            ("lakehouse dashboards publish", Class::External, false),
            ("lakehouse dashboards change", Class::External, false),
            ("lakehouse dashboards revert", Class::External, false),
            ("lakehouse dashboards versions", Class::Read, false),
            ("lakehouse dashboards diff", Class::Read, false),
            ("lakehouse dashboards branches", Class::Read, false),
            ("lakehouse dashboards review", Class::External, false),
            ("lakehouse dashboards request-merge", Class::External, false),
            ("lakehouse dashboards merge", Class::Review, false),
            ("lakehouse dashboards close", Class::External, false),
            ("lakehouse dashboards drift", Class::External, false),
            ("lakehouse dashboards republish", Class::External, false),
            ("lakehouse dashboards adopt", Class::External, false),
            ("lakehouse metrics", Class::External, false),
            // Reads the live source; commits and branches in the pipeline repository.
            ("lakehouse sync", Class::External, false),
            // Empties a bronze table on its next run: its rows are loaded again from the source.
            ("lakehouse reload", Class::Admin, false),
            // Calls the configured (local) model for prose terms.
            ("lakehouse gold draft", Class::External, true),
            // EKOS RFC 0248: reads the deployed plan and the marts' descriptions; no model, no write.
            ("lakehouse gold ask", Class::Read, false),
            // EKOS RFC 0259: runs dbt-duckdb (reads the Iceberg catalog), reads Trino, replaces
            // the marts file and records runs and reconciliations in the ledger.
            ("lakehouse gold publish", Class::External, false),
            // Reads the repository and the ledger; writes metric facts.
            ("lakehouse check", Class::Write, false),
            // Reads the project's own source files (redacted), nothing else.
            ("lakehouse pentaho scan", Class::Read, false),
            // Reads the source files and the deployed plan, plans on Trino, branches the repository.
            ("lakehouse pentaho translate", Class::External, true),
            // Reads translation reports from the pipeline repository (files and branches).
            ("lakehouse pentaho report", Class::Read, false),
            // EKOS RFC 0282: reaches a Trino and reads a sandbox run's output.
            ("lakehouse pentaho verify", Class::External, false),
            // Reads the package (redacted) and writes generated files where it is told.
            ("lakehouse pentaho gen-inputs", Class::Local, false),
            // EKOS RFC 0291: reads the package and a sandbox run, writes a repository where told.
            ("lakehouse pentaho repo", Class::Local, false),
            // EKOS RFC 0291: writes the run's inputs into the lakehouse through its Trino.
            ("lakehouse pentaho land", Class::External, false),
            // EKOS RFC 0291: reads the lakehouse through its Trino and a sandbox run.
            ("lakehouse pentaho check-built", Class::External, false),
            // Reads the package (redacted); prints.
            ("lakehouse pentaho plan-verify", Class::Read, false),
            // EKOS RFC 0268: reads the project's own source files (redacted), nothing else.
            ("lakehouse talend scan", Class::Read, false),
            ("lakehouse talend report", Class::Read, false),
            // Reaches a Trino and reads a sandbox run's output.
            ("lakehouse talend verify", Class::External, false),
            ("lakehouse talend gen-inputs", Class::Local, false),
            // EKOS RFC 0284: read the project's files (redacted); print.
            ("lakehouse talend build-inventory", Class::Read, false),
            ("lakehouse talend land", Class::External, false),
            ("lakehouse talend check-built", Class::External, false),
            ("lakehouse talend plan-verify", Class::Read, false),
            // Reads the source files and the deployed plan, plans on Trino, branches the
            // repository. No model call.
            ("lakehouse talend translate", Class::External, false),
        ]
    }

    async fn run_command(
        &self,
        _name: &str,
        matches: &clap::ArgMatches,
        ctx: &CommandContext<'_>,
    ) -> anyhow::Result<()> {
        let engines = &self.engines;
        match matches.subcommand() {
            Some(("doctor", m)) => {
                let settings = settings_in(ctx, engines)?;
                let mut checks = doctor::run(&settings).await;
                let redaction = ctx.config.redaction_config();
                checks.extend(off_runtime(|| Ok(doctor::deep(&settings, &redaction)))?);
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&checks)?);
                } else {
                    print!("{}", doctor::render(&checks));
                }
                doctor::verdict(&checks)
            }
            Some(("plan", m)) => {
                let settings = settings_in(ctx, engines)?;
                let f = fresh(&settings, ctx, &pipeline_dir(&settings, ctx))?;
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string_pretty(&f.plan)?);
                } else {
                    print!("{}", plan_cmd::render_summary(&f.plan));
                    print_final(&f);
                }
                Ok(())
            }
            Some(("generate", m)) => {
                let settings = settings_in(ctx, engines)?;
                workflow::gate(&settings, ctx)?;
                let out = match m.get_one::<std::path::PathBuf>("out") {
                    Some(o) => ctx.invoked_from.join(o),
                    None => pipeline_dir(&settings, ctx),
                };
                if let Ok(deployed) = plan_cmd::read_lock(&out) {
                    switch::same_engine(&deployed, &settings)?;
                }
                let mut silver = settings.silver_settings();
                let plan = if m.get_flag("from-lock") {
                    silver = deployed_silver(ctx, &settings)?;
                    plan_cmd::read_lock_for(&out, &settings)?
                } else {
                    let f = fresh(&settings, ctx, &out)?;
                    print_final(&f);
                    let (plan, held) = plan_gate(&settings, ctx, &f, &out)?;
                    for h in &held {
                        println!("held: {h}");
                    }
                    silver.pii = f.masks.clone();
                    plan
                };
                let reload = match plan_cmd::read_lock(&out) {
                    Ok(deployed) => sync::expression_changes(&deployed, &plan),
                    Err(_) => Vec::new(),
                };
                let w = plan_cmd::write(&plan, &silver, &settings.duckdb_gold(), &out)?;
                sync::commit_generated(&out, "lakehouse: generate")?;
                // RFC 0227: rows written by an old expression are never rewritten incrementally.
                let reload = if reload.is_empty() {
                    reload
                } else {
                    sync::request_reload(&out, &plan, &reload, false)?
                };
                for t in reload {
                    println!("reload requested: {t} — a column's load expression changed");
                }
                let n = w.files;
                print!("{}", plan_cmd::render_summary(&plan));
                print!("{}", plan_cmd::render_silver_report(&w.silver));
                for k in &w.kept {
                    println!("kept (edited by hand, not regenerated): {k}");
                }
                for r in &w.removed {
                    println!("removed (no longer in the plan): {r}");
                }
                println!("wrote {n} files under {}", out.display());
                off_runtime(|| {
                    run_cmd::reload_after(settings.dagster_url.as_deref(), &out);
                    Ok(())
                })
            }
            Some(("switch", m)) => switch_cmd(ctx, m, engines).await,
            Some(("load", m)) => native_load(ctx, m, engines),
            Some(("build", m)) => native_build(ctx, m, engines),
            Some(("maintain", m)) => native_maintain(ctx, m, engines),
            Some(("catalog", m)) => match m.subcommand() {
                Some(("move", m)) => catalog_move(ctx, m, engines),
                other => anyhow::bail!("unknown catalog command {other:?}"),
            },
            Some(("deletes", m)) => deletes_cmd(ctx, m, engines),
            Some(("extraction", m)) => extraction_cmd(ctx, m, engines),
            Some(("docs", m)) => docs::cmd(ctx, m, engines),
            Some(("requirements", m)) => requirements_cmd(ctx, m, engines).await,
            Some(("marts", m)) => marts_cmd(ctx, m, engines).await,
            Some(("dashboards", m)) => dashboards_cmd(ctx, m, engines),
            Some(("run", m)) => {
                let settings = settings_in(ctx, engines)?;
                let Some(url) = settings.dagster_url.clone() else {
                    anyhow::bail!("no dagster-url in [extensions.lakehouse]");
                };
                let job = m.get_one::<String>("job").cloned().unwrap_or_default();
                let location = m.get_one::<String>("location").cloned();
                let wait = m.get_flag("wait");
                let in_process = m.get_flag("in-process");
                let asset = m.get_one::<String>("asset").cloned();
                let repo = pipeline_dir(&settings, ctx);
                off_runtime(|| {
                    // A run launched on definitions older than the repository builds the old
                    // pipeline (EKOS RFC 0260 demo, gap 7).
                    if let Err(e) = run_cmd::reload_if_changed(&url, &repo, &job) {
                        eprintln!("warning: Dagster was not reloaded before the run: {e}");
                    }
                    run_cmd::run(
                        &url,
                        &job,
                        location.as_deref(),
                        in_process,
                        wait,
                        asset.as_deref(),
                    )
                })
                .map(|_| ())
            }
            Some(("reconcile", m)) => {
                let settings = settings_in(ctx, engines)?;
                let plan = plan_cmd::read_lock_for(&pipeline_dir(&settings, ctx), &settings)?;
                let wanted: Vec<String> = m
                    .get_many::<String>("table")
                    .map(|v| v.cloned().collect())
                    .unwrap_or_default();
                let run = run_of(m);
                let cdc_dir = cdc::state_dir(ctx);
                let results = off_runtime(|| {
                    let c = reconcile::Comparison::open(&settings, &plan, &run)?;
                    c.wait_for_stream(&cdc_dir, &wanted)?;
                    let of = |t: &&ekos_lakehouse_bronze::TablePlan| {
                        wanted.is_empty() || wanted.contains(&format!("{}.{}", t.schema, t.table))
                    };
                    plan.tables
                        .iter()
                        .filter(of)
                        .map(|t| c.compare(t))
                        .collect::<Result<Vec<_>, _>>()
                })?;
                if results.is_empty() {
                    anyhow::bail!("no planned table matches {wanted:?}");
                }
                let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
                for (r, q) in &results {
                    facts::record_reconciliation(store.as_ref(), &run, r, q)?;
                }
                let reports: Vec<&reconcile::Reconciliation> =
                    results.iter().map(|(r, _)| r).collect();
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&reports)?);
                } else {
                    for r in &reports {
                        println!(
                            "{:<10} {:<36} control {}{}",
                            format!("{:?}", r.verdict).to_lowercase(),
                            r.table,
                            match r.control_fired {
                                Some(true) => "fired",
                                Some(false) => "MISSED",
                                None => "n/a (no rows)",
                            },
                            if r.not_compared.is_empty() {
                                String::new()
                            } else {
                                format!(", not compared: {}", r.not_compared.join(", "))
                            }
                        );
                    }
                }
                let bad: Vec<&str> = reports
                    .iter()
                    .filter(|r| r.verdict != reconcile::Verdict::Green)
                    .map(|r| r.table.as_str())
                    .collect();
                if !bad.is_empty() {
                    anyhow::bail!("not green: {}", bad.join(", "));
                }
                Ok(())
            }
            Some(("reload", m)) => {
                let settings = settings_in(ctx, engines)?;
                let repo = pipeline_dir(&settings, ctx);
                let plan = plan_cmd::read_lock(&repo)?;
                let tables: Vec<String> = m
                    .get_many::<String>("table")
                    .map(|v| v.cloned().collect())
                    .unwrap_or_default();
                let cancel = m.get_flag("cancel");
                for t in sync::request_reload(&repo, &plan, &tables, cancel)? {
                    if cancel {
                        println!("reload withdrawn: {t}");
                    } else {
                        println!(
                            "reload requested: {t} — its next load empties bronze and loads every \
                             source row"
                        );
                    }
                }
                Ok(())
            }
            Some(("sync", m)) => {
                let settings = settings_in(ctx, engines)?;
                workflow::gate(&settings, ctx)?;
                let repo = pipeline_dir(&settings, ctx);
                if let Ok(deployed) = plan_cmd::read_lock(&repo) {
                    switch::same_engine(&deployed, &settings)?;
                }
                // RFC 0226: step 3 and the operator's changes apply; sync's own rules (RFC 0194)
                // decide what a source change does, so the plan approval does not gate it.
                let f = fresh(&settings, ctx, &repo)?;
                let mut silver = settings.silver_settings();
                silver.pii = f.masks.clone();
                let live = f.plan;
                let run = format!(
                    "sync-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                );
                let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
                let outcome = sync::sync(sync::SyncInputs {
                    repo: &repo,
                    live: &live,
                    silver: &silver,
                    gold: &settings.duckdb_gold(),
                    policy: &settings.policy,
                    store: store.as_ref(),
                    git_remote: settings.git_remote.as_deref(),
                    hold_new_tables: settings.require_plan_approval.unwrap_or(false),
                })?;
                for c in &outcome.applied {
                    facts::record_change(store.as_ref(), &run, c, None)?;
                }
                for p in &outcome.proposals {
                    for c in &p.changes {
                        facts::record_change(store.as_ref(), &run, c, Some(&p.branch))?;
                    }
                }
                for (table, (state, proposal)) in &outcome.status {
                    let state = format!("{state:?}").to_lowercase();
                    facts::record_schema_state(
                        store.as_ref(),
                        &run,
                        table,
                        &state,
                        proposal.as_deref(),
                    )?;
                }
                if outcome.committed {
                    off_runtime(|| {
                        run_cmd::reload_after(settings.dagster_url.as_deref(), &repo);
                        Ok(())
                    })?;
                }
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&outcome)?);
                } else {
                    for c in &outcome.applied {
                        println!(
                            "applied   {:<22} {}{}",
                            c.class.name(),
                            c.table,
                            c.column
                                .as_ref()
                                .map(|x| format!(".{x}"))
                                .unwrap_or_default()
                        );
                    }
                    for p in &outcome.proposals {
                        for c in &p.changes {
                            println!(
                                "proposed  {:<22} {}{}  → {}{}",
                                c.class.name(),
                                c.table,
                                c.column
                                    .as_ref()
                                    .map(|x| format!(".{x}"))
                                    .unwrap_or_default(),
                                p.branch,
                                if p.new { " (new)" } else { "" }
                            );
                        }
                        if let Some(pr) = &p.pull_request {
                            println!("          pull request: {pr}");
                        }
                        for line in &p.impact {
                            println!("          impact: {line}");
                        }
                    }
                    let held: Vec<String> = outcome
                        .status
                        .iter()
                        .filter(|(_, (s, _))| *s != sync::TableState::Active)
                        .map(|(t, (s, _))| format!("{t} {s:?}").to_lowercase())
                        .collect();
                    for t in &outcome.waiting {
                        println!(
                            "waiting   {:<22} {t}  → not built before the plan has it: \
                             `lakehouse plan`, approve, `lakehouse generate` (require-plan-approval)",
                            "new_table"
                        );
                    }
                    if outcome.applied.is_empty()
                        && outcome.proposals.is_empty()
                        && outcome.waiting.is_empty()
                    {
                        println!("no changes: the source matches the deployed plan");
                    }
                    if !held.is_empty() {
                        println!("waiting on a proposal: {}", held.join(", "));
                    }
                }
                Ok(())
            }
            Some(("gold", g)) if matches!(g.subcommand(), Some(("ask", _))) => {
                let Some(("ask", m)) = g.subcommand() else {
                    unreachable!()
                };
                let settings = settings_in(ctx, engines)?;
                let request = ctx.invoked_from.join(
                    m.get_one::<std::path::PathBuf>("request")
                        .expect("required"),
                );
                let repo = pipeline_dir(&settings, ctx);
                ask_cmd::run(&repo, &request, m.get_flag("json"))
            }
            Some(("gold", g)) if matches!(g.subcommand(), Some(("publish", _))) => {
                let Some(("publish", m)) = g.subcommand() else {
                    unreachable!()
                };
                let settings = settings_in(ctx, engines)?;
                gold_publish(ctx, &settings, m.get_one::<String>("run-id").cloned())
            }
            Some(("gold", g)) => {
                let Some(("draft", m)) = g.subcommand() else {
                    anyhow::bail!("unknown gold command");
                };
                let settings = settings_in(ctx, engines)?;
                workflow::gate(&settings, ctx)?;
                let description = ctx.invoked_from.join(
                    m.get_one::<std::path::PathBuf>("description")
                        .expect("required"),
                );
                gold_draft(ctx, &settings, &description).await
            }
            Some(("talend", p)) => {
                let settings = settings_in(ctx, engines)?;
                match p.subcommand() {
                    Some(("scan", m)) => talend_cmd::scan(ctx, m.get_flag("json")),
                    Some((cmd @ ("land" | "check-built"), m)) => {
                        let o = talend_cmd::LakehouseOptions {
                            project: m
                                .get_one::<String>("talend-project")
                                .expect("required")
                                .clone(),
                            trino_url: m.get_one::<String>("trino-url").expect("required").clone(),
                            catalog: m.get_one::<String>("catalog").expect("default").clone(),
                            locale: m.get_one::<String>("locale").cloned(),
                            json: m.get_flag("json"),
                        };
                        // A blocking Trino client: off the async runtime, as `verify` does.
                        tokio::task::block_in_place(|| {
                            if cmd == "land" {
                                talend_cmd::land(
                                    &settings,
                                    ctx,
                                    &o,
                                    &ctx.invoked_from.join(
                                        m.get_one::<std::path::PathBuf>("folder")
                                            .expect("required"),
                                    ),
                                    m.get_one::<String>("as").map(String::as_str),
                                )
                            } else {
                                talend_cmd::check_built(
                                    &settings,
                                    ctx,
                                    &o,
                                    &ctx.invoked_from.join(
                                        m.get_one::<std::path::PathBuf>("run").expect("required"),
                                    ),
                                    m.get_one::<String>("legacy-run").expect("default"),
                                )
                            }
                        })
                    }
                    Some(("build-inventory", m)) => talend_plan::build_inventory(
                        ctx,
                        m.get_one::<String>("talend-project").expect("required"),
                        m.get_flag("json"),
                    ),
                    Some(("plan-verify", m)) => talend_plan::plan_verify(
                        ctx,
                        m.get_one::<String>("talend-project").expect("required"),
                        &m.get_many::<String>("probe")
                            .map(|v| v.cloned().collect::<Vec<_>>())
                            .unwrap_or_default(),
                    ),
                    Some(("gen-inputs", m)) => talend_cmd::gen_inputs(
                        ctx,
                        &talend_cmd::GenInputsOptions {
                            project: m
                                .get_one::<String>("talend-project")
                                .expect("required")
                                .clone(),
                            like: m
                                .get_one::<std::path::PathBuf>("like")
                                .map(|l| ctx.invoked_from.join(l)),
                            catalog: m
                                .get_one::<std::path::PathBuf>("catalog")
                                .map(|c| ctx.invoked_from.join(c)),
                            create_in: m.get_one::<String>("create-in").cloned(),
                            plan: m
                                .get_one::<std::path::PathBuf>("plan")
                                .map(|p| ctx.invoked_from.join(p)),
                            root: m
                                .get_one::<std::path::PathBuf>("root")
                                .map(|r| ctx.invoked_from.join(r)),
                            out: ctx
                                .invoked_from
                                .join(m.get_one::<std::path::PathBuf>("out").expect("required")),
                            max_rows: *m.get_one::<usize>("max-rows").expect("default"),
                            locale: m.get_one::<String>("locale").cloned(),
                            json: m.get_flag("json"),
                        },
                    ),
                    Some(("verify", m)) => {
                        let o = talend_cmd::VerifyOptions {
                            project: m
                                .get_one::<String>("talend-project")
                                .expect("required")
                                .clone(),
                            run: ctx
                                .invoked_from
                                .join(m.get_one::<std::path::PathBuf>("run").expect("required")),
                            trino_url: m.get_one::<String>("trino-url").expect("required").clone(),
                            faithful: m
                                .get_many::<String>("faithful")
                                .map(|v| {
                                    v.map(|j| {
                                        if j == "all" {
                                            "*".to_string()
                                        } else {
                                            j.clone()
                                        }
                                    })
                                    .collect()
                                })
                                .unwrap_or_default(),
                            locale: m.get_one::<String>("locale").cloned(),
                            json: m.get_flag("json"),
                            tolerance: ekos_lakehouse_etl_verify::Tolerance {
                                decimals: m.get_one::<u32>("decimals").copied(),
                                fraction_digits: m.get_one::<u32>("fraction-digits").copied(),
                            },
                            mutants: !m.get_flag("no-mutants"),
                        };
                        tokio::task::block_in_place(|| talend_cmd::verify(&settings, ctx, &o))
                    }
                    Some(("report", m)) => {
                        let v = talend_cmd::report_json(
                            &talend_cmd::state_dir(ctx),
                            m.get_one::<String>("talend-project").map(String::as_str),
                            m.get_one::<String>("component").map(String::as_str),
                        )?;
                        if m.get_flag("json") {
                            println!("{}", serde_json::to_string(&v)?);
                        } else {
                            for p in v["projects"].as_array().into_iter().flatten() {
                                let s = &p["summary"];
                                println!(
                                    "{}: {} models ({} enabled, {} snapshots), {} patterns, {} questions → {}",
                                    p["project"].as_str().unwrap_or_default(),
                                    s["models"],
                                    s["enabled"],
                                    s["snapshots"],
                                    s["patterns"],
                                    s["questions"],
                                    p["where"].as_str().unwrap_or_default()
                                );
                            }
                            if v["projects"].as_array().is_none_or(Vec::is_empty) {
                                println!(
                                    "No Talend translation yet: run `lakehouse talend translate <project>`."
                                );
                            }
                        }
                        Ok(())
                    }
                    Some(("translate", m)) => {
                        let o = talend_cmd::TranslateOptions {
                            project: m
                                .get_one::<String>("talend-project")
                                .expect("required")
                                .clone(),
                            out: m
                                .get_one::<std::path::PathBuf>("out")
                                .map(|o| ctx.invoked_from.join(o)),
                            explain: !m.get_flag("no-explain"),
                            json: m.get_flag("json"),
                            faithful: m
                                .get_many::<String>("faithful")
                                .map(|v| {
                                    v.map(|j| {
                                        if j == "all" {
                                            "*".to_string()
                                        } else {
                                            j.clone()
                                        }
                                    })
                                    .collect()
                                })
                                .unwrap_or_default(),
                            locale: m.get_one::<String>("locale").cloned(),
                            allow_metered: m.get_flag("allow-metered"),
                        };
                        let repo = pipeline_dir(&settings, ctx);
                        talend_cmd::translate(&settings, ctx, &o, &repo).await
                    }
                    other => anyhow::bail!("unknown talend command {other:?}"),
                }
            }
            Some(("migrate", m)) => {
                let settings = settings_in(ctx, engines)?;
                migrate_cmd::run(ctx, m, &settings)
            }
            Some(("cdc", m)) => {
                let settings = settings_in(ctx, engines)?;
                cdc::dispatch(ctx, m, &settings)
            }
            Some(("migration", m)) => {
                let settings = settings_in(ctx, engines)?;
                let brand = settings
                    .evidence_brand
                    .clone()
                    .unwrap_or_else(|| "EKOS".into());
                migration_cmd::run(ctx, m, &brand)
            }
            Some(("pentaho", p)) => {
                let settings = settings_in(ctx, engines)?;
                match p.subcommand() {
                    Some(("scan", m)) => pentaho_cmd::scan(&settings, ctx, m.get_flag("json")),
                    Some(("translate", m)) => {
                        let o = pentaho_cmd::TranslateOptions {
                            package: m.get_one::<String>("package").expect("required").clone(),
                            out: m
                                .get_one::<std::path::PathBuf>("out")
                                .map(|o| ctx.invoked_from.join(o)),
                            explain: !m.get_flag("no-explain"),
                            json: m.get_flag("json"),
                            allow_metered: m.get_flag("allow-metered"),
                        };
                        let repo = pipeline_dir(&settings, ctx);
                        pentaho_cmd::translate(&settings, ctx, &o, &repo).await
                    }
                    Some(("report", m)) => pentaho_cmd::report(
                        &settings,
                        ctx,
                        &pipeline_dir(&settings, ctx),
                        m.get_one::<String>("package").map(String::as_str),
                        m.get_one::<String>("step").map(String::as_str),
                        m.get_flag("json"),
                    ),
                    Some(("verify", m)) => {
                        let o = pentaho_verify::VerifyOptions {
                            package: m.get_one::<String>("package").expect("required").clone(),
                            run: ctx
                                .invoked_from
                                .join(m.get_one::<std::path::PathBuf>("run").expect("required")),
                            trino_url: m.get_one::<String>("trino-url").expect("required").clone(),
                            json: m.get_flag("json"),
                            tolerance: ekos_lakehouse_etl_verify::Tolerance {
                                decimals: m.get_one::<u32>("decimals").copied(),
                                fraction_digits: m.get_one::<u32>("fraction-digits").copied(),
                            },
                            mutants: !m.get_flag("no-mutants"),
                        };
                        tokio::task::block_in_place(|| pentaho_verify::verify(&settings, ctx, &o))
                    }
                    Some(("repo", m)) => pentaho_verify::repo(
                        &settings,
                        ctx,
                        m.get_one::<String>("package").expect("required"),
                        &ctx.invoked_from
                            .join(m.get_one::<std::path::PathBuf>("run").expect("required")),
                        &ctx.invoked_from
                            .join(m.get_one::<std::path::PathBuf>("out").expect("required")),
                    ),
                    Some((cmd @ ("land" | "check-built"), m)) => {
                        let o = pentaho_verify::LakehouseOptions {
                            package: m.get_one::<String>("package").expect("required").clone(),
                            run: ctx
                                .invoked_from
                                .join(m.get_one::<std::path::PathBuf>("run").expect("required")),
                            trino_url: m.get_one::<String>("trino-url").expect("required").clone(),
                            catalog: m.get_one::<String>("catalog").expect("default").clone(),
                            json: m.get_flag("json"),
                        };
                        // A blocking Trino client: off the async runtime, as `verify` does.
                        tokio::task::block_in_place(|| {
                            if cmd == "land" {
                                pentaho_verify::land(&settings, ctx, &o)
                            } else {
                                pentaho_verify::check_built(&settings, ctx, &o)
                            }
                        })
                    }
                    Some(("gen-inputs", m)) => pentaho_verify::gen_inputs(
                        &settings,
                        ctx,
                        &pentaho_verify::GenInputsOptions {
                            package: m.get_one::<String>("package").expect("required").clone(),
                            plan: ctx
                                .invoked_from
                                .join(m.get_one::<std::path::PathBuf>("plan").expect("required")),
                            out: ctx
                                .invoked_from
                                .join(m.get_one::<std::path::PathBuf>("out").expect("required")),
                            max_rows: *m.get_one::<usize>("max-rows").expect("default"),
                            catalog: m
                                .get_one::<std::path::PathBuf>("catalog")
                                .map(|c| ctx.invoked_from.join(c)),
                            create: m.get_flag("create"),
                            json: m.get_flag("json"),
                        },
                    ),
                    Some(("plan-verify", m)) => pentaho_verify::plan_verify(
                        &settings,
                        ctx,
                        m.get_one::<String>("package").expect("required"),
                        &m.get_many::<String>("probe")
                            .map(|v| v.cloned().collect::<Vec<_>>())
                            .unwrap_or_default(),
                    ),
                    other => anyhow::bail!("unknown pentaho command {other:?}"),
                }
            }
            Some(("runs", m)) => {
                let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                let runs = monitor::run_history(store.as_ref())?;
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&runs)?);
                } else {
                    print!("{}", monitor::render_runs(&runs));
                }
                Ok(())
            }
            Some(("status", m)) => {
                let settings = settings_in(ctx, engines)?;
                let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                let h =
                    monitor::health(store.as_ref(), settings.late_after_minutes.unwrap_or(120))?;
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&h)?);
                } else {
                    print!("{}", monitor::render(&h));
                }
                Ok(())
            }
            Some(("install", m)) => {
                let home = ekos::home::resolve_home(
                    None,
                    std::env::var_os("EKOS_HOME").map(std::path::PathBuf::from),
                    ekos::home::user_home_from_env(),
                )?;
                if m.get_flag("uninstall") {
                    return off_runtime(|| install::uninstall(&home, m.get_flag("purge")));
                }
                let s = |k: &str| m.get_one::<String>(k).cloned();
                let o = install::Options {
                    native: m.get_one::<String>("engine").is_some_and(|e| e == "native"),
                    home,
                    source: s("source"),
                    source_user: s("source-user").unwrap_or_default(),
                    source_password_env: s("source-password-env").unwrap_or_default(),
                    project: s("name"),
                    schemas: m
                        .get_many::<String>("schemas")
                        .map(|v| v.cloned().collect())
                        .unwrap_or_default(),
                    console: !m.get_flag("no-console"),
                    open: !m.get_flag("no-open"),
                    at_login: m.get_flag("at-login"),
                    first_run: !m.get_flag("no-first-run"),
                    console_port: *m.get_one::<u16>("console-port").expect("default"),
                };
                off_runtime(|| install::install(&o))
            }
            Some(("tables", m)) => {
                let settings = settings_in(ctx, engines)?;
                let v = console::tables(&settings, &pipeline_dir(&settings, ctx));
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&v)?);
                } else {
                    println!("{}", serde_json::to_string_pretty(&v)?);
                }
                Ok(())
            }
            Some(("spec", m)) => spec_cmd(ctx, engines, m),
            Some(("trace", m)) => trace_cmd(ctx, engines, m),
            Some(("policies", m)) => policies_cmd(ctx, engines, m),
            Some(("graph", m)) => match m.subcommand() {
                Some(("check", m)) => graph_check_cmd(ctx, engines, m),
                Some(("health", _)) => {
                    let settings = settings_in(ctx, engines)?;
                    let lock = pipeline_dir(&settings, ctx).join("lakehouse.lock.json");
                    let ok = lock.is_file();
                    let reason = if ok {
                        String::new()
                    } else {
                        format!(
                            "no pipeline repository at {} yet",
                            lock.parent().unwrap_or(&lock).display()
                        )
                    };
                    println!("{}", serde_json::json!({ "ok": ok, "reason": reason }));
                    Ok(())
                }
                Some((which @ ("show" | "runs"), m)) => {
                    let settings = settings_in(ctx, engines)?;
                    let repo = pipeline_dir(&settings, ctx);
                    let v = if which == "show" {
                        flow_page::graph_json(&flow_graph::build(&repo)?)?
                    } else {
                        flow_page::runs_json(&flow_page::state_location(&repo))?
                    };
                    // The page reads JSON; a person gets the same, indented.
                    let _ = m.get_flag("json");
                    println!("{}", serde_json::to_string_pretty(&v)?);
                    Ok(())
                }
                _ => anyhow::bail!("lakehouse graph: give `check`, `show`, `runs` or `health`"),
            },
            Some(("proposals", m)) => {
                let settings = settings_in(ctx, engines)?;
                let v = console::proposals(&pipeline_dir(&settings, ctx));
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&v)?);
                } else {
                    for p in v["proposals"].as_array().into_iter().flatten() {
                        println!(
                            "{:<14} {:<30} {}  ({})",
                            p["kind"].as_str().unwrap_or(""),
                            p["subject"].as_str().unwrap_or(""),
                            p["summary"].as_str().unwrap_or(""),
                            p["branch"].as_str().unwrap_or("")
                        );
                    }
                    if v["proposals"].as_array().is_none_or(|a| a.is_empty()) {
                        println!("nothing waiting for a merge");
                    }
                }
                Ok(())
            }
            Some(("alert", _)) => {
                let settings = settings_in(ctx, engines)?;
                let h = {
                    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                    monitor::health(store.as_ref(), settings.late_after_minutes.unwrap_or(120))?
                };
                let webhook = match &settings.alert_webhook_env {
                    Some(var) => Some(std::env::var(var).map_err(|_| {
                        anyhow::anyhow!("{var} names the alert webhook but is not set")
                    })?),
                    None => None,
                };
                let dir = pipeline_dir(&settings, ctx).join(".lakehouse");
                let mut sent = off_runtime(|| monitor::alert(&h, &dir, webhook.as_deref()))?;
                // EKOS RFC 0258: a dashboard that leaves `trusted`.
                let dash = {
                    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                    dashboards::health(store.as_ref(), settings.late_after_minutes.unwrap_or(120))?
                };
                if !dash.is_empty() {
                    sent.extend(off_runtime(|| {
                        dashboards::alert(&dash, &dir, webhook.as_deref())
                    })?);
                }
                for t in &sent {
                    println!("{t}");
                }
                println!(
                    "{} transition(s){}",
                    sent.len(),
                    if webhook.is_some() {
                        " posted"
                    } else {
                        " (no alert-webhook-env: printed only)"
                    }
                );
                Ok(())
            }
            Some(("metrics", _)) => {
                let settings = settings_in(ctx, engines)?;
                let endpoint = settings.otlp_endpoint.clone().ok_or_else(|| {
                    anyhow::anyhow!("set `otlp-endpoint` in [extensions.lakehouse]")
                })?;
                let h = {
                    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                    monitor::health(store.as_ref(), settings.late_after_minutes.unwrap_or(120))?
                };
                let body = monitor::otlp(&h, monitor::now());
                off_runtime(|| monitor::push_metrics(&endpoint, &body))?;
                println!("pushed {} table/layer series to {endpoint}", h.len());
                Ok(())
            }
            Some(("check", m)) => {
                let settings = settings_in(ctx, engines)?;
                let repo = pipeline_dir(&settings, ctx);
                let plan = plan_cmd::read_lock(&repo)?;
                let silver = settings.silver_settings();
                let mut metrics = vec![];
                {
                    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                    metrics.push(check::lineage(&plan, &silver, store.as_ref())?);
                }
                metrics.extend(check::coverage(&plan, &silver, &repo)?);
                metrics.push(check::drift(
                    &plan,
                    &silver,
                    &settings.duckdb_gold(),
                    &repo,
                )?);
                if m.get_flag("lint") {
                    metrics.push(if plan.settings.silver_engine.is_trino() {
                        check::lint(&repo)
                    } else {
                        check::lint_native(&repo)?
                    });
                }
                let run = format!(
                    "check-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                );
                let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
                for x in &metrics {
                    facts::record_check(store.as_ref(), &run, x)?;
                }
                if m.get_flag("json") {
                    println!("{}", serde_json::to_string(&metrics)?);
                } else {
                    for x in &metrics {
                        println!(
                            "{:<4} {:<28} {}/{}",
                            if x.passed { "ok" } else { "FAIL" },
                            x.metric,
                            x.measured,
                            x.of
                        );
                        for g in x.gaps.iter().take(10) {
                            println!("       {g}");
                        }
                        if x.gaps.len() > 10 {
                            println!("       … {} more", x.gaps.len() - 10);
                        }
                    }
                }
                let failed: Vec<&str> = metrics
                    .iter()
                    .filter(|x| !x.passed)
                    .map(|x| x.metric)
                    .collect();
                if !failed.is_empty() {
                    anyhow::bail!("not met: {}", failed.join(", "));
                }
                Ok(())
            }
            Some(("run-report", m)) if m.get_one::<std::path::PathBuf>("dbt-results").is_some() => {
                let target = ctx.invoked_from.join(
                    m.get_one::<std::path::PathBuf>("dbt-results")
                        .expect("checked"),
                );
                let run = m.get_one::<String>("run-id").cloned().expect("required");
                println!("{}", record_dbt_results(ctx, &target, &run)?);
                Ok(())
            }
            Some(("run-report", m)) => {
                let report = facts::RunReport {
                    layer: m.get_one::<String>("layer").cloned().expect("defaulted"),
                    table: m.get_one::<String>("table").cloned().expect("required"),
                    run_id: m.get_one::<String>("run-id").cloned().expect("required"),
                    status: m.get_one::<String>("status").cloned().expect("required"),
                    rows: m.get_one::<i64>("rows").copied(),
                    duration_ms: m.get_one::<u64>("duration-ms").copied(),
                    snapshot_id: m.get_one::<String>("snapshot-id").cloned(),
                    message: m.get_one::<String>("message").cloned(),
                };
                let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
                facts::record_run(store.as_ref(), &report)?;
                println!(
                    "recorded {} run {} ({})",
                    report.table, report.run_id, report.status
                );
                Ok(())
            }
            other => anyhow::bail!("unknown lakehouse command {other:?}"),
        }
    }
}

/// `lakehouse gold draft <description>`: RFC 0195's proposal (also `marts propose`, RFC 0228).
async fn gold_draft(
    ctx: &CommandContext<'_>,
    settings: &settings::Settings,
    description: &std::path::Path,
) -> anyhow::Result<()> {
    let repo = pipeline_dir(settings, ctx);
    // RFC 0215 §2.4: under require-plan-approval, only an approved requirement.
    if settings.require_plan_approval.unwrap_or(false) {
        let text = std::fs::read_to_string(description)
            .map_err(|e| anyhow::anyhow!("{}: {e}", description.display()))?;
        requirements::require_approved(&requirements::state_dir(ctx.config, ctx.cwd), &text)?;
    }
    let plan = plan_cmd::read_lock(&repo).ok();
    let notes = mart_notes(ctx, plan.as_ref());
    let (outcome, _) = gold_cmd::draft(
        &repo,
        description,
        settings.gold_model.as_deref().unwrap_or("llama3"),
        settings
            .ollama_url
            .as_deref()
            .unwrap_or("http://127.0.0.1:11434"),
        settings,
        &notes.instructions,
    )
    .await?;
    let run = format!(
        "gold-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    );
    let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
    facts::record_mart(store.as_ref(), &run, &outcome)?;
    let questions_path = description.with_extension("questions.md");
    ekos_common::run_log::emit(
        "gold",
        "drafted",
        &serde_json::json!({
            "mart": outcome.mart,
            "branch": outcome.branch,
            "atoms_checked": outcome.checked_atoms,
            "drafted_terms": outcome.drafts.len(),
            "questions": outcome.questions.len(),
        }),
    );
    if outcome.questions.is_empty() {
        let _ = std::fs::remove_file(&questions_path);
        println!(
            "proposed gold mart {} on {} ({} atoms checked, nothing invented)",
            outcome.mart,
            outcome.branch.as_deref().unwrap_or("?"),
            outcome.checked_atoms
        );
        for (term, n) in &outcome.drafts {
            println!("  {term}: drafted by the model in {n} attempt(s)");
        }
        Ok(())
    } else {
        let spec = ekos_lakehouse_gold::parse(&std::fs::read_to_string(description)?)
            .map_err(|e| anyhow::anyhow!(e))?;
        std::fs::write(
            &questions_path,
            ekos_lakehouse_gold::questions_markdown(&spec, &outcome.questions),
        )?;
        for (term, q) in &outcome.questions {
            println!("question about `{term}`: {}", q.text);
        }
        anyhow::bail!(
            "{} question(s) for the author, written to {}",
            outcome.questions.len(),
            questions_path.display()
        )
    }
}

/// EKOS RFC 0260 §2.4: `lakehouse spec` — the inputs gathered from the project's records.
fn spec_cmd(
    ctx: &CommandContext<'_>,
    engines: &engines::Engines,
    m: &clap::ArgMatches,
) -> anyhow::Result<()> {
    use ekos_semantic::review::SignState;
    let settings = settings_in(ctx, engines)?;
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock(&repo).ok();
    let req_dir = requirements::state_dir(ctx.config, ctx.cwd);
    let mut marts = vec![];
    for mart in requirements::list(&req_dir) {
        let Some(d) = requirements::read(&req_dir, &mart)? else {
            continue;
        };
        let v = requirements::show(&req_dir, &repo, plan.as_ref(), Some(&mart))?;
        let reconciled = plan
            .as_ref()
            .map(|p| {
                requirements::evaluate(&d.spec, p)
                    .resolved
                    .iter()
                    .filter(|r| r.section == "measures")
                    .filter(|r| {
                        matches!(&r.resolution, Ok(ekos_lakehouse_gold::Term::Aggregate { func, distinct: false, .. })
                            if func == "sum" || func == "count")
                    })
                    .map(|r| r.term.clone())
                    .collect()
            })
            .unwrap_or_default();
        marts.push(spec::MartPart {
            mart: mart.clone(),
            prose: d.spec.prose.clone(),
            requirement: v["selected"]["markdown"]
                .as_str()
                .unwrap_or_default()
                .into(),
            state: v["selected"]["state"].as_str().unwrap_or_default().into(),
            grain: d.spec.grain.clone(),
            reconciled,
        });
    }
    let dir = extraction::state_dir(ctx.config, ctx.cwd);
    let proposal = extraction::read_proposal(&dir)?;
    let changes = extraction::read_changes(&dir)?;
    let f = proposal
        .as_ref()
        .map(|p| extraction::finalize(&settings.engines, p, &changes, &settings.pii));
    let a = extraction::read_approved(&dir)?;
    let extraction = extraction::show(proposal.as_ref(), f.as_ref(), a.as_ref(), None);
    let mut tests = vec![];
    for (layer, sub) in [("silver", "dbt/models"), ("gold", "gold-duckdb/models")] {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for e in walk_yml(&repo.join(sub)) {
            let text = std::fs::read_to_string(&e).unwrap_or_default();
            for (t, n) in spec::count_tests(&text) {
                *counts.entry(t).or_default() += n;
            }
        }
        tests.extend(counts.into_iter().map(|(t, n)| (layer.to_string(), t, n)));
    }
    let review = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)
        .and_then(|store| ekos::commands::review::subject_statuses(ctx.config, ctx.cwd, &*store))
        .map(|st| {
            st.into_iter()
                .map(|x| {
                    let (state, by, at) = match x.signoff {
                        SignState::None => ("not signed", None, None),
                        SignState::Valid {
                            signed_by,
                            signed_at,
                        } => ("signed", Some(signed_by), Some(signed_at)),
                        SignState::Stale {
                            signed_by,
                            signed_at,
                            ..
                        } => ("stale", Some(signed_by), Some(signed_at)),
                        SignState::Revoked {
                            signed_by,
                            signed_at,
                            ..
                        } => ("revoked", Some(signed_by), Some(signed_at)),
                    };
                    spec::Signoff {
                        subject: x.subject,
                        state: state.into(),
                        by,
                        // to the second, as every other date in the document
                        at: at.map(|a| {
                            chrono::DateTime::parse_from_rfc3339(&a)
                                .map(|d| {
                                    d.to_utc()
                                        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                                })
                                .unwrap_or(a)
                        }),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let input = spec::SpecInput {
        project: ctx
            .config
            .location
            .as_ref()
            .map(|l| format!("{}/{}", l.tenant, l.project))
            .unwrap_or_else(|| ctx.cwd.display().to_string()),
        generated_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        marts,
        sources: ctx
            .config
            .sources
            .iter()
            .map(|x| (x.name.clone(), x.kind.as_str().to_string()))
            .collect(),
        databases: ctx
            .config
            .databases
            .iter()
            .map(|x| (x.name.clone(), format!("{:?}", x.kind).to_lowercase()))
            .collect(),
        extraction,
        schedule: plan.as_ref().map(|p| p.settings.bronze_schedule.clone()),
        gold_engine: plan
            .as_ref()
            .map(|p| format!("{:?}", p.settings.gold_engine).to_lowercase())
            .unwrap_or_default(),
        tests,
        review,
    };
    if m.get_flag("json") {
        println!("{}", serde_json::to_string(&input)?);
        return Ok(());
    }
    let md = spec::render(&input);
    match m.get_one::<String>("out") {
        Some(out) => {
            std::fs::write(out, &md)?;
            println!(
                "wrote the specification to {out} ({} open item(s))",
                spec::open_items(&input).len()
            );
        }
        None => print!("{md}"),
    }
    Ok(())
}

/// Every `.yml` file under `dir`, sorted.
fn walk_yml(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "yml") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// EKOS RFC 0257 §3.5: `lakehouse marts edit` — preview, gates, and the requirement change.
fn mart_edit_cmd(
    ctx: &CommandContext<'_>,
    settings: &settings::Settings,
    repo: &std::path::Path,
    plan: Option<&ekos_lakehouse_bronze::plan::Plan>,
    m: &clap::ArgMatches,
) -> anyhow::Result<()> {
    use ekos_lakehouse_gold as gold;
    use serde_json::{Value, json};
    let mart = m.get_one::<String>("mart").expect("required");
    let step = *m.get_one::<u32>("step").expect("required");
    let p = plan.ok_or_else(|| anyhow::anyhow!("no deployed plan (lakehouse.lock.json)"))?;
    let arg = |k: &str| m.get_one::<String>(k).map(String::as_str);
    let e = mart_edit::edit_from(&mart_edit::EditArgs {
        json: arg("edit"),
        add_filter: arg("add-filter"),
        drop_filter: arg("drop-filter"),
        change_filter: arg("change-filter"),
        to: arg("to"),
        join_term: arg("join-term"),
        via: arg("via"),
        add_dimension: arg("add-dimension"),
        drop_dimension: arg("drop-dimension"),
        add_measure: arg("add-measure"),
        drop_measure: arg("drop-measure"),
        change_measure: arg("change-measure"),
        definition: arg("definition"),
    })?;
    let notes = mart_notes(ctx, Some(p));
    let min_cell = ctx.config.probe.min_cell;
    // The chain the edit is made on: what runs, else what the requirement compiles to now.
    let (before, before_ir) = marts::chain(repo, p, mart, marts::Version::Committed, &notes)
        .or_else(|_| marts::chain(repo, p, mart, marts::Version::Proposed, &notes))?;
    let node = before
        .nodes
        .iter()
        .find(|n| n.index == Some(step))
        .ok_or_else(|| {
            anyhow::anyhow!("{mart} has no step {step} (`lakehouse marts graph --mart {mart}`)")
        })?;
    mart_edit::on_step(&e, &node.node_type).map_err(|w| anyhow::anyhow!("{w}"))?;
    let step_label = node.label.clone();
    let req_dir = requirements::state_dir(ctx.config, ctx.cwd);
    let draft = requirements::read(&req_dir, mart)?;
    let before_spec = match &draft {
        Some(d) => d.spec.clone(),
        None => gold::parse(
            &marts::file_at(repo, "HEAD", &marts::description_path(mart))
                .ok_or_else(|| anyhow::anyhow!("{mart} has no requirement"))?,
        )
        .map_err(|e| anyhow::anyhow!(e))?,
    };
    let (after_spec, said) = gold::edits::apply(&before_spec, &e).map_err(|w| {
        anyhow::anyhow!("{w}: not expressible as this edit. A comment on the step says it instead")
    })?;
    let class = gold::edits::classify(&before_spec, &after_spec, &e);
    let (mut gates, compiled) = gold::edits::static_gates(&after_spec, p, &notes.instructions, &e);
    let mut after_json = Value::Null;
    let mut totals_json = Value::Null;
    if let Some(c) = &compiled {
        let (spec2, resolved2, _) = gold::resolve_with(&after_spec, p, &notes.instructions);
        // EKOS RFC 0260 §2.3: the mart is planned, grain-checked and totalled on the engine it is
        // built on; the reconciliation with silver stays in Trino, where silver is.
        let duck = p.settings.gold_engine == ekos_lakehouse_bronze::plan::GoldEngine::Duckdb;
        let run_sql = |c: &gold::Compiled| {
            if duck {
                gold::duckdb::engine_sql(c, p)
            } else {
                gold::engine_sql(c, mart_edit::catalog(p))
            }
        };
        let eg = mart_edit::engine_gates(&spec2, &resolved2, c, mart_edit::catalog(p), &run_sql(c));
        // X8: the measures' totals over the mart as it is now, on the same engine.
        let (_, before_c) = gold::edits::static_gates(&before_spec, p, &notes.instructions, &e);
        let before_totals = {
            let (_, before_resolved, _) = gold::resolve_with(&before_spec, p, &notes.instructions);
            before_c
                .as_ref()
                .map(|bc| mart_edit::totals_sql(&before_resolved, &run_sql(bc)))
                .unwrap_or_default()
        };
        let engine = if duck { "DuckDB" } else { "Trino" };
        let reconcile = eg.reconcile.clone();
        let mut on_engine: Vec<String> = vec![eg.plans.clone()];
        on_engine.extend(eg.grain.clone());
        on_engine.extend(eg.totals.iter().map(|(_, q)| q.clone()));
        on_engine.extend(before_totals.iter().map(|(_, q)| q.clone()));
        let duckdb = duck.then(|| gold_duckdb::IcebergDuckDb {
            python: settings
                .gold
                .python
                .clone()
                .unwrap_or_else(|| "python3".into()),
            gold: settings.duckdb_gold(),
            silver: None,
        });
        // In a native project DuckDB reads silver from a file of views, of the tables either version reads.
        let mut tables = c.tables.clone();
        tables.extend(before_c.iter().flat_map(|b| b.tables.clone()));
        let tables = gold::duckdb::silver_tables(p, &tables);
        let on = settings.clone();
        let (answers, recon) = off_runtime(move || {
            let r = on.bronze_reader()?;
            let read = |sql: &str| -> anyhow::Result<Vec<Vec<String>>> {
                Ok(r.query(&reconcile::in_dialect(sql, r.dialect())?)?)
            };
            let mut duckdb = duckdb;
            if let Some(d) = duckdb.as_mut().filter(|_| on.native.silver) {
                d.silver = Some(gold_duckdb::SilverFile::write(&on, &tables)?);
            }
            let answers: Vec<gold_duckdb::FirstRow> = match &duckdb {
                Some(d) => d.first_rows(&on_engine)?,
                None => {
                    let client = ekos_lakehouse_trino::Client::new(on.trino_connection()?)?;
                    let mut out = vec![
                        client
                            .execute(&on_engine[0])
                            .map(|_| vec![])
                            .map_err(|e| e.to_string()),
                    ];
                    for q in &on_engine[1..] {
                        if out[0].is_err() {
                            out.push(Err("not run: the mart does not plan".into()));
                            continue;
                        }
                        out.push(
                            read(q)
                                .map(|rows| {
                                    rows.into_iter()
                                        .next()
                                        .unwrap_or_default()
                                        .into_iter()
                                        .map(Some)
                                        .collect()
                                })
                                .map_err(|e| e.to_string()),
                        );
                    }
                    out
                }
            };
            let mut recon = vec![];
            if answers[0].is_ok() {
                for (measure, sql) in &reconcile {
                    let row = read(sql)?.into_iter().next().unwrap_or_default();
                    recon.push((
                        measure.clone(),
                        row.first().cloned().unwrap_or_default(),
                        row.get(1).cloned().unwrap_or_default(),
                    ));
                }
            }
            Ok((answers, recon))
        })?;
        let mut it = answers.into_iter();
        let plans = it.next().expect("the plan query").map(|_| ());
        let first = |a: gold_duckdb::FirstRow| a.ok().and_then(|r| r.into_iter().next().flatten());
        let dup = eg.grain.as_ref().and_then(|_| {
            it.next()
                .and_then(first)
                .and_then(|x| x.parse::<i64>().ok())
        });
        let after_t: Vec<(String, Option<String>)> = eg
            .totals
            .iter()
            .map(|(m, _)| (m.clone(), it.next().and_then(first)))
            .collect();
        let before_t: Vec<(String, Option<String>)> = before_totals
            .iter()
            .map(|(m, _)| (m.clone(), it.next().and_then(first)))
            .collect();
        totals_json = json!(mart_edit::totals_block(&before_t, &after_t));
        gates.extend(mart_edit::engine_verdicts(engine, plans, dup, &recon));
        let (g, ir) = mart_graph::chain_ir(&mart_graph::MartSql {
            mart,
            path: &marts::model_path(p.settings.gold_engine, mart),
            dbt_sql: &c.dbt_sql,
            version: "preview",
            engine: p.settings.gold_engine,
            grain: &spec2.grain,
            resolved: &resolved2,
            clauses: &c.clauses,
            notes_by_table: notes.by_table.clone(),
            notes_by_term: notes.by_term(),
        })?;
        after_json = mart_graph::to_json(&g);
        let rows = mart_step_rows(settings, p, &ir, min_cell)?;
        mart_graph::with_rows(&mut after_json, &rows, "the edited mart, counted now");
    }
    let mut before_json = mart_graph::to_json(&before);
    let rows = mart_step_rows(settings, p, &before_ir, min_cell)?;
    mart_graph::with_rows(
        &mut before_json,
        &rows,
        "the mart before the edit, counted now",
    );
    let mut out = mart_edit::outcome(&e, step, &said, &class, &gates, m.get_flag("confirm"));
    let preview = m.get_flag("preview");
    out["preview"] = json!(preview);
    out["requires_signoff"] = json!(settings.require_plan_approval.unwrap_or(false));
    out["before"] = before_json;
    out["after"] = after_json;
    out["totals"] = totals_json;
    let blocked = out["blocked"].as_str().map(str::to_string);
    let print = |out: &Value| {
        if m.get_flag("json") {
            println!("{out}");
        } else {
            println!(
                "{} on step {step} ({step_label}): {said} — {}",
                e.kind(),
                out["class"].as_str().unwrap_or_default()
            );
            for g in out["gates"].as_array().into_iter().flatten() {
                println!(
                    "  {} {:<15} {}",
                    if g["passed"] == true { "pass" } else { "FAIL" },
                    g["gate"].as_str().unwrap_or_default(),
                    g["detail"].as_str().unwrap_or_default()
                );
            }
            for t in out["totals"].as_array().into_iter().flatten() {
                println!("  total  {}", t["line"].as_str().unwrap_or_default());
            }
            for (side, key) in [("before", "before"), ("after", "after")] {
                let steps: Vec<String> = out[key]["nodes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|n| n["label"].as_str().unwrap_or_default().to_string())
                    .collect();
                println!("  {side}: {}", steps.join(" → "));
            }
        }
    };
    if preview {
        print(&out);
        return Ok(());
    }
    if let Some(b) = blocked {
        print(&out);
        anyhow::bail!("{mart}: {b}; nothing was recorded");
    }
    workflow::gate(settings, ctx)?;
    let Some(mut d) = draft else {
        anyhow::bail!(
            "{mart} has no requirement in this project's state: `lakehouse requirements draft --mart \
             {mart} --file {}` first",
            marts::description_path(mart)
        );
    };
    // Approved as it stands, before this edit: the approval's digest is the current text and
    // the committed one.
    let prior = requirements::read_approval(&req_dir, mart)?;
    let was_approved = prior.as_ref().is_some_and(|a| {
        let before_text = ekos_lakehouse_gold::requirements::render(&d.spec);
        requirements::state(
            &before_text,
            &requirements::evaluate(&d.spec, p),
            Some(a),
            requirements::committed(repo, mart).as_deref(),
        ) == "approved"
    });
    d.spec = after_spec;
    let by = reviewer(m.get_one::<String>("by"))?;
    d.record.log.push(requirements::Logged {
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        by: by.clone(),
        change: mart_edit::log_line(step, &step_label, &said, class.class),
    });
    let ev = requirements::evaluate(&d.spec, p);
    let text = ekos_lakehouse_gold::requirements::render(&d.spec);
    // EKOS RFC 0260 demo, gap 8: an additive edit (a new column; every existing one keeps its
    // values, the gates passed) to an approved requirement carries the approval forward, so it
    // goes to propose → merge → build without a second review. A modifying edit still waits.
    let carried = if let (true, true, true, Some(a)) = (
        class.class == "additive",
        was_approved,
        ev.questions.is_empty(),
        prior.as_ref(),
    ) {
        Some(commit_approval(
            ctx,
            repo,
            &req_dir,
            mart,
            &text,
            &ev.needs,
            &by,
            Some(format!(
                "additive edit ({said}); the approval of {} at {} carried forward",
                a.by, a.at
            )),
        )?)
    } else {
        None
    };
    let a = requirements::read_approval(&req_dir, mart)?;
    d.record.state = requirements::state(
        &text,
        &ev,
        a.as_ref(),
        requirements::committed(repo, mart).as_deref(),
    )
    .to_string();
    d.record.questions = ev.questions.len();
    requirements::write(&req_dir, &d.spec, &d.record)?;
    ekos_common::run_log::emit(
        "marts",
        "edited",
        &json!({"mart": mart, "step": step, "edit": e, "class": class.class, "by": by}),
    );
    out["recorded"] = json!(true);
    out["state"] = json!(d.record.state);
    out["approval_carried"] = json!(carried.is_some());
    print(&out);
    if let Some(a) = carried {
        println!(
            "{mart}: additive edit — the approval carries forward (digest {}, by {by}); propose, \
             merge, build and reconcile",
            &a.digest[..16]
        );
        return Ok(());
    }
    println!(
        "{mart}: the requirement changed ({}); approve it again, then propose, merge, build and \
         reconcile{}",
        d.record.state,
        if settings.require_plan_approval.unwrap_or(false) {
            " — this project requires sign-off, so the edit is a proposal to the approver"
        } else {
            ""
        }
    );
    Ok(())
}

/// EKOS RFC 0257 §3.3: each step's counts, run on the engine now under the probe rules; never
/// stored.
fn mart_step_rows(
    settings: &settings::Settings,
    plan: &ekos_lakehouse_bronze::plan::Plan,
    ir: &ekos_semantic::transform_ir::TransformGraph,
    min_cell: i64,
) -> anyhow::Result<std::collections::BTreeMap<u32, serde_json::Value>> {
    let tag = ekos_lakehouse_bronze::plan::layer_tag(&plan.settings.namespace_prefix);
    let p = mart_rows::plan(ir, &plan.settings.target_catalog, tag, plan);
    let on = settings.clone();
    let queries = p.queries.clone();
    let counts = off_runtime(move || {
        let r = on.bronze_reader()?;
        let mut out: std::collections::BTreeMap<
            u32,
            std::collections::BTreeMap<&'static str, i64>,
        > = Default::default();
        for q in &queries {
            let sql = reconcile::in_dialect(&q.sql, r.dialect())?;
            let row = r.query(&sql)?.into_iter().next().unwrap_or_default();
            let n: i64 = row
                .first()
                .and_then(|x| x.parse().ok())
                .ok_or_else(|| anyhow::anyhow!("step {}: not a count", q.step))?;
            out.entry(q.step).or_default().insert(q.measure, n);
        }
        Ok(out)
    })?;
    Ok(mart_rows::present(
        &p,
        &counts,
        ir.nodes.len() as u32,
        min_cell,
    ))
}

/// EKOS RFC 0257 §3.4: the annotations on the plan's silver tables, from the project's ledger;
/// none when there is no ledger yet.
fn mart_notes(
    ctx: &CommandContext<'_>,
    plan: Option<&ekos_lakehouse_bronze::plan::Plan>,
) -> marts::Notes {
    let Some(plan) = plan else {
        return marts::Notes::default();
    };
    match ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)
        .and_then(|s| Ok(s.all_objects()?))
    {
        Ok(objects) => marts::notes(&objects, plan),
        Err(_) => marts::Notes::default(),
    }
}

/// The marts file `lakehouse gold publish` replaces (EKOS RFC 0259).
fn marts_file(settings: &settings::Settings, repo: &std::path::Path) -> std::path::PathBuf {
    repo.join(
        settings
            .gold
            .marts_file
            .as_deref()
            .unwrap_or(gold_duckdb::DEFAULT_MARTS_FILE),
    )
}

/// The marts of the dbt-duckdb project, compiled from their committed descriptions.
fn duckdb_marts(
    ctx: &CommandContext<'_>,
    repo: &std::path::Path,
    plan: &ekos_lakehouse_bronze::plan::Plan,
) -> anyhow::Result<Vec<gold_duckdb::MartToCheck>> {
    let notes = mart_notes(ctx, Some(plan));
    gold_duckdb::marts_in(repo)
        .into_iter()
        .map(|mart| {
            let (spec, resolved, compiled) =
                marts::compiled(repo, plan, &mart, &notes.instructions)?;
            Ok(gold_duckdb::MartToCheck {
                spec,
                resolved,
                compiled,
            })
        })
        .collect()
}

/// `lakehouse gold publish` (EKOS RFC 0259 L3): build, test, reconcile, then publish — or leave
/// the published marts file as it was and say why. Each mart's run and reconciliation is
/// recorded as RFC 0196/0228 record a dbt-trino build's, so health and freshness (RFC 0258) see
/// DuckDB marts as they see Trino ones.
fn gold_publish(
    ctx: &CommandContext<'_>,
    settings: &settings::Settings,
    run: Option<String>,
) -> anyhow::Result<()> {
    let repo = pipeline_dir(settings, ctx);
    let plan = plan_cmd::read_lock(&repo)?;
    anyhow::ensure!(
        plan.settings.gold_engine == ekos_lakehouse_bronze::GoldEngine::Duckdb,
        "gold is built on {} in this plan: set `engine = \"duckdb\"` in \
         [extensions.lakehouse.gold] and run `lakehouse generate`",
        plan.settings.gold_engine.name()
    );
    let marts = duckdb_marts(ctx, &repo, &plan)?;
    anyhow::ensure!(
        !marts.is_empty(),
        "no mart in {}/models/gold: propose one with `lakehouse marts propose`",
        ekos_lakehouse_gold::duckdb::PROJECT_DIR
    );
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let run = run.unwrap_or_else(|| format!("publish-{stamp}"));
    let paths = gold_duckdb::Paths::of(&marts_file(settings, &repo));
    let target = std::env::temp_dir().join(format!(
        "ekos-lh-gold-duckdb-{stamp}-{}",
        std::process::id()
    ));
    let mut steps = gold_duckdb::LiveSteps {
        repo: repo.clone(),
        dbt: settings.gold.dbt.clone().unwrap_or_else(|| "dbt".into()),
        duckdb: gold_duckdb::DuckDbRunner {
            python: settings
                .gold
                .python
                .clone()
                .unwrap_or_else(|| "python3".into()),
        },
        settings: settings.clone(),
        plan,
        marts,
        target: target.clone(),
    };
    let p = off_runtime(|| Ok(gold_duckdb::publish(&paths, &mut steps)))?;
    let _ = std::fs::remove_dir_all(&target);
    let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
    let marts_dir = marts::state_dir(ctx.config, ctx.cwd);
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    for mut r in p.reports.clone() {
        r.run_id = run.clone();
        facts::record_run(store.as_ref(), &r)?;
        if let Some(mart) = marts::mart_of(&r.table) {
            marts::write_run(
                &marts_dir,
                mart,
                &marts::LastRun {
                    run_id: run.clone(),
                    at: at.clone(),
                    status: r.status.clone(),
                    rows: r.rows,
                    message: r.message.clone(),
                },
            )?;
        }
    }
    for m in &p.reconciliations {
        let r = marts::Reconciliation {
            mart: m.mart.clone(),
            at: at.clone(),
            run_id: Some(run.clone()),
            measures: m.totals.clone(),
        };
        facts::record_mart_reconciliation(store.as_ref(), &r)?;
        marts::write_reconciliation(&marts_dir, &r)?;
        for t in &r.measures {
            println!(
                "{}.{}: mart {} / silver {} — {}",
                m.mart,
                t.measure,
                t.mart_total,
                t.silver_total,
                if t.equal { "equal" } else { "DIFFERS" }
            );
        }
    }
    ekos_common::run_log::emit(
        "gold",
        if p.published { "published" } else { "refused" },
        &serde_json::json!({
            "run": run,
            "marts": p.reports.iter().map(|r| &r.table).collect::<Vec<_>>(),
            "file": paths.published,
            "bytes": p.bytes,
            "refused": p.refused.as_ref().map(|(step, why)| serde_json::json!({"step": step, "why": why})),
        }),
    );
    match &p.refused {
        None => {
            println!(
                "published {} mart(s) to {} ({} bytes)",
                p.reports.iter().filter(|r| r.layer == "gold").count(),
                paths.published.display(),
                p.bytes.unwrap_or(0)
            );
            Ok(())
        }
        Some((step, why)) => anyhow::bail!(
            "not published ({step}): {why}. {} is unchanged; the build is in {}",
            paths.published.display(),
            paths.next.display()
        ),
    }
}

/// `lakehouse marts reconcile` for a DuckDB mart (EKOS RFC 0259 L5): its measures in the
/// published marts file against silver in Trino.
fn duckdb_totals(
    settings: &settings::Settings,
    repo: &std::path::Path,
    plan: &ekos_lakehouse_bronze::plan::Plan,
    m: gold_duckdb::MartToCheck,
) -> anyhow::Result<Vec<marts::Totals>> {
    let file = marts_file(settings, repo);
    anyhow::ensure!(
        file.is_file(),
        "{} is not published yet: `lakehouse gold publish`",
        file.display()
    );
    let mut steps = gold_duckdb::LiveSteps {
        repo: repo.to_path_buf(),
        dbt: String::new(),
        duckdb: gold_duckdb::DuckDbRunner {
            python: settings
                .gold
                .python
                .clone()
                .unwrap_or_else(|| "python3".into()),
        },
        settings: settings.clone(),
        plan: plan.clone(),
        marts: vec![m],
        target: std::path::PathBuf::new(),
    };
    let out = off_runtime(|| gold_duckdb::Steps::reconcile(&mut steps, &file))?;
    Ok(out.into_iter().flat_map(|m| m.totals).collect())
}

/// `lakehouse graph check` (EKOS RFC 0312 P5.5): the graph from the pipeline repository against the lineage of the
/// latest compiled model. Reads only.
fn graph_check_cmd(
    ctx: &CommandContext<'_>,
    engines: &engines::Engines,
    m: &clap::ArgMatches,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    let repo = pipeline_dir(&settings, ctx);
    let graph = flow_graph::build(&repo)?;
    let model_path = ctx.config.ekos_dir(ctx.cwd).join("ckm").join("model.json");
    let model: ekos_semantic::CkModel = ekos_common::compress::read_json_auto(&model_path)
        .map_err(|e| {
            anyhow::anyhow!(
                "{}: {e}; compile the project first (`compile`, then `commit`)",
                model_path.display()
            )
        })?;
    let check = flow_graph::lineage::cross_check(&graph, &graph_check::ledger_edges(&model));
    if m.get_flag("json") {
        println!("{}", serde_json::to_string_pretty(&check)?);
    } else {
        print!("{}", graph_check::render(&check));
    }
    Ok(())
}

/// `lakehouse trace` (EKOS RFC 0326): reads the pipeline repository, the plan, the state
/// directory and the ledger (read-only); writes nothing.
/// `lakehouse policies compile` (EKOS RFC 0318 §5.1, P6.17).
fn policies_cmd(
    ctx: &CommandContext<'_>,
    engines: &engines::Engines,
    m: &clap::ArgMatches,
) -> anyhow::Result<()> {
    let Some(("compile", m)) = m.subcommand() else {
        anyhow::bail!("lakehouse policies compile");
    };
    let settings = settings_in(ctx, engines)?;
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock_for(&repo, &settings)?;
    let day = match m.get_one::<String>("as-of") {
        Some(d) => d.clone(),
        None => chrono::Utc::now().format("%Y-%m-%d").to_string(),
    };
    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
    let c = ekos::commands::govern::catalog(ctx.config, ctx.cwd, store.as_ref())?;
    let compiled = ekos_govern::compile::compile(
        &c.policies,
        &c.labels.labels,
        &c.index,
        &c.products,
        &c.places,
        &day,
    );
    let (doc, unmapped) = policies::endpoint_document(&compiled, &plan);
    let out = m
        .get_one::<String>("out")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            ctx.config
                .ekos_dir(ctx.cwd)
                .join("lakehouse")
                .join("endpoint-policies.json")
        });
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&out, serde_json::to_string_pretty(&doc)?)?;
    if m.get_flag("json") {
        println!("{}", serde_json::to_string_pretty(&doc)?);
        return Ok(());
    }
    let labelled = doc["labelled"].as_object().map_or(0, |o| o.len());
    println!(
        "{} grant(s), {labelled} lake table(s) with labelled columns (masked unless granted), as of {day} → {}",
        doc["grants"].as_array().map_or(0, Vec::len),
        out.display()
    );
    for g in doc["grants"].as_array().into_iter().flatten() {
        println!(
            "  {:<32} role {:<20} {} table(s)",
            g["policy"].as_str().unwrap_or_default(),
            g["group"].as_str().unwrap_or_default(),
            g["tables"].as_array().map_or(0, Vec::len)
        );
    }
    for s in &compiled.skipped {
        println!("  not compiled: {s}");
    }
    if !unmapped.is_empty() {
        println!(
            "  {} catalog table(s) are not in the lake (sources, scripts): not the endpoint's to enforce",
            unmapped.len()
        );
    }
    Ok(())
}

fn trace_cmd(
    ctx: &CommandContext<'_>,
    engines: &engines::Engines,
    m: &clap::ArgMatches,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock(&repo).map_err(|_| {
        anyhow::anyhow!(
            "no deployed plan (lakehouse.lock.json) in {}",
            repo.display()
        )
    })?;
    let arg = |k: &str| m.get_one::<String>(k).cloned();
    if let Some(id) = arg("superset-chart") {
        return trace_superset_chart(ctx, &repo, &plan, &id, arg("measure"), m.get_flag("json"));
    }
    let bundle = match arg("dashboard") {
        Some(key) => Some((key.clone(), dashboard_change::bundle_now(&repo, &key)?)),
        None => None,
    };
    let chart = match (&bundle, arg("chart")) {
        (Some((key, b)), Some(want)) => Some(
            b.charts
                .iter()
                .find(|c| c.presentation.title == want || c.key == want)
                .ok_or_else(|| anyhow::anyhow!("dashboard {key} has no chart {want}"))?,
        ),
        _ => None,
    };
    let (mart, measure) = trace_target(chart, arg("mart"), arg("measure"))?;
    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
    let objects = store.all_objects()?;
    let chart_ref = match (&bundle, chart) {
        (Some((key, _)), Some(c)) => Some(trace::ChartRef {
            dashboard: key,
            chart: c,
        }),
        _ => None,
    };
    let t = trace_one(
        ctx,
        store.as_ref(),
        &objects,
        &repo,
        &plan,
        &mart,
        &[measure],
        chart_ref,
    )?
    .remove(0);
    if m.get_flag("json") {
        println!("{}", serde_json::to_string_pretty(&t)?);
    } else {
        print!("{}", trace::render(&t));
    }
    Ok(())
}

/// Trace each of `measures` of one mart.
#[allow(clippy::too_many_arguments)]
fn trace_one(
    ctx: &CommandContext<'_>,
    store: &dyn ekos_ledger::KnowledgeStore,
    objects: &[ekos_kir::KirObject],
    repo: &std::path::Path,
    plan: &ekos_lakehouse_bronze::plan::Plan,
    mart: &str,
    measures: &[String],
    chart: Option<trace::ChartRef<'_>>,
) -> anyhow::Result<Vec<trace::Trace>> {
    let notes = marts::notes(objects, plan);
    let (_, resolved, _) = marts::compiled(repo, plan, mart, &notes.instructions)?;
    let facts = monitor::facts_from(objects)?;
    let recon = marts::read_reconciliation(&marts::state_dir(ctx.config, ctx.cwd), mart);
    let file_of = |o: &ekos_kir::KirObject| -> Option<String> {
        o.evidence
            .iter()
            .find_map(|id| store.get_evidence(id).ok().flatten())
            .map(|e| e.location.path)
    };
    let gold_schema = ekos_lakehouse_bronze::plan::gold_schema(&plan.settings.namespace_prefix);
    let model_path = marts::model_path(plan.settings.gold_engine, mart);
    measures
        .iter()
        .map(|measure| {
            trace::trace(&trace::Input {
                mart,
                measure,
                gold_schema: &gold_schema,
                model_path: &model_path,
                resolved: &resolved,
                plan,
                chart: chart.as_ref().map(|c| trace::ChartRef {
                    dashboard: c.dashboard,
                    chart: c.chart,
                }),
                mart_reconciliation: recon.as_ref(),
                bronze_reconciliations: &facts.reconciliations,
                objects,
                file_of: &file_of,
            })
        })
        .collect()
}

/// Every mart the pipeline repository describes, with its measure names.
fn mart_measures(repo: &std::path::Path) -> Vec<(String, Vec<String>)> {
    ask_cmd::existing_marts(repo)
        .0
        .into_iter()
        .map(|s| {
            let ms = s.measures.iter().map(|(n, _)| n.clone()).collect();
            (s.mart, ms)
        })
        .collect()
}

/// `lakehouse trace --superset-chart <id>` (EKOS RFC 0319, P7.9): every measure a Superset chart
/// shows, from `dashboards sync`'s record. The JSON holds the chart, each measure's trace, and all
/// hops in one list (with their measure) for a table view.
fn trace_superset_chart(
    ctx: &CommandContext<'_>,
    repo: &std::path::Path,
    plan: &ekos_lakehouse_bronze::plan::Plan,
    id: &str,
    measure: Option<String>,
    json_out: bool,
) -> anyhow::Result<()> {
    let id: i64 = id
        .parse()
        .map_err(|_| anyhow::anyhow!("--superset-chart takes a chart id (a number): {id}"))?;
    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
    let objects = store.all_objects()?;
    let (records, _) = dashboards::read_from(&objects)?;
    let (dash, chart) = records
        .iter()
        .filter(|d| !d.removed)
        .find_map(|d| d.charts.iter().find(|c| c.chart_id == id).map(|c| (d, c)))
        .ok_or_else(|| {
            anyhow::anyhow!("no recorded dashboard has chart {id}: run `lakehouse dashboards sync`")
        })?;
    let marts = mart_measures(repo);
    let (mart, mut measures) =
        trace::chart_target(chart, &marts).map_err(|e| anyhow::anyhow!(e))?;
    if let Some(want) = measure {
        anyhow::ensure!(
            measures.contains(&want),
            "chart {id} shows {} of {mart}, not {want}",
            measures.join(", ")
        );
        measures = vec![want];
    }
    let traces = trace_one(
        ctx,
        store.as_ref(),
        &objects,
        repo,
        plan,
        &mart,
        &measures,
        None,
    )?;
    if json_out {
        let hops: Vec<serde_json::Value> = traces
            .iter()
            .flat_map(|t| {
                t.hops.iter().map(|h| {
                    serde_json::json!({
                        "measure": t.measure, "layer": h.layer, "name": h.name,
                        "status": h.status, "detail": h.detail.join("; "),
                        "evidence": h.evidence.join("; "),
                        "items": h.total.unwrap_or(h.items.len()),
                    })
                })
            })
            .collect();
        let v = serde_json::json!({
            "chart": {"id": chart.chart_id, "name": chart.name, "dashboard_id": dash.dashboard_id,
                      "dashboard": dash.title, "dataset": chart.dataset},
            "mart": mart, "measures": measures, "hops": hops, "traces": traces,
            "text": traces.iter().map(trace::render).collect::<Vec<_>>().join("\n"),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!(
            "chart {} \"{}\" on dashboard \"{}\" reads {mart}: {}",
            chart.chart_id,
            chart.name,
            dash.title,
            measures.join(", ")
        );
        for t in &traces {
            println!();
            print!("{}", trace::render(t));
        }
    }
    Ok(())
}

/// The mart and measure a trace follows: given, or the chart's.
fn trace_target(
    chart: Option<&ekos_lakehouse_gold::dashboard::BundleChart>,
    mart: Option<String>,
    measure: Option<String>,
) -> anyhow::Result<(String, String)> {
    let Some(c) = chart else {
        let mart =
            mart.ok_or_else(|| anyhow::anyhow!("give --mart, or --dashboard and --chart"))?;
        let measure = measure.ok_or_else(|| anyhow::anyhow!("give --measure"))?;
        return Ok((mart, measure));
    };
    let measures: Vec<&ekos_lakehouse_gold::dashboard::TermRecord> =
        c.terms.iter().filter(|t| t.section == "measures").collect();
    let term = match measure {
        Some(want) => measures
            .into_iter()
            .find(|t| t.name == want)
            .ok_or_else(|| anyhow::anyhow!("chart {} has no measure {want}", c.key))?,
        None => match measures.as_slice() {
            [one] => *one,
            _ => anyhow::bail!("chart {} has several measures: give --measure", c.key),
        },
    };
    // `gold.<mart>.<column>`: the mart column the chart reads.
    let column = term.served_by.rsplit('.').next().unwrap_or(&term.name);
    Ok((c.mart.clone(), column.to_string()))
}

/// `lakehouse marts show|graph|propose|merge|build|reconcile` (EKOS RFC 0228, 0257).
async fn marts_cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    let repo = pipeline_dir(&settings, ctx);
    let req_dir = requirements::state_dir(ctx.config, ctx.cwd);
    let dir = marts::state_dir(ctx.config, ctx.cwd);
    let plan = plan_cmd::read_lock(&repo).ok();
    let now = || chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let need = |mart: &Option<String>| -> anyhow::Result<(String, marts::Facts)> {
        let mart = mart.clone().expect("required");
        let f = marts::facts(&req_dir, &dir, &repo, plan.as_ref(), &mart);
        anyhow::ensure!(
            f.approved.is_some(),
            "{mart}: its requirement is not approved, or the approval is no longer valid \
             (`lakehouse requirements show --mart {mart}`)"
        );
        Ok((mart, f))
    };
    match m.subcommand() {
        Some(("dashboards", m)) => {
            let mart = m.get_one::<String>("mart").expect("required");
            let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
            let c = ekos::commands::govern::catalog(ctx.config, ctx.cwd, store.as_ref())?;
            let rels = |id: &ekos_kir::KirId| store.relationships_for(id).unwrap_or_default();
            let tables = vec![
                format!("lakehouse/gold/gold__{mart}"),
                format!("lakehouse/gold/{mart}"),
            ];
            let rows: Vec<serde_json::Value> = ekos_govern::lineage::dashboards_reading(
                &c.index, &tables, &rels,
            )
            .into_iter()
            .map(|d| {
                serde_json::json!({
                    "dashboard": d.name, "bi_id": d.bi_id, "charts": d.charts.join(", "),
                    "open": d.bi_id.map(|i| format!("/bi?path=/bi/superset/dashboard/{i}/")),
                })
            })
            .collect();
            if m.get_flag("json") {
                println!("{}", serde_json::json!({"mart": mart, "dashboards": rows}));
            } else {
                for r in &rows {
                    println!(
                        "{}  ({})",
                        r["dashboard"].as_str().unwrap_or_default(),
                        r["charts"].as_str().unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        Some(("show", m)) => {
            let v = marts::show(
                &req_dir,
                &dir,
                &repo,
                plan.as_ref(),
                m.get_one::<String>("mart").map(String::as_str),
                &mart_notes(ctx, plan.as_ref()).instructions,
            );
            if m.get_flag("json") {
                println!("{v}");
            } else {
                print!("{}", marts::render(&v));
            }
            Ok(())
        }
        Some((verb @ ("graph" | "rows"), m)) => {
            let mart = m.get_one::<String>("mart").expect("required");
            let p = plan
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("no deployed plan (lakehouse.lock.json)"))?;
            let version = if m.get_flag("proposed") {
                marts::Version::Proposed
            } else {
                marts::Version::Committed
            };
            let (g, ir) = marts::chain(&repo, p, mart, version, &mart_notes(ctx, Some(p)))?;
            let mut v = mart_graph::to_json(&g);
            let counted = verb == "rows";
            if counted {
                let rows = mart_step_rows(&settings, p, &ir, ctx.config.probe.min_cell)?;
                let note = format!(
                    "measured on the engine just now (one query per count, at most {} per request;                      cells under {} hidden; not stored)",
                    mart_rows::BUDGET,
                    ctx.config.probe.min_cell
                );
                mart_graph::with_rows(&mut v, &rows, &note);
            }
            if m.get_flag("json") {
                println!("{v}");
            } else {
                print!("{}", mart_graph::render(&g));
                if counted {
                    for n in v["nodes"].as_array().into_iter().flatten() {
                        println!(
                            "  [{:>2}] rows {}",
                            n["index"],
                            serde_json::to_string(&n["rows"]).unwrap_or_default()
                        );
                    }
                }
            }
            Ok(())
        }
        Some(("edit", m)) => mart_edit_cmd(ctx, &settings, &repo, plan.as_ref(), m),
        Some(("suggest", m)) => {
            let mart = m.get_one::<String>("mart").expect("required");
            let step = *m.get_one::<u32>("step").expect("required");
            let p = plan
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("no deployed plan (lakehouse.lock.json)"))?;
            let notes = mart_notes(ctx, Some(p));
            let (g, _) = marts::chain(&repo, p, mart, marts::Version::Committed, &notes)
                .or_else(|_| marts::chain(&repo, p, mart, marts::Version::Proposed, &notes))?;
            let node = g
                .nodes
                .iter()
                .find(|n| n.index == Some(step))
                .ok_or_else(|| anyhow::anyhow!("{mart} has no step {step}"))?;
            let spec = match requirements::read(&req_dir, mart)? {
                Some(d) => d.spec,
                None => ekos_lakehouse_gold::parse(
                    &marts::file_at(&repo, "HEAD", &marts::description_path(mart))
                        .ok_or_else(|| anyhow::anyhow!("{mart} has no requirement"))?,
                )
                .map_err(|e| anyhow::anyhow!(e))?,
            };
            let (_, _, c) = marts::compiled(&repo, p, mart, &notes.instructions)?;
            let texts: Vec<String> = c
                .tables
                .iter()
                .flat_map(|t| {
                    notes
                        .by_table
                        .get(&t.to_ascii_lowercase())
                        .cloned()
                        .unwrap_or_default()
                })
                .filter(|n| n["state"] == "active")
                .map(|n| {
                    format!(
                        "{} ({}) on {}: {}",
                        n["author"].as_str().unwrap_or_default(),
                        n["kind"].as_str().unwrap_or_default(),
                        n["table"].as_str().unwrap_or_default(),
                        n["text"].as_str().unwrap_or_default()
                    )
                })
                .collect();
            let ask = mart_assist::Ask {
                spec: &spec,
                step: format!("step {step}, {}: {}", node.node_type, node.summary),
                step_type: node.node_type.clone(),
                tables: c.tables.clone(),
                plan: p,
                notes: texts,
                request: m.get_one::<String>("request").expect("required"),
            };
            let model = m
                .get_one::<String>("model")
                .cloned()
                .or_else(|| settings.gold_model.clone())
                .unwrap_or_else(|| "llama3".into());
            let url = settings
                .ollama_url
                .clone()
                .unwrap_or_else(|| "http://127.0.0.1:11434".into());
            let (j, raw) = mart_assist::suggest(&ask, &model, &url).await?;
            let mut v = mart_assist::view(mart, step, &j);
            v["model"] = serde_json::json!(model);
            v["raw"] = serde_json::json!(raw);
            if m.get_flag("json") {
                println!("{v}");
            } else {
                println!(
                    "{}: {}",
                    v["kind"].as_str().unwrap_or_default(),
                    v["text"].as_str().unwrap_or_default()
                );
                if let Some(n) = v["note"].as_str() {
                    println!("  note: {n}");
                }
                if let Some(c) = v["preview"].as_str() {
                    println!("  preview it: {c}");
                }
            }
            Ok(())
        }
        Some(("propose", m)) => {
            workflow::gate(&settings, ctx)?;
            let (mart, _) = need(&m.get_one::<String>("mart").cloned())?;
            gold_draft(ctx, &settings, &repo.join(marts::description_path(&mart))).await
        }
        Some(("merge", m)) => {
            workflow::gate(&settings, ctx)?;
            let (mart, f) = need(&m.get_one::<String>("mart").cloned())?;
            let Some(branch) = marts::proposal_branch(&repo, &mart) else {
                anyhow::bail!("{mart} has no proposal: `lakehouse marts propose --mart {mart}`");
            };
            anyhow::ensure!(
                f.proposed == f.approved,
                "{branch} carries another description than the approved requirement: propose again"
            );
            let by = reviewer(m.get_one::<String>("by"))?;
            let msg = format!("lakehouse: merge gold mart {mart}, approved by {by} (RFC 0228)");
            if let Err(e) = sync::git(&repo, &["merge", "--no-ff", "-q", "-m", &msg, &branch]) {
                let _ = sync::git(&repo, &["merge", "--abort"]);
                anyhow::bail!("{branch} does not merge cleanly ({e}); nothing was merged");
            }
            // RFC 0325: the mart's copy in the other engine's project (the engine was switched)
            // would build and test a stale mart on every run.
            let engine = plan
                .as_ref()
                .map(|p| p.settings.gold_engine)
                .unwrap_or_default();
            let stale = marts::other_engine_files(&repo, engine, &mart);
            if !stale.is_empty() {
                let mut args = vec!["rm", "-q", "--"];
                args.extend(stale.iter().map(String::as_str));
                sync::git(&repo, &args)?;
                let msg = format!(
                    "lakehouse: gold mart {mart} is built on {engine:?}: the other engine's copy removed"
                );
                sync::git(&repo, &["commit", "-q", "-m", &msg])?;
                println!(
                    "removed the other engine's copy of {mart} ({} file(s)): {}",
                    stale.len(),
                    stale.join(", ")
                );
            }
            let commit = sync::git(&repo, &["rev-parse", "HEAD"])?.trim().to_string();
            let a = facts::MartMerge {
                mart: mart.clone(),
                by: by.clone(),
                at: now(),
                note: m.get_one::<String>("note").cloned(),
                branch: branch.clone(),
                commit: commit.clone(),
                requirement_digest: f.approved.clone().unwrap_or_default(),
            };
            let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
            facts::record_mart_merge(store.as_ref(), &a)?;
            sync::git(&repo, &["branch", "-D", &branch])?;
            ekos_common::run_log::emit(
                "marts",
                "merged",
                &serde_json::json!({ "mart": mart, "branch": branch, "commit": commit }),
            );
            println!(
                "{mart} merged by {by} ({}): build it with `lakehouse marts build --mart {mart}`",
                &commit[..12.min(commit.len())]
            );
            Ok(())
        }
        Some(("build", m)) => {
            workflow::gate(&settings, ctx)?;
            let (mart, f) = need(&m.get_one::<String>("mart").cloned())?;
            anyhow::ensure!(
                f.merged,
                "{mart} is not merged yet: `lakehouse marts merge --mart {mart}`"
            );
            let Some(url) = settings.dagster_url.clone() else {
                anyhow::bail!("no dagster-url in [extensions.lakehouse]");
            };
            let wait = m.get_flag("wait");
            let asset = format!("gold__{mart}");
            let id = off_runtime(|| run_cmd::run(&url, "bronze", None, true, wait, Some(&asset)))?;
            ekos_common::run_log::emit(
                "marts",
                if wait { "built" } else { "build launched" },
                &serde_json::json!({ "mart": mart, "asset": asset, "dagster_run": id }),
            );
            if wait {
                println!(
                    "{mart} built: `lakehouse marts reconcile --mart {mart}` checks its totals"
                );
            } else {
                println!("{mart} is building in run {id}");
            }
            Ok(())
        }
        Some(("reconcile", m)) => {
            let (mart, f) = need(&m.get_one::<String>("mart").cloned())?;
            anyhow::ensure!(f.merged, "{mart} is not merged yet");
            let p = plan
                .clone()
                .ok_or_else(|| anyhow::anyhow!("no deployed plan"))?;
            let (spec, resolved, c) =
                marts::compiled(&repo, &p, &mart, &mart_notes(ctx, Some(&p)).instructions)?;
            let measures: Vec<marts::Totals> =
                if p.settings.gold_engine == ekos_lakehouse_bronze::GoldEngine::Duckdb {
                    // EKOS RFC 0259 L5: the published marts file against silver in Trino.
                    let totals = duckdb_totals(
                        &settings,
                        &repo,
                        &p,
                        gold_duckdb::MartToCheck {
                            spec,
                            resolved,
                            compiled: c,
                        },
                    )?;
                    anyhow::ensure!(
                        !totals.is_empty(),
                        "{mart} has no additive measure (sum or count) to reconcile"
                    );
                    totals
                } else {
                    let queries = ekos_lakehouse_gold::reconcile_sql(
                        &spec,
                        &resolved,
                        &c,
                        &p.settings.target_catalog,
                        &ekos_lakehouse_bronze::plan::gold_schema(&p.settings.namespace_prefix),
                    );
                    anyhow::ensure!(
                        !queries.is_empty(),
                        "{mart} has no additive measure (sum or count) to reconcile"
                    );
                    let conn = settings.trino_connection()?;
                    let rows = off_runtime(|| {
                        let r = ekos_lakehouse_trino::TrinoReader::new(conn)?;
                        queries
                            .iter()
                            .map(|(measure, sql)| {
                                let row = r.read(sql)?.into_iter().next().unwrap_or_default();
                                Ok((measure.clone(), row))
                            })
                            .collect::<anyhow::Result<Vec<_>>>()
                    })?;
                    rows.into_iter()
                        .map(|(measure, row)| {
                            let mart_total = row.first().cloned().unwrap_or_default();
                            let silver_total = row.get(1).cloned().unwrap_or_default();
                            marts::Totals {
                                equal: marts::totals_equal(&mart_total, &silver_total),
                                measure,
                                mart_total,
                                silver_total,
                            }
                        })
                        .collect()
                };
            let r = marts::Reconciliation {
                mart: mart.clone(),
                at: now(),
                run_id: f.run.as_ref().map(|r| r.run_id.clone()),
                measures,
            };
            let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
            facts::record_mart_reconciliation(store.as_ref(), &r)?;
            marts::write_reconciliation(&dir, &r)?;
            for t in &r.measures {
                ekos_common::run_log::emit(
                    "marts",
                    "reconciled",
                    &serde_json::json!({
                        "mart": mart,
                        "measure": t.measure,
                        "mart_total": t.mart_total,
                        "silver_total": t.silver_total,
                        "equal": t.equal,
                    }),
                );
                println!(
                    "{mart}.{}: mart {} / silver {} — {}",
                    t.measure,
                    t.mart_total,
                    t.silver_total,
                    if t.equal { "equal" } else { "DIFFERS" }
                );
            }
            anyhow::ensure!(
                r.measures.iter().all(|t| t.equal),
                "{mart} does not reconcile with silver"
            );
            Ok(())
        }
        _ => anyhow::bail!("lakehouse marts: show, graph, propose, merge, build or reconcile"),
    }
}

/// Silver with the masks the deployed one was built with: `ekos.toml`'s and step 3's, as the last plan read
/// them. Without them silver would be rendered unmasked (EKOS RFC 0260 §2.5).
fn deployed_silver(
    ctx: &CommandContext<'_>,
    settings: &settings::Settings,
) -> anyhow::Result<ekos_lakehouse_silver::SilverSettings> {
    let mut silver = settings.silver_settings();
    let dir = extraction::state_dir(ctx.config, ctx.cwd);
    match extraction::read_proposal(&dir)? {
        Some(p) => {
            let changes = extraction::read_changes(&dir)?;
            silver.pii = extraction::finalize(&settings.engines, &p, &changes, &settings.pii).masks;
        }
        None => eprintln!(
            "note: no plan read here yet: silver is masked by ekos.toml's \
             [extensions.lakehouse] pii only"
        ),
    }
    Ok(silver)
}

/// The project's settings, the native engine's configuration found from its directory.
pub(crate) fn settings_in(
    ctx: &CommandContext<'_>,
    engines: &engines::Engines,
) -> anyhow::Result<settings::Settings> {
    let mut s = settings::load_with(ctx.config, engines)?;
    s.native.base = ctx.cwd.to_path_buf();
    Ok(s)
}

/// Every model's build and tests from dbt's two result files, as ledger facts (RFC 0196).
pub(crate) fn record_dbt_results(
    ctx: &CommandContext<'_>,
    target: &std::path::Path,
    run: &str,
) -> anyhow::Result<String> {
    let reports = monitor::dbt_results(target)?;
    let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
    let failed = reports.iter().filter(|r| r.status != "ok").count();
    let marts_dir = marts::state_dir(ctx.config, ctx.cwd);
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let n = reports.len();
    for mut r in reports {
        r.run_id = run.to_string();
        facts::record_run(store.as_ref(), &r)?;
        // RFC 0228: the Marts page reads each mart's latest build without a ledger scan.
        if let Some(mart) = marts::mart_of(&r.table) {
            marts::write_run(
                &marts_dir,
                mart,
                &marts::LastRun {
                    run_id: r.run_id.clone(),
                    at: at.clone(),
                    status: r.status.clone(),
                    rows: r.rows,
                    message: r.message.clone(),
                },
            )?;
        }
    }
    Ok(format!(
        "recorded {n} dbt model results ({failed} failing) for run {run}"
    ))
}

/// `lakehouse switch` (EKOS RFC 0308, P4.19).
async fn switch_cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    let to = match m.get_one::<String>("engine").map(String::as_str) {
        Some("native") => settings::Engine::Native,
        _ => settings::Engine::Trino,
    };
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock_for(&repo, &settings)?;
    let silver = deployed_silver(ctx, &settings)?;
    let redaction = ctx.config.redaction_config();
    let read = |text: &str| -> anyhow::Result<settings::Settings> {
        let c: ekos_compiler_core::EkosConfig = toml::from_str(text)?;
        settings::load_with(&c, engines)
    };
    let switch = switch::Switch {
        to,
        config_path: ctx.invoked_from.join(ctx.config_path),
        base: ctx.cwd.to_path_buf(),
        repo: repo.clone(),
        plan: &plan,
        silver: &silver,
        settings: &settings,
        read: &read,
        redaction: &redaction,
    };
    let apply = m.get_flag("apply");
    let r = off_runtime(|| switch.run(apply))?;
    if m.get_flag("json") {
        println!("{}", serde_json::to_string(&r)?);
    } else {
        print!("{}", switch::render(&r));
    }
    anyhow::ensure!(
        r.blockers.is_empty(),
        "not switched: see what is in the way"
    );
    if !r.applied {
        eprintln!(
            "nothing is changed: `lakehouse switch {} --apply` does this",
            r.to
        );
        return Ok(());
    }
    let new = read(&std::fs::read_to_string(&switch.config_path)?)?;
    let url = new.dagster_url.clone();
    off_runtime(|| {
        run_cmd::reload_after(url.as_deref(), &repo);
        Ok(())
    })?;
    // The marts were approved as Trino's SQL: DuckDB's is a proposal again, for a person to merge.
    let mut new = new;
    new.native.base = ctx.cwd.to_path_buf();
    for mart in &r.marts {
        let description = repo.join(marts::description_path(mart));
        if let Err(e) = gold_draft(ctx, &new, &description).await {
            eprintln!("{mart} is not proposed: {e:#}");
        }
    }
    eprintln!(
        "switched to {}. Next: merge the marts' proposals, if any, and run the job (`lakehouse run`)",
        r.to
    );
    Ok(())
}

fn jobs_arg(help: &'static str) -> clap::Arg {
    clap::Arg::new("jobs")
        .long("jobs")
        .default_value("4")
        .value_parser(clap::value_parser!(u16).range(1..=64))
        .help(help)
}

fn days_arg(name: &'static str, help: &'static str) -> clap::Arg {
    clap::Arg::new(name)
        .long(name)
        .value_parser(clap::value_parser!(u32))
        .help(help)
}

fn json_lines_arg(help: &'static str) -> clap::Arg {
    clap::Arg::new("json")
        .long("json")
        .action(clap::ArgAction::SetTrue)
        .help(help)
}

fn jobs_of(m: &clap::ArgMatches) -> usize {
    m.get_one::<u16>("jobs").copied().unwrap_or(4).into()
}

/// `lakehouse load` (EKOS RFC 0308, P4.18).
fn native_load(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    native::require(&settings)?;
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock_for(&repo, &settings)?;
    let state = ctx.config.ekos_dir(ctx.cwd).join("lakehouse/deletes.json");
    let load = native::Load {
        settings: &settings,
        plan: &plan,
        repo: &repo,
        cdc_dir: &cdc::state_dir(ctx),
        tables: strings(m, "table"),
        run: run_of(m),
        jobs: jobs_of(m),
        checked: deletes::read_state(&state),
    };
    let json = m.get_flag("json");
    // Recorded some at a time, and told only then: a line is a fact the ledger has.
    let record = |some: &mut Vec<native::Done>| -> anyhow::Result<()> {
        let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
        let mut checked = deletes::read_state(&state);
        for d in some.iter() {
            if let Some(r) = &d.run {
                facts::record_run(store.as_ref(), r)?;
            }
            if let Some(c) = &d.check {
                facts::record_delete_check(store.as_ref(), c)?;
                if c.guard.is_none() {
                    checked.insert(c.table.clone(), c.detected_at.clone());
                }
            }
            if let Some((r, q)) = &d.compared {
                facts::record_reconciliation(store.as_ref(), &load.run, r, q)?;
            }
        }
        drop(store);
        deletes::write_state(&state, &checked)?;
        for d in some.drain(..) {
            if json {
                println!("{}", serde_json::to_string(&d.line)?);
            } else {
                println!("{}", d.line.text());
            }
        }
        Ok(())
    };
    let (mut all, mut failed, mut held) = (0, vec![], vec![]);
    let mut trouble = None;
    let ended = off_runtime(|| {
        native::load(&load, |d| {
            all += 1;
            if d.line.is_failed() {
                failed.push(d.line.table.clone());
            }
            held.push(d);
            if held.len() >= 25 && trouble.is_none() {
                trouble = record(&mut held).err();
            }
        })
    });
    if trouble.is_none() && !held.is_empty() {
        trouble = record(&mut held).err();
    }
    if let Some(e) = trouble {
        return Err(e.context("the tables are loaded, and the ledger does not have all of it"));
    }
    ended?;
    if !failed.is_empty() {
        anyhow::bail!(
            "{} of {all} tables failed: {}",
            failed.len(),
            failed.join(", ")
        );
    }
    Ok(())
}

/// `lakehouse build` (EKOS RFC 0310).
fn native_build(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    let repo = pipeline_dir(&settings, ctx);
    if m.get_flag("list") {
        println!(
            "{}",
            serde_json::to_string(&native::nodes(&settings, &repo)?)?
        );
        return Ok(());
    }
    let run = run_of(m);
    let json = m.get_flag("json");
    let b = native::Build {
        settings: &settings,
        repo: &repo,
        select: strings(m, "select"),
        full_refresh: m.get_flag("full-refresh"),
        vars: m.get_one::<String>("vars").cloned(),
        threads: jobs_of(m),
    };
    let passed = off_runtime(|| {
        native::build(
            &b,
            |v| {
                if json {
                    println!("{v}");
                } else if let Some(line) = native::build_line(&v) {
                    println!("{line}");
                }
                Ok(())
            },
            |target| {
                eprintln!("{}", record_dbt_results(ctx, target, &run)?);
                Ok(())
            },
        )
    })?;
    anyhow::ensure!(passed, "silver has failures (run {run})");
    Ok(())
}

/// `lakehouse catalog move` (EKOS RFC 0309 §3).
fn catalog_move(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    native::require(&settings)?;
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock_for(&repo, &settings)?;
    let to = m.get_one::<std::path::PathBuf>("to").expect("required");
    let mv = native::Move {
        to: ctx.invoked_from.join(to),
        copy_files: m.get_flag("copy-files"),
        forget: m.get_flag("forget"),
        apply: m.get_flag("apply"),
        jobs: jobs_of(m),
    };
    let mut n: std::collections::BTreeMap<String, usize> = Default::default();
    let mut bytes = 0;
    let kept = off_runtime(|| {
        native::move_catalog(&settings, &plan, &repo, &mv, |v| {
            let state = v["state"].as_str().unwrap_or("failed").to_string();
            if let Some(e) = v["error"].as_str() {
                println!("failed   {}  {e}", v["table"].as_str().unwrap_or_default());
            }
            bytes += v["copied_bytes"].as_u64().unwrap_or(0);
            *n.entry(state).or_default() += 1;
            Ok(())
        })
    });
    for (state, n) in &n {
        println!("{n:>6}  {}", state.replace('_', " "));
    }
    if bytes > 0 {
        println!("{bytes} bytes copied");
    }
    match kept? {
        Some(kept) => println!(
            "the project's lake.toml is the new catalog's; the old one is {}",
            kept.display()
        ),
        None => eprintln!("nothing is changed: --apply does this"),
    }
    Ok(())
}

/// `lakehouse maintain` (EKOS RFC 0308 §4.4).
fn native_maintain(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    native::require(&settings)?;
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock_for(&repo, &settings)?;
    let mut policy = vec![format!("--jobs={}", jobs_of(m))];
    for k in ["expire-days", "retain-last", "orphan-days"] {
        if let Some(n) = m.get_one::<u32>(k) {
            policy.push(format!("--{k}={n}"));
        }
    }
    if m.get_flag("dry-run") {
        policy.push("--dry-run".into());
    }
    let ok = off_runtime(|| {
        native::maintain(&settings, &plan, &repo, &policy, |v| {
            println!("{v}");
            Ok(())
        })
    })?;
    anyhow::ensure!(ok, "not every table was maintained");
    Ok(())
}

fn strings(m: &clap::ArgMatches, name: &str) -> Vec<String> {
    m.get_many::<String>(name)
        .map(|v| v.cloned().collect())
        .unwrap_or_default()
}

/// `--run-id`, or a name for a run started by hand.
fn run_of(m: &clap::ArgMatches) -> String {
    m.get_one::<String>("run-id")
        .cloned()
        .unwrap_or_else(|| format!("manual-{}", monitor::now()))
}

/// `lakehouse deletes` (RFC 0225 §2.4).
fn deletes_cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    use ekos_lakehouse_bronze::Cadence;
    let settings = settings_in(ctx, engines)?;
    let plan = plan_cmd::read_lock_for(&pipeline_dir(&settings, ctx), &settings)?;
    let name = m.get_one::<String>("table").expect("required");
    let t = plan
        .tables
        .iter()
        .find(|t| &format!("{}.{}", t.schema, t.table) == name)
        .ok_or_else(|| anyhow::anyhow!("{name} is not in the deployed plan"))?;
    let Some(dp) = &deletes::plan_for(t, settings.native.enabled) else {
        anyhow::bail!(
            "{name} has no delete plan: it loads in full (deletes leave with the replacement) or \
             its generated deletes.sql finds them"
        );
    };
    let now = chrono::Utc::now();
    let run = run_of(m);
    let state_path = ctx.config.ekos_dir(ctx.cwd).join("lakehouse/deletes.json");
    let mut state = deletes::read_state(&state_path);
    let last = state.get(name).cloned();
    if let Cadence::Audit { days } = dp.cadence
        && !m.get_flag("force")
        && !deletes::due(last.as_deref(), days, now)
    {
        println!(
            "{name}: audit not due (last checked {}, every {days} days)",
            last.unwrap_or_default()
        );
        return Ok(());
    }
    let accept = m.get_flag("accept");
    let lock = pipeline_dir(&settings, ctx).join("lakehouse.lock.json");
    let (check, op) = off_runtime(|| {
        let src = plan_cmd::connect_source(&settings, &format!("lakehouse-{run}"))?;
        let tgt = settings.bronze_reader()?;
        deletes::run(&deletes::Run {
            settings: &settings,
            plan: &plan,
            lock: &lock,
            table: t,
            how: dp,
            source: src.reader(),
            bronze: tgt.as_ref(),
            run: &run,
            last,
            accept,
        })
    })?;
    let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
    facts::record_delete_check(store.as_ref(), &check)?;
    println!("{}", check.line(op));
    if let Some(why) = check.stopped() {
        anyhow::bail!("{why}");
    }
    state.insert(name.clone(), check.detected_at.clone());
    deletes::write_state(&state_path, &state)
}

/// RFC 0226: the plan read fresh from the source with step 3 in and the deployed renames
/// carried, saved as the proposal, then with the operator's changes applied.
fn fresh(
    settings: &settings::Settings,
    ctx: &CommandContext<'_>,
    repo: &std::path::Path,
) -> anyhow::Result<extraction::Final> {
    let step3 = read_step3(ctx);
    let ledger = facts::plan_facts(settings, ctx)?;
    let mut wf = ledger.write;
    step3.apply_facts(&mut wf);
    let (mut plan, caps, rows) = {
        let redaction = ctx.config.redaction_config();
        off_runtime(|| plan_cmd::build_plan_checked(settings, &redaction, &wf))?
    };
    // RFC 0255 §3.5: what the source engine provides, checked, as one fact per source.
    for d in &caps.downgrades {
        eprintln!("source engine {}: {d}", caps.engine);
    }
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    match facts::open_store_waiting(ctx.config, ctx.cwd)
        .and_then(|store| capabilities::write(store.as_ref(), &format!("plan-{at}"), &caps))
    {
        Ok(()) => {}
        Err(e) => eprintln!("warning: the source's capabilities were not recorded: {e}"),
    }
    // Over a deployed plan: keep its approved renames, and rename in place what the source
    // renamed since, rather than add an empty column.
    let deployed = plan_cmd::read_lock(repo).ok();
    if let Some(deployed) = &deployed {
        ekos_lakehouse_bronze::carry_renames(&mut plan, deployed);
    }
    // RFC 0227: what the application model says about each column, for silver.
    ekos_lakehouse_bronze::attach_code(&mut plan, &ledger.code);
    // EKOS RFC 0303 §7: where ekos-cdc's preflight passes, keyed tables are proposed as `cdc`.
    if let Some(target) = settings.cdc_target() {
        let dir = cdc::state_dir(ctx);
        let tables = cdc::candidates(&plan);
        let prefix = plan.settings.namespace_prefix.clone();
        let pf = off_runtime(|| Ok(cdc::preflight(settings, &target, &prefix, &tables, &dir)))?;
        for line in cdc::propose(&mut plan, &pf) {
            eprintln!("{line}");
        }
    }
    let mut excluded = step3.apply_plan(&mut plan);
    excluded.extend(step3.hold_unsigned(&mut plan, deployed.as_ref()));
    excluded.sort_by(|a, b| a.table.cmp(&b.table));
    let masks = step3.masks_for(&plan);
    let p = extraction::Proposal {
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        plan,
        facts: wf,
        masks,
        excluded,
        step3: step3.subjects,
        writer_findings: read_writer_findings(ctx),
        rows,
    };
    let dir = extraction::state_dir(ctx.config, ctx.cwd);
    extraction::write_proposal(&dir, &p)?;
    let changes = extraction::read_changes(&dir)?;
    Ok(extraction::finalize(
        &settings.engines,
        &p,
        &changes,
        &settings.pii,
    ))
}

/// EKOS RFC 0256 §3.6: the current interaction findings that warn. Without a ledger or an
/// observation there are none, and the plan says so on stderr: absence is not evidence.
fn read_writer_findings(ctx: &CommandContext<'_>) -> Vec<writer_warnings::WriterFinding> {
    let read = || -> anyhow::Result<Vec<writer_warnings::WriterFinding>> {
        let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
        let objects =
            ekos::commands::interaction::current_findings(ctx.config, ctx.cwd, store.as_ref())?;
        let text = |o: &ekos_kir::KirObject, k: &str| {
            o.properties
                .get(k)
                .and_then(|v| v.as_str())
                .map(String::from)
        };
        Ok(objects
            .iter()
            .filter_map(|o| {
                let finding = text(o, "finding")?;
                writer_warnings::WARNING_FINDINGS
                    .contains(&finding.as_str())
                    .then(|| writer_warnings::WriterFinding {
                        finding,
                        table: text(o, "table").unwrap_or_default(),
                        actor: text(o, "actor"),
                        operations: o
                            .properties
                            .get("operations")
                            .and_then(|v| v.as_array())
                            .into_iter()
                            .flatten()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect(),
                        detail: o.properties.get("detail").cloned().unwrap_or_default(),
                    })
            })
            .collect())
    };
    match read() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("note: no interaction findings read ({e}); no writer warnings");
            vec![]
        }
    }
}

/// Step 3 from the review; without a ledger or a review, nothing (and the plan says why).
fn read_step3(ctx: &CommandContext<'_>) -> extraction::Step3 {
    let read = || -> anyhow::Result<extraction::Step3> {
        let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
        let r = ekos::commands::review::review_state(ctx.config, ctx.cwd, store.as_ref())?;
        Ok(extraction::step3(&r.statuses, &r.items))
    };
    read().unwrap_or_else(|e| extraction::Step3::unavailable(&format!("no review to read ({e})")))
}

fn print_final(f: &extraction::Final) {
    for a in &f.applied {
        match &a.stale {
            None => println!(
                "change applied: {} — {}",
                a.change.table,
                a.change.change.describe()
            ),
            Some(why) => println!(
                "change NOT applied: {} — {}: {why}",
                a.change.table,
                a.change.change.describe()
            ),
        }
    }
    if !f.excluded.is_empty() {
        println!("{} table(s) out of scope (step 3)", f.excluded.len());
    }
    for n in &f.notes {
        println!("note: {n}");
    }
}

/// RFC 0226 §2.5: under `require-plan-approval`, only the approved plan is built. EKOS RFC 0260
/// X5: under a per-table approval, the approved tables are; the rest is held and named.
fn plan_gate(
    settings: &settings::Settings,
    ctx: &CommandContext<'_>,
    f: &extraction::Final,
    repo: &std::path::Path,
) -> anyhow::Result<(ekos_lakehouse_bronze::plan::Plan, Vec<String>)> {
    if !settings.require_plan_approval.unwrap_or(false) {
        return Ok((f.plan.clone(), vec![]));
    }
    let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
    let Some(o) = store.get_object(&facts::plan_approval_id())? else {
        anyhow::bail!(
            "require-plan-approval: the extraction plan is not approved. Review it (the console's \
             Extraction page, or `lakehouse extraction show`) and approve it"
        );
    };
    let approved = o
        .properties
        .get("digest")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if approved == f.digest {
        return Ok((f.plan.clone(), vec![]));
    }
    let dir = extraction::state_dir(ctx.config, ctx.cwd);
    let recorded = extraction::read_approved(&dir)?.filter(|a| a.digest == approved);
    let deployed = plan_cmd::read_lock(repo).ok();
    if let Some(built) = recorded
        .as_ref()
        .and_then(|a| extraction::buildable(f, a, deployed.as_ref()))
    {
        return Ok(built);
    }
    let by = o
        .properties
        .get("by")
        .and_then(|v| v.as_str())
        .unwrap_or("?");
    let at = o
        .properties
        .get("at")
        .and_then(|v| v.as_str())
        .unwrap_or("?");
    let diff = match &recorded {
        Some(a) => extraction::differences(&a.tables, &f.tables),
        None => "the approved plan's tables are not recorded here".into(),
    };
    anyhow::bail!(
        "the plan differs from the one {by} approved at {at} ({diff}): the source, step 3 or a \
         change moved since. Review the plan and approve it again, or approve single tables \
         (`lakehouse extraction approve --table <schema.table>`)"
    )
}

pub(crate) fn reviewer(by: Option<&String>) -> anyhow::Result<String> {
    by.cloned()
        .or_else(|| std::env::var("USER").ok())
        .filter(|b| !b.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("who is deciding? Pass --as <you>"))
}

/// `lakehouse extraction show|change|approve` (RFC 0226).
fn extraction_cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    use ekos_lakehouse_bronze::extraction::{CadenceChoice, Change, ModeChoice, TableChange};
    let settings = settings_in(ctx, engines)?;
    let dir = extraction::state_dir(ctx.config, ctx.cwd);
    let proposal = extraction::read_proposal(&dir)?;
    let changes = extraction::read_changes(&dir)?;
    let need = || {
        proposal
            .clone()
            .ok_or_else(|| anyhow::anyhow!("no proposed plan yet: run `lakehouse plan` first"))
    };
    let now = || chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    match m.subcommand() {
        Some(("show", m)) => {
            let f = proposal
                .as_ref()
                .map(|p| extraction::finalize(&settings.engines, p, &changes, &settings.pii));
            let a = extraction::read_approved(&dir)?;
            let v = extraction::show(
                proposal.as_ref(),
                f.as_ref(),
                a.as_ref(),
                m.get_one::<String>("table").map(String::as_str),
            );
            if m.get_flag("json") {
                println!("{v}");
            } else {
                print!("{}", extraction::render(&v));
            }
            Ok(())
        }
        Some(("change", m)) => {
            let p = need()?;
            let wanted = m.get_one::<String>("table").cloned().unwrap_or_default();
            let names: Vec<String> = p
                .plan
                .tables
                .iter()
                .map(|t| format!("{}.{}", t.schema, t.table))
                .chain(changes.iter().map(|c| c.table.clone()))
                .collect();
            let exact: Vec<&String> = names
                .iter()
                .filter(|n| n.eq_ignore_ascii_case(&wanted))
                .collect();
            let by_name: std::collections::BTreeSet<&String> = names
                .iter()
                .filter(|n| {
                    n.rsplit_once('.')
                        .is_some_and(|(_, t)| t.eq_ignore_ascii_case(&wanted))
                })
                .collect();
            let table = match (exact.first(), by_name.len()) {
                (Some(t), _) => (*t).clone(),
                (None, 1) => (*by_name.iter().next().unwrap_or(&&wanted)).clone(),
                (None, 0) => anyhow::bail!("{wanted} is not in the proposed plan"),
                (None, _) => anyhow::bail!("{wanted} names several tables: give `schema.table`"),
            };
            let mut next = changes.clone();
            if m.get_flag("undo") {
                let before = next.len();
                next.retain(|c| c.table != table);
                extraction::write_changes(&dir, &next)?;
                ekos_common::run_log::emit(
                    "extraction",
                    "changes undone",
                    &serde_json::json!({ "table": table, "removed": before - next.len() }),
                );
                println!("{table}: {} change(s) removed", before - next.len());
                return Ok(());
            }
            let change = if m.get_flag("keep") {
                Change::Keep
            } else if m.get_flag("full") {
                Change::Mode(ModeChoice::Full)
            } else if m.get_flag("incremental") {
                Change::Mode(ModeChoice::Incremental)
            } else if m.get_flag("cdc") {
                Change::Mode(ModeChoice::Cdc)
            } else if m.get_flag("deletes-every-run") {
                Change::Deletes(CadenceChoice::Run)
            } else if m.get_flag("deletes-audit") {
                Change::Deletes(CadenceChoice::Audit)
            } else if m.get_flag("keep-purged") {
                Change::Purge(ekos_lakehouse_bronze::PurgePolicy::Retain)
            } else {
                Change::Purge(ekos_lakehouse_bronze::PurgePolicy::Propagate)
            };
            let new = TableChange {
                table: table.clone(),
                change,
                reason: m
                    .get_one::<String>("reason")
                    .map(|r| r.trim().to_string())
                    .filter(|r| !r.is_empty()),
                by: reviewer(m.get_one::<String>("by"))?,
                at: now(),
                // RFC 0256 §3.6: a decision on the table answers the writer warnings on it now.
                answers: writer_warnings::evidence_on(
                    &extraction::finalize(&settings.engines, &p, &changes, &settings.pii).warnings,
                    &table,
                ),
            };
            ekos_lakehouse_bronze::extraction::record(&mut next, new.clone());
            let f = extraction::finalize(&settings.engines, &p, &next, &settings.pii);
            if let Some(why) = f
                .applied
                .iter()
                .find(|a| a.change == new)
                .and_then(|a| a.stale.clone())
            {
                anyhow::bail!("{table}: cannot {}: {why}", new.change.describe());
            }
            extraction::write_changes(&dir, &next)?;
            ekos_common::run_log::emit(
                "extraction",
                "changed",
                &serde_json::json!({ "table": table, "change": new.change.describe() }),
            );
            let approved = extraction::read_approved(&dir)?;
            println!(
                "{table}: {} (by {}). {}",
                new.change.describe(),
                new.by,
                match approved {
                    Some(a) if a.digest == f.digest => "The plan is the approved one again.",
                    _ => "The plan needs approving before it is built.",
                }
            );
            Ok(())
        }
        Some(("approve", m)) => {
            let p = need()?;
            let f = extraction::finalize(&settings.engines, &p, &changes, &settings.pii);
            let by = reviewer(m.get_one::<String>("by"))?;
            let only: Vec<String> = m
                .get_many::<String>("table")
                .map(|v| v.cloned().collect())
                .unwrap_or_default();
            let a = if only.is_empty() {
                extraction::approve(
                    &p,
                    &f,
                    &changes,
                    &by,
                    &now(),
                    m.get_one::<String>("note").cloned(),
                )?
            } else {
                let Some(prev) = extraction::read_approved(&dir)? else {
                    anyhow::bail!("no earlier approval: approve the whole plan first");
                };
                extraction::approve_tables(
                    &prev,
                    &f,
                    &only,
                    &by,
                    &now(),
                    m.get_one::<String>("note").cloned(),
                )?
            };
            if !a.only.is_empty() {
                println!(
                    "approved only: {} — every other table keeps what was approved before",
                    a.only.join(", ")
                );
            }
            let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
            facts::record_plan_approval(store.as_ref(), &a)?;
            extraction::write_approved(&dir, &a)?;
            ekos_common::run_log::emit(
                "extraction",
                "approved",
                &serde_json::json!({ "digest": a.digest, "counts": a.counts }),
            );
            let c = &a.counts;
            println!(
                "extraction plan approved by {by}: digest {}\n  incremental {} (deletes every \
                 run {}, audited {}, other {}), full {}, refused {}, out of scope {}, masked \
                 columns {}, changes {}",
                &a.digest[..16],
                c.incremental_every_run + c.incremental_audited + c.incremental_other,
                c.incremental_every_run,
                c.incremental_audited,
                c.incremental_other,
                c.full,
                c.refused,
                c.excluded,
                c.masked_columns,
                a.changes.len()
            );
            Ok(())
        }
        _ => anyhow::bail!("lakehouse extraction: show, change or approve"),
    }
}

/// `lakehouse requirements show|draft|edit|approve` (EKOS RFC 0215).
async fn requirements_cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    use requirements as rq;
    let settings = settings_in(ctx, engines)?;
    let dir = rq::state_dir(ctx.config, ctx.cwd);
    let repo = pipeline_dir(&settings, ctx);
    let plan = plan_cmd::read_lock(&repo).ok();
    let now = || chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let need_plan = || {
        plan.clone().ok_or_else(|| {
            anyhow::anyhow!(
                "no deployed plan: requirements resolve against it (`lakehouse generate`)"
            )
        })
    };
    // After every change: the draft's state, for the workflow bar, and a summary line.
    let report = |spec: &ekos_lakehouse_gold::MartSpec,
                  record: &mut rq::Record,
                  p: &ekos_lakehouse_bronze::plan::Plan|
     -> anyhow::Result<()> {
        let ev = rq::evaluate(spec, p);
        let text = ekos_lakehouse_gold::requirements::render(spec);
        let a = rq::read_approval(&dir, &spec.mart)?;
        let st = rq::state(
            &text,
            &ev,
            a.as_ref(),
            rq::committed(&repo, &spec.mart).as_deref(),
        );
        record.state = st.to_string();
        record.questions = ev.questions.len();
        rq::write(&dir, spec, record)?;
        ekos_common::run_log::emit(
            "requirements",
            "resolved",
            &serde_json::json!({
                "mart": spec.mart,
                "state": st.to_string(),
                "terms": ev.resolved.len(),
                "questions": ev.questions.len(),
                "reads": ev.needs,
            }),
        );
        println!(
            "{}: {st} — {} term(s), {} question(s){}",
            spec.mart,
            ev.resolved.len(),
            ev.questions.len(),
            if ev.needs.is_empty() {
                String::new()
            } else {
                format!(", reads {}", ev.needs.join(", "))
            }
        );
        for (t, q) in &ev.questions {
            println!("  ? {t}: {}", q.text);
            if !q.candidates.is_empty() {
                println!("    candidates: {}", q.candidates.join(", "));
            }
        }
        Ok(())
    };
    match m.subcommand() {
        Some(("show", m)) => {
            let v = rq::show(
                &dir,
                &repo,
                plan.as_ref(),
                m.get_one::<String>("mart").map(String::as_str),
            )?;
            if m.get_flag("json") {
                println!("{v}");
            } else {
                print!("{}", rq::render(&v));
            }
            Ok(())
        }
        Some(("draft", m)) => {
            workflow::gate(&settings, ctx)?;
            let mart = m.get_one::<String>("mart").expect("required").clone();
            rq::valid_name(&mart)?;
            let p = need_plan()?;
            let by = reviewer(m.get_one::<String>("by"))?;
            let (spec, mut record) = if let Some(file) = m.get_one::<std::path::PathBuf>("file") {
                let path = ctx.invoked_from.join(file);
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
                let mut spec = ekos_lakehouse_gold::parse(&text)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
                spec.mart = mart.clone();
                let record = rq::Record {
                    mart: mart.clone(),
                    source: "file".into(),
                    request: None,
                    model: None,
                    attempts: vec![],
                    log: vec![rq::Logged {
                        at: now(),
                        by: by.clone(),
                        change: format!("written from {}", file.display()),
                    }],
                    state: String::new(),
                    questions: 0,
                };
                (spec, record)
            } else {
                let request = m
                    .get_one::<String>("text")
                    .expect("grouped")
                    .trim()
                    .to_string();
                anyhow::ensure!(!request.is_empty(), "say what the mart should show");
                let router =
                    ekos_recovery::LlmRouter::new(&ctx.config.llm, &ctx.config.ekos_dir(ctx.cwd));
                let route = router.route(ekos_recovery::Task::Requirements);
                if route.provider != "ollama" && !m.get_flag("allow-metered") {
                    anyhow::bail!(
                        "the `requirements` task is routed to {} ({}, metered): rerun with \
                         --allow-metered, or route it to a local model with \
                         [llm.tasks.requirements] provider = \"ollama\"",
                        route.models.join(" → "),
                        route.provider
                    );
                }
                let provider = router
                    .provider(ekos_recovery::Task::Requirements)
                    .map_err(|e| anyhow::anyhow!("the requirements model: {e}"))?;
                let excerpt = ekos_lakehouse_gold::requirements::excerpt(
                    &p,
                    &request,
                    8,
                    &settings.silver_settings(),
                );
                let (spec, attempts) =
                    rq::draft_text(provider.as_ref(), &mart, &request, &excerpt.text).await?;
                let model = provider.model_name().to_string();
                let Some(spec) = spec else {
                    // Kept for the operator: what the model said, three times.
                    write_failed_draft(&dir, &mart, &request, &model, &attempts)?;
                    anyhow::bail!(
                        "{model} gave no readable header in {} attempts (kept in {}): write the \
                         description yourself (`--file`), or rephrase the request",
                        attempts.len(),
                        dir.join(format!("{mart}.failed.json")).display()
                    );
                };
                println!(
                    "drafted by {model} from {} table(s) of the plan ({}), in {} attempt(s)",
                    excerpt.tables.len(),
                    excerpt.tables.join(", "),
                    attempts.len()
                );
                let record = rq::Record {
                    mart: mart.clone(),
                    source: "text".into(),
                    request: Some(request),
                    model: Some(model.clone()),
                    attempts,
                    log: vec![rq::Logged {
                        at: now(),
                        by: by.clone(),
                        change: format!("drafted by {model}"),
                    }],
                    state: String::new(),
                    questions: 0,
                };
                (spec, record)
            };
            report(&spec, &mut record, &p)
        }
        Some(("edit", m)) => {
            workflow::gate(&settings, ctx)?;
            let mart = m.get_one::<String>("mart").expect("required");
            let p = need_plan()?;
            let Some(mut d) = rq::read(&dir, mart)? else {
                anyhow::bail!("no requirement {mart}: draft it first");
            };
            let e = rq::edit_from(rq::EditArgs {
                term: m.get_one::<String>("term"),
                value: m.get_one::<String>("value"),
                dimension: m.get_flag("dimension"),
                measure: m.get_flag("measure"),
                drop_term: m.get_one::<String>("drop-term"),
                filter: m.get_one::<String>("filter"),
                drop_filter: m.get_one::<String>("drop-filter"),
            })?;
            let said = ekos_lakehouse_gold::requirements::apply(&mut d.spec, &e)
                .map_err(|e| anyhow::anyhow!("{mart}: {e}"))?;
            d.record.log.push(rq::Logged {
                at: now(),
                by: reviewer(m.get_one::<String>("by"))?,
                change: said.clone(),
            });
            println!("{said}");
            report(&d.spec, &mut d.record, &p)
        }
        Some(("approve", m)) => {
            workflow::gate(&settings, ctx)?;
            let mart = m.get_one::<String>("mart").expect("required");
            let p = need_plan()?;
            let Some(mut d) = rq::read(&dir, mart)? else {
                anyhow::bail!("no requirement {mart}: draft it first");
            };
            let ev = rq::evaluate(&d.spec, &p);
            if !ev.questions.is_empty() {
                anyhow::bail!(
                    "{mart} has {} open question(s) ({}): answer them with `lakehouse \
                     requirements edit` first",
                    ev.questions.len(),
                    ev.questions
                        .iter()
                        .map(|(t, _)| t.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            let by = reviewer(m.get_one::<String>("by"))?;
            let rel = format!("marts/{mart}.md");
            let a = commit_approval(
                ctx,
                &repo,
                &dir,
                mart,
                &d.text,
                &ev.needs,
                &by,
                m.get_one::<String>("note").cloned(),
            )?;
            d.record.log.push(rq::Logged {
                at: a.at.clone(),
                by: by.clone(),
                change: format!("approved (digest {})", &a.digest[..16]),
            });
            println!(
                "{mart} approved by {by}: {rel} committed, digest {}; it reads {}",
                &a.digest[..16],
                a.needs.join(", ")
            );
            report(&d.spec, &mut d.record, &p)
        }
        _ => anyhow::bail!("lakehouse requirements: show, draft, edit or approve"),
    }
}

/// A requirement's approval: the description committed to the pipeline repository (RFC 0195
/// drafts gold from a committed description), the approval file and its ledger fact.
#[allow(clippy::too_many_arguments)]
fn commit_approval(
    ctx: &CommandContext<'_>,
    repo: &std::path::Path,
    dir: &std::path::Path,
    mart: &str,
    text: &str,
    needs: &[String],
    by: &str,
    note: Option<String>,
) -> anyhow::Result<requirements::Approval> {
    let rel = format!("marts/{mart}.md");
    std::fs::create_dir_all(repo.join("marts"))?;
    std::fs::write(repo.join(&rel), text)?;
    sync::git(repo, &["add", &rel])?;
    if sync::git(repo, &["diff", "--cached", "--quiet", "--", &rel]).is_err() {
        sync::git(
            repo,
            &[
                "commit",
                "-q",
                "-m",
                &format!("lakehouse: approve the requirement for mart {mart} (RFC 0215)"),
                "--",
                &rel,
            ],
        )?;
    }
    let a = requirements::Approval {
        mart: mart.to_string(),
        by: by.to_string(),
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        note,
        digest: requirements::sha256(text),
        needs: needs.to_vec(),
    };
    let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
    facts::record_requirement_approval(store.as_ref(), &a)?;
    requirements::write_approval(dir, &a)?;
    ekos_common::run_log::emit(
        "requirements",
        "approved",
        &serde_json::json!({ "mart": mart, "digest": a.digest }),
    );
    Ok(a)
}

fn write_failed_draft(
    dir: &std::path::Path,
    mart: &str,
    request: &str,
    model: &str,
    attempts: &[requirements::Attempt],
) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(
        dir.join(format!("{mart}.failed.json")),
        serde_json::to_string_pretty(&serde_json::json!({
            "mart": mart, "request": request, "model": model, "attempts": attempts,
        }))? + "\n",
    )?;
    Ok(())
}

/// The pipeline repository: `--out`, else `pipeline-dir` relative to the project.
pub(crate) fn pipeline_dir(s: &settings::Settings, ctx: &CommandContext<'_>) -> std::path::PathBuf {
    settings::pipeline_base(ctx.cwd, ctx.config_path)
        .join(s.pipeline_dir.as_deref().unwrap_or("pipeline"))
}

/// Run blocking database work on its own thread, off the async runtime (the clients block).
fn dashboards_cmd(
    ctx: &CommandContext<'_>,
    m: &clap::ArgMatches,
    engines: &engines::Engines,
) -> anyhow::Result<()> {
    let settings = settings_in(ctx, engines)?;
    let late = settings.late_after_minutes.unwrap_or(120);
    let ds = settings.dashboards.clone();
    match m.subcommand() {
        Some(("status", m)) => {
            let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
            let h = dashboards::health(store.as_ref(), late)?;
            if m.get_flag("json") {
                // `as_of` in words beside the time stamp, for the console's table.
                let rows: Vec<serde_json::Value> = h
                    .iter()
                    .map(|d| {
                        let mut v = serde_json::to_value(d).unwrap_or_default();
                        v["as_of"] = serde_json::json!(
                            d.data_as_of
                                .map(dashboards::when)
                                .unwrap_or_else(|| "unknown".into())
                        );
                        v
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(&serde_json::json!({
                        "dashboards": rows,
                        "not_evaluated": ekos_lakehouse_health::dashboard::NOT_EVALUATED,
                    }))?
                );
            } else {
                print!("{}", dashboards::render(&h));
            }
            Ok(())
        }
        Some(("sync", _)) => {
            // RFC 0248 §2.4: bundles in the pipeline repository are the record of what was
            // published; one the Superset fork wrote is committed first.
            let repo = pipeline_dir(&settings, ctx);
            let plan = plan_cmd::read_lock(&repo).ok();
            let mut recorded = vec![];
            if repo.join(".git").exists() {
                recorded = dashboard_change::record_written_bundles(&repo)?;
            }
            let read = off_runtime(|| {
                let sup = dashboards::Superset::connect(&ds)?;
                let mut with_bundles = vec![];
                if let Some(p) = &plan {
                    let target = ekos_lakehouse_gold::dashboard::Target {
                        catalog: p.settings.target_catalog.clone(),
                        gold_schema: ekos_lakehouse_bronze::plan::gold_schema(
                            &p.settings.namespace_prefix,
                        ),
                    };
                    let (digests, mart_reads) = dashboard_change::mart_facts(&repo, p);
                    for (label, b) in dashboard_change::all_bundles(&repo) {
                        if b.superset.is_some() {
                            with_bundles.push(dashboard_change::bundle_record(
                                &sup,
                                &label,
                                &b,
                                &target,
                                &digests,
                                &mart_reads,
                            )?);
                        }
                    }
                }
                // EKOS RFC 0319 P7.10: every dashboard and chart, whoever made them, for the catalog.
                let all = bi_assets::read_all(&sup)?;
                Ok((dashboards::read_superset(&ds, &sup, &with_bundles)?, all))
            })?;
            let (read, (bi_dashboards, bi_charts)) = read;
            for (key, r) in &recorded {
                match r {
                    Ok(c) => println!("bundle {key}: committed as {}", &c[..12.min(c.len())]),
                    Err(e) => println!("bundle {key}: {e}"),
                }
            }
            let store = facts::open_store_waiting(ctx.config, ctx.cwd)?;
            let run = format!("dashboards-{}", monitor::now());
            let (n, removed) = dashboards::sync(store.as_ref(), &read, late, &run)?;
            for d in &read {
                println!(
                    "{:<6} {:<40} {} chart(s)",
                    d.dashboard_id,
                    d.title,
                    d.charts.len()
                );
            }
            println!("recorded {n} dashboard(s), {removed} no longer in Superset");
            let objects = store.all_objects()?;
            let refs: Vec<&ekos_kir::KirObject> = objects.iter().collect();
            let marts: Vec<String> = mart_measures(&repo).into_iter().map(|(m, _)| m).collect();
            let edge_exists = |r: &ekos_kir::KirRelationship| {
                store
                    .relationships_for(&r.from)
                    .map(|v| v.iter().any(|e| e.id == r.id))
                    .unwrap_or(false)
            };
            let bi = bi_assets::plan(&bi_dashboards, &bi_charts, &refs, &marts, &edge_exists);
            bi_assets::write(store.as_ref(), &run, &bi)?;
            println!(
                "catalog: {} dashboard(s), {} chart(s) in Superset; wrote {} object(s), {} edge(s); {} removed",
                bi.dashboards,
                bi.charts,
                bi.objects.len(),
                bi.relationships.len(),
                bi.removed
            );
            for u in &bi.unresolved {
                println!("  no ledger table for {u}");
            }
            Ok(())
        }
        Some(("publish-health", m)) => {
            let dry = m.get_flag("dry-run");
            anyhow::ensure!(
                dry || ds.superset_header == Some(true),
                "writing to Superset is off: set superset-header = true in \
                 [extensions.lakehouse.dashboards] (or use --dry-run)"
            );
            let h = {
                let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
                dashboards::health(store.as_ref(), late)?
            };
            let said = off_runtime(|| {
                let sup = dashboards::Superset::connect(&ds)?;
                dashboards::publish(&ds, &h, &sup, dry)
            })?;
            for s in &said {
                println!("{s}");
            }
            Ok(())
        }
        Some(("access", m)) => {
            let dry = m.get_flag("dry-run");
            anyhow::ensure!(
                dry || ds.superset_access == Some(true),
                "writing roles to Superset is off: set superset-access = true in \
                 [extensions.lakehouse.dashboards] (or use --dry-run)"
            );
            let db = ds.superset_endpoint_database_id.ok_or_else(|| {
                anyhow::anyhow!(
                    "set superset-endpoint-database-id in [extensions.lakehouse.dashboards]"
                )
            })?;
            let path = m
                .get_one::<String>("policies")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    ctx.config
                        .ekos_dir(ctx.cwd)
                        .join("lakehouse")
                        .join("endpoint-policies.json")
                });
            let doc: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| {
                    anyhow::anyhow!(
                        "{}: {e} (run `lakehouse policies compile` first)",
                        path.display()
                    )
                })?)?;
            let grants = doc["grants"].as_array().cloned().unwrap_or_default();
            let out = off_runtime(|| {
                let sup = dashboards::Superset::connect(&ds)?;
                superset_access::sync(&sup, db, &grants, dry)
            })?;
            if m.get_flag("json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"roles": out, "dry_run": dry})
                    )?
                );
            } else {
                for o in &out {
                    let verb = if dry { "would" } else { "did" };
                    println!(
                        "{}: {}{} added, {} removed ({verb})",
                        o.role,
                        if o.created { "created; " } else { "" },
                        o.added.len(),
                        o.removed.len()
                    );
                    for x in o.removed.iter().take(5) {
                        println!("  drift, put back: {x}");
                    }
                    for x in &o.missing {
                        println!("  Superset has no permission {x} yet");
                    }
                }
            }
            Ok(())
        }
        Some(("list", m)) => {
            let repo = pipeline_dir(&settings, ctx);
            let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
            let v = dashboard_cli::list_json(&store.all_objects()?, &repo);
            if m.get_flag("json") {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for r in v["dashboards"].as_array().into_iter().flatten() {
                    println!(
                        "{:<6} {:<40} {:<20} {}",
                        r["superset_id"],
                        r["title"].as_str().unwrap_or_default(),
                        r["key"].as_str().unwrap_or("-"),
                        r["state"].as_str().unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        Some(("charts", m)) => {
            let repo = pipeline_dir(&settings, ctx);
            let store = ekos::commands::store::open_store_read_only(ctx.config, ctx.cwd)?;
            let (records, _) = dashboards::read(store.as_ref())?;
            let marts = mart_measures(&repo);
            let rows = trace::chart_rows(&records, &marts);
            if m.get_flag("json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({"charts": rows}))?
                );
            } else {
                for r in &rows {
                    println!(
                        "{:<6} {:<40} {:<32} {}",
                        r["chart_id"],
                        r["name"].as_str().unwrap_or_default(),
                        r["mart"].as_str().unwrap_or("-"),
                        r["measures"].as_str().unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        Some(("datasets", m)) => dashboard_cli::datasets(
            ctx,
            &settings,
            &pipeline_dir(&settings, ctx),
            m.get_flag("dry-run"),
            m.get_flag("json"),
        ),
        Some((name, sub)) if dashboard_cli::handles(name) => {
            dashboard_cli::run(ctx, &settings, &pipeline_dir(&settings, ctx), name, sub)
        }
        other => anyhow::bail!("unknown dashboards command {other:?}"),
    }
}

pub(crate) fn off_runtime<T: Send>(
    f: impl FnOnce() -> anyhow::Result<T> + Send,
) -> anyhow::Result<T> {
    std::thread::scope(|s| {
        s.spawn(f)
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("the worker thread panicked")))
    })
}
