//! The Lakehouse tab of the EKOS web console (RFC 0199 §1, built on EKOS RFC 0198).
//!
//! The page is data: panels show the JSON of `lakehouse status|tables|proposals --json` (all
//! class read), and actions run catalogue commands as jobs. `tables` and `proposals` read the
//! pipeline repository only — its lock file and its git branches — never the source or Trino.

use crate::plan_cmd::read_lock;
use crate::settings::Settings;
use crate::sync::git;
use ekos::extension::{Action, Column, ConsolePage, PageParam, Panel, View};
use ekos_lakehouse_bronze::mode::LoadMode;
use ekos_lakehouse_bronze::typemap::Lossiness;
use serde_json::{Value, json};
use std::path::Path;

/// The console page (RFC 0198).
pub fn pages() -> Vec<ConsolePage> {
    vec![
        ConsolePage {
            id: "lakehouse",
            module: "lakehouse",
            title: "Lakehouse",
            description: "PostgreSQL to Iceberg, bronze to gold: the state of every table, how each one \
                      loads, and the schema changes and marts waiting for a merge. Buttons run as \
                      jobs; their output is in the run's log.",
            panels: vec![
                Panel {
                    id: "health",
                    title: "Health per table and layer",
                    command: vec!["lakehouse", "status", "--json"],
                    view: View::Table {
                        rows: "",
                        columns: vec![
                            Column::new("/table", "Table"),
                            Column::new("/layer", "Layer"),
                            Column::badge("/state", "State"),
                            Column::new("/evidence/0", "Why"),
                            Column::new("/cause", "Probable cause"),
                        ],
                    },
                    empty: "No runs recorded yet. Generate the pipeline and run it once \
                        (the Dagster job `bronze`).",
                    ..Default::default()
                },
                Panel {
                    id: "dashboards",
                    title: "Dashboards: can the numbers be trusted today",
                    command: vec!["lakehouse", "dashboards", "status", "--json"],
                    view: View::Table {
                        rows: "/dashboards",
                        columns: vec![
                            Column::new("/dashboard_id", "Id"),
                            Column::new("/title", "Dashboard"),
                            Column::badge("/state", "State"),
                            Column::new("/as_of", "Data as of"),
                            Column::new("/evidence/0", "Why"),
                        ],
                    },
                    empty: "No dashboards recorded. Set [extensions.lakehouse.dashboards] and \
                        read them from Superset (Read dashboards from Superset).",
                    ..Default::default()
                },
                Panel {
                    id: "dashboard-versions",
                    title: "Dashboard versions",
                    command: vec!["lakehouse", "dashboards", "versions", "--json"],
                    view: View::Table {
                        rows: "/recent",
                        columns: vec![
                            Column::new("/dashboard", "Dashboard"),
                            Column::new("/version", "Version"),
                            Column::new("/author", "Author"),
                            Column::new("/at", "When"),
                            Column::new("/request", "Request"),
                            Column::new("/changed", "Terms changed"),
                        ],
                    },
                    empty: "No dashboard has a bundle yet: publish one from terms (Superset's Ask \
                        your data, or `lakehouse dashboards publish`), or adopt one.",
                    ..Default::default()
                },
                Panel {
                    id: "dashboard-branches",
                    title: "Dashboard copies and pull requests",
                    command: vec!["lakehouse", "dashboards", "branches", "--json"],
                    view: View::Table {
                        rows: "/branches",
                        columns: vec![
                            Column::new("/dashboard", "Dashboard"),
                            Column::new("/branch", "Branch"),
                            Column::new("/author", "By"),
                            Column::badge("/request", "Pull request"),
                            Column::new("/copy", "Copy in Superset"),
                        ],
                    },
                    empty: "No open copies: every change is on its dashboard.",
                    ..Default::default()
                },
                Panel {
                    id: "proposals",
                    title: "Waiting for a merge",
                    command: vec!["lakehouse", "proposals", "--json"],
                    view: View::Table {
                        rows: "/proposals",
                        columns: vec![
                            Column::badge("/kind", "Kind"),
                            Column::new("/subject", "Table or mart"),
                            Column::new("/summary", "What changes"),
                            Column::new("/branch", "Branch"),
                            Column::new("/at", "Proposed"),
                        ],
                    },
                    empty: "Nothing waiting: every source change was safe, and no mart is proposed.",
                    ..Default::default()
                },
                Panel {
                    id: "tables",
                    title: "Tables and how they load",
                    command: vec!["lakehouse", "tables", "--json"],
                    view: View::Table {
                        rows: "/tables",
                        columns: vec![
                            Column::new("/table", "Table"),
                            Column::badge("/mode", "Load mode"),
                            Column::new("/watermark", "Watermark"),
                            Column::new("/primary_key", "Key"),
                            Column::new("/not_exact", "Columns not landed exactly"),
                        ],
                    },
                    empty: "No pipeline yet: run `lakehouse plan`, then `lakehouse generate`.",
                    ..Default::default()
                },
                Panel {
                    id: "refused",
                    title: "Tables not loaded",
                    command: vec!["lakehouse", "tables", "--json"],
                    view: View::Table {
                        rows: "/refused",
                        columns: vec![
                            Column::new("/table", "Table"),
                            Column::new("/reasons", "Why"),
                        ],
                    },
                    empty: "Every table of the source is loaded.",
                    ..Default::default()
                },
                Panel {
                    id: "stack",
                    title: "Stack",
                    command: vec!["lakehouse", "tables", "--json"],
                    view: View::Fields {
                        fields: vec![
                            Column::new("/settings/trino", "Trino"),
                            Column::new("/settings/dagster", "Dagster"),
                            Column::new("/settings/polaris", "Polaris health"),
                            Column::new("/settings/storage", "Storage"),
                            Column::new("/settings/source", "Source"),
                            Column::new("/settings/target_catalog", "Iceberg catalog"),
                            Column::new("/settings/bronze_schedule", "Bronze schedule"),
                            Column::new("/settings/pipeline", "Pipeline repository"),
                        ],
                    },
                    empty: "No `[extensions.lakehouse]` settings in this project's ekos.toml.",
                    ..Default::default()
                },
            ],
            actions: vec![
                Action {
                    label: "Doctor",
                    command: vec!["lakehouse", "doctor"],
                    ..Default::default()
                },
                Action {
                    label: "Sync source changes",
                    command: vec!["lakehouse", "sync"],
                    ..Default::default()
                },
                Action {
                    label: "Read dashboards from Superset",
                    command: vec!["lakehouse", "dashboards", "sync"],
                    ..Default::default()
                },
                Action {
                    label: "Find dashboards edited in Superset (drift)",
                    command: vec!["lakehouse", "dashboards", "drift"],
                    ..Default::default()
                },
                Action {
                    label: "Preview a change to a dashboard",
                    command: vec!["lakehouse", "dashboards", "change"],
                    flags: vec!["preview"],
                    inputs: vec![
                        ("dashboard", "Dashboard (its key)"),
                        ("text", "What to change, in words"),
                    ],
                    ..Default::default()
                },
                Action {
                    label: "Change a dashboard (yours in place, anyone else's as a copy)",
                    command: vec!["lakehouse", "dashboards", "change"],
                    confirm: Some(
                        "A local model turns your words into a change of terms; it is published \
                         only if every chart reconciles with silver. Someone else's dashboard is \
                         changed as a copy.",
                    ),
                    inputs: vec![
                        ("dashboard", "Dashboard (its key)"),
                        ("text", "What to change, in words"),
                    ],
                    ..Default::default()
                },
                Action {
                    label: "Check the pipeline",
                    command: vec!["lakehouse", "check"],
                    ..Default::default()
                },
                Action {
                    label: "Plan",
                    command: vec!["lakehouse", "plan"],
                    ..Default::default()
                },
                Action {
                    label: "Generate",
                    command: vec!["lakehouse", "generate"],
                    ..Default::default()
                },
                Action {
                    label: "Run the pipeline",
                    command: vec!["lakehouse", "run"],
                    confirm: Some(
                        "Dagster runs the job now: every table is read from the source, loaded \
                         into bronze, reconciled, and silver is built.",
                    ),
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
        docs_page(),
        requirements_page(),
        marts_page(),
        capture_page(),
        flow_page(),
        trace_page(),
        dashboard_change_page(),
        extraction_page(),
        pentaho_page(),
        talend_page(),
        migration_page(),
    ]
}

/// EKOS RFC 0320 §4.1: the Flow module — ekos-flow's graph of the pipeline repository and its runs, read only.
/// Shown where a pipeline repository exists (`lakehouse graph show` answers).
fn flow_page() -> ConsolePage {
    let graph = || vec!["lakehouse", "graph", "show", "--json"];
    ConsolePage {
        id: "flow",
        module: "flow",
        health: vec!["lakehouse", "graph", "health", "--json"],
        title: "Flow",
        description: "ekos-flow runs the pipeline as a graph of steps nobody writes: it is read from the \
                      pipeline repository's own files. The schedules, what each step needs, and the runs \
                      the scheduler recorded.",
        panels: vec![
            Panel {
                id: "graph",
                title: "The graph",
                command: graph(),
                view: View::Fields {
                    fields: vec![
                        Column::new("/assets", "Assets"),
                        Column::new("/edges", "Edges"),
                        Column::new("/pipeline_cron", "Pipeline schedule"),
                        Column::new("/maintenance_cron", "Maintenance schedule"),
                        Column::new("/commit", "Read at commit"),
                    ],
                },
                empty: "No pipeline repository yet: generate the pipeline first.",
                ..Default::default()
            },
            Panel {
                id: "kinds",
                title: "Assets by kind",
                command: graph(),
                view: View::Table {
                    rows: "/kinds",
                    columns: vec![
                        Column::new("/kind", "Kind"),
                        Column::new("/assets", "Assets"),
                    ],
                },
                empty: "",
                ..Default::default()
            },
            Panel {
                id: "runs",
                title: "Runs",
                command: vec!["lakehouse", "graph", "runs", "--json"],
                view: View::Table {
                    rows: "/runs",
                    columns: vec![
                        Column::new("/run", "Run"),
                        Column::badge("/status", "Status"),
                        Column::new("/counts", "Steps"),
                        Column::new("/failure", "First failure"),
                    ],
                },
                empty: "No run recorded by ekos-flow yet (`ekos-flow run` or `serve` from the pipeline repository).",
                ..Default::default()
            },
            Panel {
                id: "steps",
                title: "Pipeline steps",
                command: graph(),
                view: View::Table {
                    rows: "/steps",
                    columns: vec![Column::new("/step", "Step"), Column::new("/needs", "Needs")],
                },
                empty: "",
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// EKOS RFC 0320 §4.1 (P7.13): the Capture module — ekos-cdc's streaming, shown only where
/// ekos-cdc is configured and installed (`lakehouse cdc health`). Start and stop belong to ekos-flow
/// (RFC 0320), not to this page.
fn capture_page() -> ConsolePage {
    let overview = || vec!["lakehouse", "cdc", "overview", "--json"];
    ConsolePage {
        id: "capture",
        module: "capture",
        health: vec!["lakehouse", "cdc", "health", "--json"],
        title: "Capture",
        description: "Change data capture with ekos-cdc: each source's position and how far \
                      behind the source it is, the tables it streams into bronze, and the last \
                      preflight with the DBA script it asks for. From the ledger's progress facts, \
                      written at most once a minute while ekos-cdc runs.",
        panels: vec![
            Panel {
                id: "sources",
                title: "Sources",
                command: overview(),
                view: View::Table {
                    rows: "/sources",
                    columns: vec![
                        Column::new("/source", "Source"),
                        Column::new("/lag_ms", "Behind the source (ms)"),
                        Column::new("/at", "Last progress"),
                        Column::new("/minutes_since", "Minutes ago"),
                        Column::new("/position", "Stored position"),
                        Column::new("/events", "Events (last fact)"),
                    ],
                },
                empty: "No progress recorded yet: run `lakehouse cdc run`.",
                ..Default::default()
            },
            Panel {
                id: "tables",
                title: "Tables streamed",
                command: overview(),
                view: View::Table {
                    rows: "/tables",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::new("/events_last_minute", "Events (last fact)"),
                    ],
                },
                empty: "No table of the deployed plan is in mode cdc.",
                ..Default::default()
            },
            Panel {
                id: "preflight",
                title: "Last preflight",
                command: overview(),
                view: View::Fields {
                    fields: vec![
                        Column::new("/preflight/at", "When"),
                        Column::badge("/preflight/ok", "Passed"),
                        Column::new("/preflight/failed", "Checks missing"),
                        Column::new("/preflight/error", "Could not check"),
                    ],
                },
                empty: "No preflight yet.",
                ..Default::default()
            },
            Panel {
                id: "script",
                title: "DBA script",
                command: overview(),
                view: View::Text { pointer: "/script" },
                empty: "",
                ..Default::default()
            },
        ],
        actions: vec![Action {
            label: "Run the preflight",
            command: vec!["lakehouse", "cdc", "preflight"],
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// EKOS RFC 0319 §4.3 (P7.9): where a dashboard number comes from. Stage 1's lineage panel is
/// this console page; a Superset chart's description links to it with `?superset-chart=<id>`
/// (`publish-health`), and in stage 2 the same command feeds the extension's `explore.panel`.
fn trace_page() -> ConsolePage {
    ConsolePage {
        id: "trace",
        module: "bi",
        title: "Where a number comes from",
        description: "Pick a chart: each measure it shows is traced from the gold mart through \
                      silver and bronze to the source column, the code that writes it, and the \
                      migration scripts that changed it. Verified means a recorded check says so; \
                      stated means a file or the ledger says so; missing means it should be \
                      recorded and is not.",
        params: vec![PageParam {
            name: "superset-chart",
            label: "Chart",
            source: "charts",
            rows: "/charts",
            key: "/chart_id",
        }],
        panels: vec![
            Panel {
                id: "charts",
                title: "Charts (click one)",
                command: vec!["lakehouse", "dashboards", "charts", "--json"],
                view: View::Table {
                    rows: "/charts",
                    columns: vec![
                        Column::new("/chart_id", "Chart"),
                        Column::new("/name", "Title"),
                        Column::new("/dashboard", "Dashboard"),
                        Column::new("/mart", "Mart"),
                        Column::new("/measures", "Measures"),
                        Column::new("/why_not", "Why no trace"),
                    ],
                },
                empty: "No chart recorded: run `lakehouse dashboards sync`.",
                ..Default::default()
            },
            Panel {
                id: "hops",
                title: "The chain",
                command: vec!["lakehouse", "trace", "--json"],
                params: vec!["superset-chart"],
                view: View::Table {
                    rows: "/hops",
                    columns: vec![
                        Column::new("/measure", "Measure"),
                        Column::new("/layer", "Layer"),
                        Column::new("/name", "What"),
                        Column::badge("/status", "Status"),
                        Column::new("/detail", "Facts"),
                        Column::new("/evidence", "From"),
                    ],
                },
                empty: "",
            },
            Panel {
                id: "text",
                title: "In full: writers and schema changes",
                command: vec!["lakehouse", "trace", "--json"],
                params: vec!["superset-chart"],
                view: View::Text { pointer: "/text" },
                empty: "",
            },
        ],
        ..Default::default()
    }
}

/// EKOS RFC 0319 §4.4 point 9 (P7.11): RFC 0258's change flow, started from the dashboard. The health header
/// links here with `?superset-dashboard=<id>`. A dashboard EKOS did not publish is adopted first; a change to
/// someone else's dashboard becomes a copy on a branch, whose merge its author or a reviewer decides.
fn dashboard_change_page() -> ConsolePage {
    let on_dashboard = |label, verb: &'static str| Action {
        label,
        command: vec!["lakehouse", "dashboards", verb],
        binds: vec![("superset-dashboard", "superset-dashboard")],
        inputs: vec![("text", "What to change, in words")],
        ..Default::default()
    };
    let on_branch = |label, verb: &'static str| Action {
        label,
        command: vec!["lakehouse", "dashboards", verb],
        binds: vec![("branch", "branch")],
        ..Default::default()
    };
    ConsolePage {
        id: "dashboard-change",
        module: "bi",
        health: vec![],
        title: "Change a dashboard",
        description: "Ask for a change to a dashboard in words. A local model turns the words into terms; \
                      a change to what a chart counts is published only if it reconciles with silver \
                      (a change of how it is drawn needs no reconciliation). Your own \
                      dashboard changes in place as a new version; anyone else's becomes a copy on a \
                      branch, and its author (or a reviewer) decides the merge. A dashboard EKOS did \
                      not publish is adopted first: its charts are read back as terms over the gold \
                      marts, and nothing in Superset changes.",
        params: vec![
            PageParam {
                name: "superset-dashboard",
                label: "Dashboard",
                source: "dashboards",
                rows: "/dashboards",
                key: "/superset_id",
            },
            PageParam {
                name: "branch",
                label: "Change (branch)",
                source: "branches",
                rows: "/branches",
                key: "/branch",
            },
        ],
        panels: vec![
            Panel {
                id: "dashboards",
                title: "Dashboards (click one)",
                command: vec!["lakehouse", "dashboards", "list", "--json"],
                view: View::Table {
                    rows: "/dashboards",
                    columns: vec![
                        Column::new("/superset_id", "Superset id"),
                        Column::new("/title", "Title"),
                        Column::new("/key", "Key"),
                        Column::new("/author", "Author"),
                        Column::badge("/state", "State"),
                        Column::new("/open_branches", "Open changes"),
                    ],
                },
                empty: "No dashboard recorded: run `lakehouse dashboards sync`.",
                ..Default::default()
            },
            Panel {
                id: "branches",
                title: "Changes asked for (click one)",
                command: vec!["lakehouse", "dashboards", "branches", "--json"],
                params: vec!["superset-dashboard"],
                view: View::Table {
                    rows: "/branches",
                    columns: vec![
                        Column::new("/branch", "Branch"),
                        Column::new("/author", "Asked by"),
                        Column::badge("/request", "Merge request"),
                        Column::new("/copy", "Copy in Superset"),
                    ],
                },
                empty: "No change asked for on this dashboard.",
            },
            Panel {
                id: "versions",
                title: "Versions",
                command: vec!["lakehouse", "dashboards", "versions", "--json"],
                params: vec!["superset-dashboard"],
                view: View::Table {
                    rows: "/recent",
                    columns: vec![
                        Column::new("/version", "Version"),
                        Column::new("/commit", "Commit"),
                        Column::new("/author", "By"),
                        Column::new("/at", "When"),
                        Column::new("/request", "Asked for"),
                    ],
                },
                empty: "No version: adopt or publish the dashboard first.",
            },
        ],
        actions: vec![
            Action {
                label: "Adopt this dashboard",
                command: vec!["lakehouse", "dashboards", "adopt"],
                binds: vec![("superset-id", "superset-dashboard")],
                ..Default::default()
            },
            Action {
                flags: vec!["preview"],
                ..on_dashboard("Preview a change", "change")
            },
            Action {
                confirm: Some(
                    "A local model turns your words into a change of terms; a change to what a chart \
                     counts is published only if it reconciles with silver. Someone else's dashboard is \
                     changed as a copy.",
                ),
                ..on_dashboard("Ask for the change", "change")
            },
            on_branch("Show the change as a review", "review"),
            on_branch("Request the merge", "request-merge"),
            Action {
                confirm: Some(
                    "Merging accepts the change into the original dashboard. Only its author or a \
                     reviewer may.",
                ),
                ..on_branch("Merge (the dashboard's author or a reviewer)", "merge")
            },
        ],
    }
}

/// EKOS RFC 0288: where each Talend project and Pentaho package stands in the migration workflow.
fn migration_page() -> ConsolePage {
    ConsolePage {
        id: "migration",
        module: "lakehouse",
        title: "Migration",
        description: "Each Talend project and Pentaho package, step by step: scan, assess, translate, \
                      review, verify, evidence. A step that waits for a person says what to do; \
                      answers and sign-offs are `lakehouse migration answer` / `sign-off`.",
        panels: vec![Panel {
            id: "projects",
            title: "Projects",
            command: vec!["lakehouse", "migrate", "status", "--json"],
            view: View::Table {
                rows: "/projects",
                columns: vec![
                    Column::new("/engine", "Engine"),
                    Column::new("/project", "Project"),
                    Column::badge("/state", "State"),
                    Column::new("/step", "Step"),
                    Column::new("/detail", "Detail"),
                ],
            },
            empty: "No Talend project or Pentaho package under the workspace's sources.",
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// EKOS RFC 0230: step 2 — the source-estate documentation, generated and published.
fn docs_page() -> ConsolePage {
    let show = || vec!["lakehouse", "docs", "show", "--json"];
    ConsolePage {
        id: "docs",
        module: "lakehouse",
        title: "Documentation",
        description: "Step 2: the source estate as wiki pages, written from the ledger alone — the data \
                      model by area, one page per table and routine, the schema history, the \
                      findings. No data value reaches a page, and text is taken only from sources \
                      whose licence is known. Choose where the machine-readable twin (_model/) goes \
                      first (EKOS RFC 0297). Generate writes the pages and checks them; Check \
                      compares them with the ledger again; Preview publish shows what \
                      would change in the documentation store set in ekos.toml \
                      ([extensions.lakehouse.docs]); Publish sends them. Sections a person writes \
                      in a page are kept on every regeneration.",
        panels: vec![
            Panel {
                id: "state",
                title: "Documentation",
                command: show(),
                view: View::Fields {
                    fields: vec![
                        Column::badge("/summary/state", "Step 2"),
                        Column::new("/summary/pages", "Pages"),
                        Column::new("/summary/generated_at", "Generated at"),
                        Column::new("/summary/output", "Written to"),
                        Column::new("/summary/target", "Store"),
                        Column::new("/summary/destination", "Destination"),
                        Column::new("/summary/credentials", "Credentials from"),
                        Column::new("/summary/published", "Last publish"),
                        Column::new("/summary/dry_run", "Last preview"),
                        Column::new("/summary/publisher", "Publisher"),
                        Column::new("/summary/twin", "Machine-readable twin"),
                        Column::new("/summary/check", "Last check"),
                    ],
                },
                empty: "",
                ..Default::default()
            },
            Panel {
                id: "home",
                title: "Home page",
                command: show(),
                view: View::Markdown { pointer: "/home" },
                empty: "Nothing generated yet: Generate.",
                ..Default::default()
            },
        ],
        actions: vec![
            Action {
                label: "Generate",
                command: vec!["lakehouse", "docs", "generate"],
                ..Default::default()
            },
            // EKOS RFC 0297: the twin's destination must be chosen before the first generation.
            Action {
                label: "Twin: keep in the repository",
                command: vec!["lakehouse", "docs", "twin"],
                flags: vec!["repo"],
                ..Default::default()
            },
            Action {
                label: "Twin: attach to the wiki",
                command: vec!["lakehouse", "docs", "twin"],
                flags: vec!["wiki"],
                confirm: Some(
                    "Publishing will then also send _model/ — dataset descriptions, rules, lineage \
                     — to the documentation store. On a public wiki anyone can read it.",
                ),
                ..Default::default()
            },
            Action {
                label: "Twin: both",
                command: vec!["lakehouse", "docs", "twin"],
                flags: vec!["both"],
                confirm: Some(
                    "_model/ stays in the repository and publishing also sends it to the \
                     documentation store. On a public wiki anyone can read it.",
                ),
                ..Default::default()
            },
            Action {
                label: "Twin: none",
                command: vec!["lakehouse", "docs", "twin"],
                flags: vec!["none"],
                ..Default::default()
            },
            Action {
                label: "Check",
                command: vec!["lakehouse", "docs", "check"],
                ..Default::default()
            },
            Action {
                label: "Preview publish",
                command: vec!["lakehouse", "docs", "publish"],
                flags: vec!["dry-run"],
                ..Default::default()
            },
            Action {
                label: "Publish",
                command: vec!["lakehouse", "docs", "publish"],
                confirm: Some(
                    "The generated pages are sent to the documentation store shown above and \
                     replace the pages published there before. On a public wiki anyone can read \
                     them.",
                ),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// EKOS RFC 0228: step 7 — each approved requirement's mart from proposal to reconciliation.
fn marts_page() -> ConsolePage {
    let show = || vec!["lakehouse", "marts", "show", "--json"];
    let chain = || vec!["lakehouse", "marts", "graph", "--json"];
    let act = |label: &'static str, verb: &'static str| Action {
        label,
        command: vec!["lakehouse", "marts", verb],
        binds: vec![("mart", "mart")],
        ..Default::default()
    };
    ConsolePage {
        id: "marts",
        module: "lakehouse",
        health: vec![],
        title: "Marts",
        description: "Step 7: each approved requirement becomes a gold mart. Propose drafts the dbt \
                      model on a branch (nothing invented: every part of it comes from the \
                      requirement); Merge is your approval of the generated model; Build runs it \
                      and its tests through Dagster; Reconcile compares each measure's total with \
                      silver's. The SQL is a template that may need tuning: terms marked drafted \
                      were written by a model and need a person to read them.",
        params: vec![PageParam {
            name: "mart",
            label: "Mart",
            source: "marts",
            rows: "/marts",
            key: "/mart",
        }],
        panels: vec![
            Panel {
                id: "marts",
                title: "Marts (click one)",
                command: show(),
                view: View::Table {
                    rows: "/marts",
                    columns: vec![
                        Column::new("/mart", "Mart"),
                        Column::badge("/state", "State"),
                        Column::new("/branch", "Proposal"),
                        Column::new("/last_build", "Last build"),
                        Column::new("/reconciled_at", "Reconciled at"),
                    ],
                },
                empty: "No mart yet: approve a requirement on the Requirements page.",
                ..Default::default()
            },
            Panel {
                id: "dashboards",
                title: "Dashboards on this mart",
                command: vec!["lakehouse", "marts", "dashboards", "--json"],
                params: vec!["mart"],
                view: View::Table {
                    rows: "/dashboards",
                    columns: vec![
                        Column::link("/dashboard", "Dashboard (opens in BI)", "/open"),
                        Column::new("/charts", "Charts reading it"),
                    ],
                },
                empty: "No dashboard reads this mart (as `lakehouse dashboards sync` last read Superset).",
            },
            Panel {
                id: "mart",
                title: "Mart",
                command: show(),
                params: vec!["mart"],
                view: View::Markdown {
                    pointer: "/selected/markdown",
                },
                empty: "",
            },
            Panel {
                id: "sql",
                title: "Requirement and generated SQL",
                command: show(),
                params: vec!["mart"],
                view: View::Code {
                    left: "/selected/description",
                    right: "/selected/sql",
                    left_label: "Approved requirement",
                    right_label: "dbt model (gold)",
                },
                empty: "",
            },
            Panel {
                id: "terms",
                title: "Terms: exact or drafted",
                command: show(),
                params: vec!["mart"],
                view: View::Table {
                    rows: "/selected/terms",
                    columns: vec![
                        Column::new("/section", "Section"),
                        Column::new("/term", "Term"),
                        Column::new("/written", "Written"),
                        Column::badge("/fidelity", "Fidelity"),
                        Column::new("/how", "How"),
                    ],
                },
                empty: "",
            },
            Panel {
                id: "reconciliation",
                title: "Reconciliation with silver",
                command: show(),
                params: vec!["mart"],
                view: View::Table {
                    rows: "/selected/reconciliation",
                    columns: vec![
                        Column::new("/measure", "Measure"),
                        Column::new("/mart_total", "Mart total"),
                        Column::new("/silver_total", "Silver total"),
                        Column::badge("/equal", "Result"),
                    ],
                },
                empty: "Not reconciled yet: Build, then Reconcile.",
            },
            Panel {
                id: "tests",
                title: "Tests",
                command: show(),
                params: vec!["mart"],
                view: View::Table {
                    rows: "/selected/tests",
                    columns: vec![Column::new("/test", "Test"), Column::new("/what", "Checks")],
                },
                empty: "",
            },
            Panel {
                id: "lineage",
                title: "Lineage",
                command: show(),
                params: vec!["mart"],
                view: View::Graph {
                    nodes: "/selected/graph/nodes",
                    edges: "/selected/graph/edges",
                    id: "/id",
                    label: "/label",
                    group: "/group",
                    badge: "/fidelity",
                    from: "/from",
                    to: "/to",
                },
                empty: "",
            },
            // EKOS RFC 0257: the mart's own SQL as a chain of steps, each joined to its term.
            Panel {
                id: "chain",
                title: "Steps (the SQL as a chain; unmapped = produced by no term)",
                command: chain(),
                params: vec!["mart"],
                view: View::Graph {
                    nodes: "/nodes",
                    edges: "/edges",
                    id: "/id",
                    label: "/label",
                    group: "/group",
                    badge: "/badge",
                    from: "/from",
                    to: "/to",
                },
                empty: "",
            },
            Panel {
                id: "steps",
                title: "What each step does",
                command: chain(),
                params: vec!["mart"],
                view: View::Table {
                    rows: "/nodes",
                    columns: vec![
                        Column::new("/index", "Step"),
                        Column::new("/type", "Kind"),
                        Column::new("/summary", "What it does"),
                        Column::new("/term", "Term"),
                        Column::new("/rule", "Resolved by"),
                        Column::badge("/badge", "Fidelity"),
                    ],
                },
                empty: "",
            },
        ],
        actions: vec![
            act("Propose", "propose"),
            Action {
                label: "Merge",
                command: vec!["lakehouse", "marts", "merge"],
                binds: vec![("mart", "mart")],
                inputs: vec![("note", "Note (optional)")],
                confirm: Some(
                    "You approve the generated model as shown, under your name: its proposal is \
                     merged into the pipeline and the next build makes it a table.",
                ),
                ..Default::default()
            },
            act("Build", "build"),
            act("Reconcile", "reconcile"),
            // EKOS RFC 0257 §3.3: counts on the engine, on request (one button, a stated budget).
            act("Count rows per step", "rows"),
            // EKOS RFC 0257 §3.5: an edit on a step — previewed, then made; the gates decide.
            Action {
                label: "Preview an edit",
                command: vec!["lakehouse", "marts", "edit"],
                binds: vec![("mart", "mart")],
                flags: vec!["preview"],
                inputs: edit_inputs(),
                ..Default::default()
            },
            Action {
                label: "Make the edit",
                command: vec!["lakehouse", "marts", "edit"],
                binds: vec![("mart", "mart")],
                flags: vec!["confirm"],
                inputs: edit_inputs(),
                confirm: Some(
                    "You change this mart's requirement under your name, and confirm it if it \
                     changes existing rows or values. The gates still decide: an edit that fails \
                     one is refused and nothing is recorded. The requirement's approval lapses: \
                     approve, propose, merge, build and reconcile it again.",
                ),
            },
            // EKOS RFC 0257 §3.6: the local assistant proposes one edit; nothing is recorded.
            Action {
                label: "Ask the assistant",
                command: vec!["lakehouse", "marts", "suggest"],
                binds: vec![("mart", "mart")],
                inputs: vec![
                    ("step", "Step number"),
                    ("request", "What you want on that step"),
                ],
                ..Default::default()
            },
        ],
    }
}

/// The values a step edit is typed as (RFC 0257 §3.5): the step, and the fields of one edit.
fn edit_inputs() -> Vec<(&'static str, &'static str)> {
    vec![
        ("step", "Step number"),
        ("add-filter", "Add a filter: TABLE.COLUMN <op> value"),
        ("change-filter", "Change this filter (as written)"),
        ("to", "… into"),
        ("drop-filter", "Remove this filter (as written)"),
        ("join-term", "Change the join path of term"),
        ("via", "… via TABLE.FOREIGN_KEY"),
        ("add-dimension", "Add a dimension named"),
        ("drop-dimension", "Remove the dimension"),
        ("add-measure", "Add a measure named"),
        ("drop-measure", "Remove the measure"),
        ("definition", "… defined as"),
    ]
}

/// EKOS RFC 0215: step 4 — mart requirements, drafted from text by the configured model or
/// written as descriptions, resolved by EKOS against the deployed plan, changed and approved.
fn requirements_page() -> ConsolePage {
    let show = || vec!["lakehouse", "requirements", "show", "--json"];
    let edit = |label: &'static str, inputs: Vec<(&'static str, &'static str)>, flags| Action {
        label,
        command: vec!["lakehouse", "requirements", "edit"],
        binds: vec![("mart", "mart")],
        inputs,
        flags,
        ..Default::default()
    };
    ConsolePage {
        id: "requirements",
        module: "lakehouse",
        health: vec![],
        title: "Requirements",
        description: "Step 4: describe a mart in plain words and the configured model drafts its \
                      metadata (grain, dimensions, measures, filters); EKOS then resolves every \
                      term against the approved plan. What does not resolve, or could mean more \
                      than one thing, is a question for you, never for the model: answer it by \
                      changing the term. Drafts can be wrong; nothing is built until every term \
                      resolves and you approve the requirement.",
        params: vec![PageParam {
            name: "mart",
            label: "Mart",
            source: "marts",
            rows: "/marts",
            key: "/mart",
        }],
        panels: vec![
            Panel {
                id: "marts",
                title: "Requirements (click one)",
                command: show(),
                view: View::Table {
                    rows: "/marts",
                    columns: vec![
                        Column::new("/mart", "Mart"),
                        Column::badge("/state", "State"),
                        Column::new("/source", "From"),
                        Column::new("/terms", "Terms"),
                        Column::new("/questions", "Questions"),
                        Column::new("/needs", "Silver tables"),
                        Column::new("/approved_by", "Approved by"),
                        Column::new("/approved_at", "Approved at"),
                    ],
                },
                empty: "No requirement yet: Draft from text.",
                ..Default::default()
            },
            Panel {
                id: "mart",
                title: "Requirement",
                command: show(),
                params: vec!["mart"],
                view: View::Markdown {
                    pointer: "/selected/markdown",
                },
                empty: "",
            },
            Panel {
                id: "terms",
                title: "Terms: what each resolved to",
                command: show(),
                params: vec!["mart"],
                view: View::Table {
                    rows: "/selected/terms",
                    columns: vec![
                        Column::new("/section", "Section"),
                        Column::new("/term", "Term"),
                        Column::new("/written", "Written"),
                        Column::badge("/resolved", "Resolved"),
                        Column::new("/how", "How"),
                        Column::new("/question", "Question"),
                        Column::new("/candidates", "Candidates"),
                    ],
                },
                empty: "",
            },
            Panel {
                id: "needs",
                title: "Silver tables the requirements read",
                command: show(),
                view: View::Table {
                    rows: "/needs_rows",
                    columns: vec![Column::new("/table", "Table")],
                },
                empty: "None yet: a requirement reads tables once every term resolves.",
                ..Default::default()
            },
        ],
        actions: vec![
            Action {
                label: "Draft from text",
                command: vec!["lakehouse", "requirements", "draft"],
                inputs: vec![
                    ("mart", "Mart name (lowercase letters, digits, _)"),
                    ("text", "What should it show? (plain words)"),
                ],
                ..Default::default()
            },
            edit(
                "Change a term",
                vec![("term", "Term"), ("value", "New definition")],
                vec![],
            ),
            edit(
                "Add a dimension",
                vec![("term", "Name"), ("value", "Definition")],
                vec!["dimension"],
            ),
            edit(
                "Add a measure",
                vec![("term", "Name"), ("value", "Definition")],
                vec!["measure"],
            ),
            edit("Remove a term", vec![("drop-term", "Term")], vec![]),
            edit("Add a filter", vec![("filter", "Filter")], vec![]),
            edit(
                "Remove a filter",
                vec![("drop-filter", "Filter, as written")],
                vec![],
            ),
            Action {
                label: "Approve",
                command: vec!["lakehouse", "requirements", "approve"],
                binds: vec![("mart", "mart")],
                inputs: vec![("note", "Note (optional)")],
                confirm: Some(
                    "You approve this requirement as shown, under your name: it is committed to \
                     the pipeline repository as marts/<mart>.md and recorded in the ledger with \
                     its digest. Gold is built only from approved requirements.",
                ),
                ..Default::default()
            },
        ],
    }
}

/// EKOS RFC 0226: step 5 — the proposed extraction plan with its evidence, the operator's changes
/// per table (with a reason) and the approval. Panels read the state directory only.
fn extraction_page() -> ConsolePage {
    let show = || vec!["lakehouse", "extraction", "show", "--json"];
    let change = |label: &'static str, flag: &'static str| Action {
        label,
        command: vec!["lakehouse", "extraction", "change"],
        binds: vec![("table", "table")],
        flags: vec![flag],
        inputs: vec![("reason", "Why (kept with the change)")],
        ..Default::default()
    };
    ConsolePage {
        id: "extraction",
        module: "lakehouse",
        health: vec![],
        title: "Extraction",
        description: "Step 5: how each table lands in bronze, with the evidence for it — the load \
                      mode, how deletes are found, type mappings, masks — and step 3's decisions \
                      applied (scope, PII masks, write-behaviour overrides; only subjects with a \
                      valid sign-off). Pick a table to change it; a change keeps its reason and \
                      who made it. Approve the plan to build it: with require-plan-approval, \
                      Generate builds only the approved plan.",
        params: vec![PageParam {
            name: "table",
            label: "Table",
            source: "tables",
            rows: "/tables",
            key: "/table",
        }],
        panels: vec![
            Panel {
                id: "summary",
                title: "The plan",
                command: show(),
                view: View::Fields {
                    fields: vec![
                        Column::badge("/summary/state", "State"),
                        Column::new("/summary/approved_by", "Approved by"),
                        Column::new("/summary/approved_at", "Approved at"),
                        Column::new("/summary/planned_at", "Planned at"),
                        Column::new("/summary/digest", "Digest"),
                        Column::new(
                            "/summary/incremental_every_run",
                            "Incremental, deletes every run",
                        ),
                        Column::new(
                            "/summary/incremental_audited",
                            "Incremental, deletes audited",
                        ),
                        Column::new("/summary/incremental_other", "Incremental, other"),
                        Column::new("/summary/full", "Full"),
                        Column::new("/summary/refused", "Refused"),
                        Column::new("/summary/excluded", "Out of scope"),
                        Column::new("/summary/masked_columns", "Masked columns"),
                        Column::new("/summary/changes", "Changes"),
                        Column::new("/summary/stale_changes", "Changes not applied"),
                        Column::new(
                            "/summary/writer_warnings_open",
                            "Written outside the code: open",
                        ),
                        Column::new(
                            "/summary/writer_warnings_answered",
                            "Written outside the code: answered",
                        ),
                        Column::new("/summary/notes", "Notes"),
                    ],
                },
                empty: "No plan yet: run Plan (it reads the source).",
                ..Default::default()
            },
            Panel {
                id: "step3",
                title: "Step 3 decisions used",
                command: show(),
                view: View::Table {
                    rows: "/step3",
                    columns: vec![
                        Column::new("/subject", "Subject"),
                        Column::badge("/used", "Used"),
                        Column::new("/why", "Why"),
                    ],
                },
                empty: "No plan yet.",
                ..Default::default()
            },
            Panel {
                id: "tables",
                title: "Tables (click one)",
                command: show(),
                view: View::Table {
                    rows: "/tables",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::badge("/mode", "Mode"),
                        Column::new("/watermark", "Watermark"),
                        Column::new("/deletes", "Deletes checked"),
                        Column::new("/kind", "A found delete is"),
                        Column::new("/purge_policy", "Purged rows"),
                        Column::badge("/contradicts_code", "Would contradict the code"),
                        Column::new("/not_exact", "Columns not exact"),
                        Column::new("/masked", "Masked"),
                        Column::new("/change", "Changed by the operator"),
                        Column::badge("/since_approval", "Since the approval"),
                        Column::badge("/writer_warning", "Written outside the code"),
                    ],
                },
                empty: "No plan yet: run Plan.",
                ..Default::default()
            },
            Panel {
                id: "table",
                title: "Table: evidence and changes",
                command: show(),
                params: vec!["table"],
                view: View::Markdown {
                    pointer: "/selected/markdown",
                },
                empty: "",
            },
            Panel {
                id: "columns",
                title: "Table: columns",
                command: show(),
                params: vec!["table"],
                view: View::Table {
                    rows: "/selected/columns",
                    columns: vec![
                        Column::new("/column", "Column"),
                        Column::new("/source", "Source type"),
                        Column::new("/iceberg", "Iceberg type"),
                        Column::badge("/lossiness", "Lossiness"),
                        Column::new("/rule", "Rule"),
                        Column::badge("/mask", "Mask"),
                    ],
                },
                empty: "",
            },
            Panel {
                id: "warnings",
                title: "Written outside the code (EKOS advises, you decide)",
                command: show(),
                view: View::Table {
                    rows: "/warnings",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::badge("/state", "State"),
                        Column::new("/role", "Role"),
                        Column::new("/operations", "Writes"),
                        Column::new("/window", "Seen"),
                        Column::new("/advice", "Advice"),
                        // The reason is long; it is in the table's evidence (pick the table).
                        Column::new("/cost", "Cost"),
                        Column::new("/answered", "Decision"),
                    ],
                },
                empty: "No incremental table is written outside the code, or nothing was \
                        observed (EKOS's `interaction observe`): without an observation there is \
                        no warning.",
                ..Default::default()
            },
            Panel {
                id: "changes",
                title: "Changes",
                command: show(),
                view: View::Table {
                    rows: "/changes",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::new("/change", "Change"),
                        Column::new("/reason", "Why"),
                        Column::new("/by", "By"),
                        Column::new("/at", "At"),
                        Column::badge("/state", "State"),
                        Column::new("/why_stale", "Not applied because"),
                    ],
                },
                empty: "No changes: the plan is as proposed.",
                ..Default::default()
            },
            Panel {
                id: "refused",
                title: "Refused",
                command: show(),
                view: View::Table {
                    rows: "/refused",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::new("/reasons", "Why"),
                    ],
                },
                empty: "No table is refused.",
                ..Default::default()
            },
            Panel {
                id: "excluded",
                title: "Out of scope (step 3)",
                command: show(),
                view: View::Table {
                    rows: "/excluded",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::new("/reason", "Why"),
                    ],
                },
                empty: "Nothing out of scope, or the scope is not signed off.",
                ..Default::default()
            },
        ],
        actions: vec![
            Action {
                label: "Plan",
                command: vec!["lakehouse", "plan"],
                ..Default::default()
            },
            change("Load in full", "full"),
            change("Load incrementally", "incremental"),
            change("Look for deletes every run", "deletes-every-run"),
            change("Audit deletes", "deletes-audit"),
            change("Keep purged rows", "keep-purged"),
            change("Remove purged rows", "remove-purged"),
            change("Keep the planned mode", "keep"),
            Action {
                label: "Undo changes",
                command: vec!["lakehouse", "extraction", "change"],
                binds: vec![("table", "table")],
                flags: vec!["undo"],
                ..Default::default()
            },
            Action {
                label: "Approve plan",
                command: vec!["lakehouse", "extraction", "approve"],
                inputs: vec![("note", "Note (optional)")],
                confirm: Some(
                    "You approve the plan as shown, every table and change, under your name. \
                     The approval is recorded in the ledger with the plan's digest; with \
                     require-plan-approval, Generate builds only this plan.",
                ),
                ..Default::default()
            },
        ],
    }
}

/// RFC 0207: the Pentaho tab — packages, then one translation's graph, models, steps, a step's
/// original text next to its SQL, questions and the proposal; buttons to scan and translate.
/// No approve or merge: merging the proposal branch is the approval (RFC 0190).
/// EKOS RFC 0268 phase 2: Talend projects and their translation.
fn talend_page() -> ConsolePage {
    let report = || vec!["lakehouse", "talend", "report", "--json"];
    ConsolePage {
        id: "talend",
        module: "lakehouse",
        health: vec![],
        title: "Talend → dbt",
        description: "Talend projects translated into silver and gold dbt models and snapshots (RFC \
                      0268). Pick a project, then a component. Every model says how faithfully it was \
                      carried over (exact, rewritten, gap) and which rule made it; a pattern the \
                      translator recognised (a slowly changing dimension, a rejects table, a keyed \
                      replace) or refused is listed with why. The original configuration comes from \
                      the compiled knowledge, the SQL from the translation. Translating proposes a \
                      branch; merging it is the approval.",
        params: vec![
            PageParam {
                name: "talend-project",
                label: "Project",
                source: "projects",
                rows: "",
                key: "/project",
            },
            PageParam {
                name: "component",
                label: "Component",
                source: "components",
                rows: "/components",
                key: "/id",
            },
        ],
        panels: vec![
            Panel {
                id: "projects",
                title: "Projects",
                command: vec!["lakehouse", "talend", "scan", "--json"],
                view: View::Table {
                    rows: "",
                    columns: vec![
                        Column::new("/project", "Project"),
                        Column::new("/jobs", "Jobs"),
                        Column::new("/joblets", "Joblets"),
                    ],
                },
                empty: "No Talend project: no observed directory holds talend.project.",
                ..Default::default()
            },
            Panel {
                id: "summary",
                title: "Translation",
                command: report(),
                params: vec!["talend-project"],
                view: View::Fields {
                    fields: vec![
                        Column::badge("/state", "State"),
                        Column::new("/summary/models", "Models"),
                        Column::new("/summary/enabled", "Enabled"),
                        Column::new("/summary/snapshots", "Snapshots"),
                        Column::new("/summary/rewritten", "Rewritten"),
                        Column::new("/summary/gap", "Gap"),
                        Column::new("/summary/patterns", "Patterns"),
                        Column::new("/summary/questions", "Questions"),
                        Column::new("/where", "Proposed on"),
                    ],
                },
                empty: "Not translated yet: run Translate.",
            },
            Panel {
                id: "graph",
                title: "Data flow",
                command: report(),
                params: vec!["talend-project"],
                view: View::Graph {
                    nodes: "/graph/nodes",
                    edges: "/graph/edges",
                    id: "/id",
                    label: "/label",
                    group: "/group",
                    badge: "/fidelity",
                    from: "/from",
                    to: "/to",
                },
                empty: "Not translated yet.",
            },
            Panel {
                id: "models",
                title: "Models",
                command: report(),
                params: vec!["talend-project"],
                view: View::Table {
                    rows: "/models",
                    columns: vec![
                        Column::new("/name", "Model"),
                        Column::new("/layer", "Layer"),
                        Column::new("/job", "Job"),
                        Column::new("/rule", "Rule"),
                        Column::new("/materialization", "Materialization"),
                        Column::badge("/fidelity", "Fidelity"),
                        Column::badge("/enabled", "Enabled"),
                        Column::new("/why", "Why disabled"),
                    ],
                },
                empty: "No models.",
            },
            Panel {
                id: "patterns",
                title: "Patterns recognised and refused",
                command: report(),
                params: vec!["talend-project"],
                view: View::Table {
                    rows: "/patterns",
                    columns: vec![
                        Column::new("/job", "Job"),
                        Column::new("/table", "Table"),
                        Column::badge("/rule", "Rule"),
                        Column::new("/model", "Model"),
                        Column::new("/notes/0", "Why"),
                    ],
                },
                empty: "No pattern: every output is its own model.",
            },
            Panel {
                id: "components",
                title: "Components (click one)",
                command: report(),
                params: vec!["talend-project"],
                view: View::Table {
                    rows: "/components",
                    columns: vec![
                        Column::new("/job", "Job"),
                        Column::new("/component", "Component"),
                        Column::new("/component_type", "Type"),
                        Column::badge("/fidelity", "Fidelity"),
                        Column::new("/gap", "Gap"),
                        Column::new("/notes_text", "Notes"),
                    ],
                },
                empty: "No components.",
            },
            Panel {
                id: "component-original",
                title: "Component: original configuration",
                command: vec!["talend", "explain", "--json"],
                params: vec!["talend-project", "component"],
                view: View::Code {
                    left: "/components/0/configuration",
                    right: "/components/0/map",
                    left_label: "Parameters",
                    right_label: "tMap, ELT map or schemas",
                },
                empty: "Not in the compiled knowledge: run the pipeline (build … commit).",
            },
            Panel {
                id: "component-sql",
                title: "Component: translation",
                command: report(),
                params: vec!["talend-project", "component"],
                view: View::Code {
                    left: "/component/notes_text",
                    right: "/component/sql",
                    left_label: "Notes",
                    right_label: "Trino SQL of its models",
                },
                empty: "This component is in no model.",
            },
            Panel {
                id: "verification",
                title: "Verified by execution (the project's own jobs in the sandbox)",
                command: report(),
                params: vec!["talend-project"],
                view: View::Table {
                    rows: "/verification/models",
                    columns: vec![
                        Column::new("/table", "Table"),
                        Column::new("/model", "Model"),
                        Column::badge("/result", "Result"),
                        Column::new("/rows", "Rows"),
                        Column::new("/only_legacy", "Only Talend"),
                        Column::new("/only_dbt", "Only dbt"),
                        Column::new("/columns", "Columns that differ"),
                        Column::new("/mutants", "Mutants"),
                        Column::new("/excluded", "Left out"),
                        Column::new("/reason", "Why not verified"),
                    ],
                },
                empty: "Not verified by execution: no differential run yet (scripts/talend-sandbox/run.sh, then lakehouse talend verify).",
            },
            Panel {
                id: "questions",
                title: "Questions",
                command: report(),
                params: vec!["talend-project"],
                view: View::Table {
                    rows: "/questions",
                    columns: vec![
                        Column::new("/kind", "Kind"),
                        Column::new("/job", "Job"),
                        Column::new("/component", "Component"),
                        Column::new("/question", "Question"),
                    ],
                },
                empty: "No questions.",
            },
            Panel {
                id: "proposal",
                title: "Proposal",
                command: report(),
                params: vec!["talend-project"],
                view: View::Markdown {
                    pointer: "/proposal",
                },
                empty: "Not translated yet.",
            },
        ],
        actions: vec![
            Action {
                label: "Scan projects",
                command: vec!["lakehouse", "talend", "scan"],
                ..Default::default()
            },
            Action {
                label: "Translate",
                command: vec!["lakehouse", "talend", "translate"],
                binds: vec![("talend-project", "talend-project")],
                ..Default::default()
            },
        ],
    }
}

fn pentaho_page() -> ConsolePage {
    let report = || vec!["lakehouse", "pentaho", "report", "--json"];
    ConsolePage {
        id: "pentaho",
        module: "lakehouse",
        health: vec![],
        title: "Pentaho → dbt",
        description: "Kettle packages translated into silver and gold dbt models (RFC 0200). Pick a \
                      package, then a step. Every step says how faithfully it was carried over: \
                      exact, rewritten (a rule a reviewer should read), llm-drafted, or gap (not \
                      translated, and the models that need it are disabled). Translating proposes \
                      a branch; merging it is the approval.",
        params: vec![
            PageParam {
                name: "package",
                label: "Package",
                source: "packages",
                rows: "/packages",
                key: "/package",
            },
            PageParam {
                name: "step",
                label: "Step",
                source: "steps",
                rows: "/steps",
                key: "/id",
            },
        ],
        panels: vec![
            Panel {
                id: "packages",
                title: "Packages",
                command: vec!["lakehouse", "pentaho", "scan", "--json"],
                view: View::Table {
                    rows: "/packages",
                    columns: vec![
                        Column::new("/package", "Package"),
                        Column::new("/transformations", "Transformations"),
                        Column::new("/jobs", "Jobs"),
                        Column::new("/steps", "Steps"),
                        Column::new("/unknown_count", "Unknown step types"),
                        Column::new("/unresolved_links", "Unresolved links"),
                        Column::badge("/translation", "Translation"),
                        Column::new("/translated/gap", "Gaps"),
                    ],
                },
                empty: "No Pentaho package: no observed directory holds a .ktr or .kjb (set \
                        [extensions.lakehouse] pentaho-packages in ekos.toml).",
                ..Default::default()
            },
            Panel {
                id: "summary",
                title: "Translation",
                command: report(),
                params: vec!["package"],
                view: View::Fields {
                    fields: vec![
                        Column::badge("/state", "State"),
                        Column::new("/summary/exact", "Exact"),
                        Column::new("/summary/rewritten", "Rewritten"),
                        Column::new("/summary/llm_drafted", "LLM-drafted"),
                        Column::new("/summary/gap", "Gap"),
                        Column::new("/summary/models", "Models"),
                        Column::new("/summary/enabled", "Enabled"),
                        Column::new("/summary/questions", "Questions"),
                    ],
                },
                empty: "Not translated yet: run Translate.",
            },
            Panel {
                id: "graph",
                title: "Transformations",
                command: report(),
                params: vec!["package"],
                view: View::Graph {
                    nodes: "/graph/nodes",
                    edges: "/graph/edges",
                    id: "/id",
                    label: "/label",
                    group: "/group",
                    badge: "/fidelity",
                    from: "/from",
                    to: "/to",
                },
                empty: "Not translated yet.",
            },
            Panel {
                id: "models",
                title: "Models",
                command: report(),
                params: vec!["package"],
                view: View::Table {
                    rows: "/models",
                    columns: vec![
                        Column::new("/name", "Model"),
                        Column::new("/layer", "Layer"),
                        Column::new("/transformation", "From"),
                        Column::new("/materialization", "Materialization"),
                        Column::badge("/fidelity", "Fidelity"),
                        Column::badge("/enabled", "Enabled"),
                        Column::new("/gaps/0", "Why disabled"),
                    ],
                },
                empty: "No models.",
            },
            Panel {
                id: "steps",
                title: "Steps (click one)",
                command: report(),
                params: vec!["package"],
                view: View::Table {
                    rows: "/steps",
                    columns: vec![
                        Column::new("/transformation", "Transformation"),
                        Column::new("/step", "Step"),
                        Column::new("/step_type", "Type"),
                        Column::new("/layer", "Layer"),
                        Column::badge("/fidelity", "Fidelity"),
                        Column::new("/gap", "Gap"),
                        Column::new("/notes_text", "Notes"),
                    ],
                },
                empty: "No steps.",
            },
            Panel {
                id: "step",
                title: "Step: original ↔ SQL",
                command: report(),
                params: vec!["package", "step"],
                view: View::Code {
                    left: "/step/original",
                    right: "/step/sql",
                    left_label: "Kettle (original)",
                    right_label: "Trino SQL",
                },
                empty: "This step has no text.",
            },
            Panel {
                id: "step-notes",
                title: "Step: fidelity and notes",
                command: report(),
                params: vec!["package", "step"],
                view: View::Fields {
                    fields: vec![
                        Column::badge("/step/fidelity", "Fidelity"),
                        Column::new("/step/gap", "Gap"),
                        Column::new("/step/notes_text", "Notes"),
                        Column::new("/step/models", "Models"),
                        Column::new("/step/line", "Line"),
                    ],
                },
                empty: "",
            },
            Panel {
                id: "questions",
                title: "Questions",
                command: report(),
                params: vec!["package"],
                view: View::Table {
                    rows: "/questions",
                    columns: vec![
                        Column::new("/transformation", "Transformation"),
                        Column::new("/step", "Step"),
                        Column::new("/question", "Question"),
                    ],
                },
                empty: "No questions: every table resolved.",
            },
            Panel {
                id: "proposal",
                title: "Proposal",
                command: report(),
                params: vec!["package"],
                view: View::Markdown {
                    pointer: "/proposal",
                },
                empty: "Not translated yet.",
            },
        ],
        actions: vec![
            Action {
                label: "Scan packages",
                command: vec!["lakehouse", "pentaho", "scan"],
                ..Default::default()
            },
            Action {
                label: "Translate",
                command: vec!["lakehouse", "pentaho", "translate"],
                binds: vec![("package", "package")],
                ..Default::default()
            },
            Action {
                label: "Translate, a model drafting the code steps",
                command: vec!["lakehouse", "pentaho", "translate"],
                binds: vec![("package", "package")],
                flags: vec!["allow-metered"],
                confirm: Some(
                    "A model drafts the JavaScript and Java steps the translator cannot follow (RFC \
                     0205). Through a paid route each call is billed and logged; the tenant must \
                     allow metered calls. Drafts are checked, labelled llm-drafted, and proposed \
                     for review like everything else.",
                ),
                ..Default::default()
            },
        ],
    }
}

fn mode_name(m: &LoadMode) -> (&'static str, Option<String>) {
    match m {
        LoadMode::Full => ("full", None),
        LoadMode::Incremental { watermark, .. } => ("incremental", Some(watermark.clone())),
        LoadMode::Cdc => ("cdc", None),
    }
}

/// `lakehouse tables --json`: the deployed plan (`lakehouse.lock.json`) and where the stack is.
pub fn tables(settings: &Settings, repo: &Path) -> Value {
    let settings_json = json!({
        "trino": settings.trino_url,
        "dagster": settings.dagster_url,
        "polaris": settings.polaris_health_url,
        "storage": settings.s3_url,
        "source": settings.source.as_ref().map(|s| format!(
            "{s}/{}", settings.source_database.as_deref().unwrap_or("?"))),
        "target_catalog": settings.target_catalog,
        "bronze_schedule": settings.bronze_schedule,
        "pipeline": repo.display().to_string(),
    });
    let Ok(plan) = read_lock(repo) else {
        return json!({"generated": false, "tables": [], "refused": [], "settings": settings_json});
    };
    // The deployed plan names the catalog even when the setting is left to its default.
    let mut settings_json = settings_json;
    settings_json["target_catalog"] = json!(plan.settings.target_catalog);
    let tables: Vec<Value> = plan
        .tables
        .iter()
        .map(|t| {
            let (mode, watermark) = mode_name(&t.decision.mode);
            let not_exact: Vec<String> = t
                .columns
                .iter()
                .filter(|c| c.lossiness != Lossiness::Exact)
                .map(|c| format!("{} ({:?})", c.column, c.lossiness))
                .collect();
            json!({
                "table": format!("{}.{}", t.schema, t.table),
                "mode": mode,
                "watermark": watermark,
                "primary_key": t.primary_key,
                "not_exact": not_exact,
                "columns": t.columns.len(),
                "evidence": t.decision.evidence,
            })
        })
        .collect();
    let refused: Vec<Value> = plan
        .refused
        .iter()
        .map(|r| json!({"table": format!("{}.{}", r.schema, r.table), "reasons": r.reasons}))
        .collect();
    json!({"generated": true, "tables": tables, "refused": refused, "settings": settings_json})
}

/// `lakehouse proposals --json`: the branches waiting for a merge (RFC 0194 schema changes,
/// RFC 0195 gold marts), from git alone. A branch already merged into the checked-out branch is
/// not waiting (`--no-merged`): merging is the approval, and git keeps the branch afterwards.
pub fn proposals(repo: &Path) -> Value {
    let mut out = vec![];
    if repo.join(".git").exists() {
        for (prefix, kind) in [
            ("ekos/change/", "schema change"),
            ("ekos/gold/", "gold mart"),
        ] {
            let list = git(
                repo,
                &[
                    "for-each-ref",
                    "--no-merged=HEAD",
                    "--format=%(refname:short)\t%(committerdate:iso-strict)\t%(subject)",
                    &format!("refs/heads/{prefix}"),
                ],
            )
            .unwrap_or_default();
            for line in list.lines() {
                let mut parts = line.splitn(3, '\t');
                let (Some(branch), Some(at), Some(subject)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                let rest = branch.trim_start_matches(prefix);
                let subject_name = rest.rsplit_once('/').map(|(s, _)| s).unwrap_or(rest);
                out.push(json!({
                    "kind": kind,
                    "subject": subject_name,
                    "summary": subject.trim_start_matches("lakehouse: "),
                    "branch": branch,
                    "at": at,
                }));
            }
        }
    }
    json!({"proposals": out})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 0207: both pages pass EKOS's own checker against this binary's real catalogue
    /// (the check `ekos extensions --json` runs before the console serves a page).
    #[test]
    fn every_page_passes_the_console_checker() {
        let ext = ekos::extension::Extensions::new(vec![std::sync::Arc::new(
            crate::LakehouseExtension::new(),
        )]);
        let mut root = ext.extend_cli(ekos::app::cli_command()).unwrap();
        root.build();
        let cat = ekos::commands::catalogue::catalogue_with(&root, &ext.command_classes());
        let out = ekos::commands::extension_pages::describe(&ext, &cat).unwrap();
        let ids: Vec<&str> = out["extensions"][0]["pages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            vec![
                "lakehouse",
                "docs",
                "requirements",
                "marts",
                "capture",
                "flow",
                "trace",
                "dashboard-change",
                "extraction",
                "pentaho",
                "talend",
                "migration"
            ]
        );
    }

    #[test]
    fn panels_only_read_and_name_the_new_commands() {
        let p = &pages()[0];
        for panel in &p.panels {
            assert_eq!(panel.command[0], "lakehouse");
            assert!(panel.command.ends_with(&["--json"]), "{:?}", panel.command);
        }
        let cmds: std::collections::BTreeSet<&str> =
            p.panels.iter().map(|x| x.command[1]).collect();
        assert_eq!(
            cmds,
            ["dashboards", "proposals", "status", "tables"]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn without_a_pipeline_there_is_nothing_but_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings {
            trino_url: Some("http://t:8080".into()),
            ..Default::default()
        };
        let v = tables(&s, dir.path());
        assert_eq!(v["generated"], false);
        assert_eq!(v["tables"], json!([]));
        assert_eq!(v["settings"]["trino"], "http://t:8080");
        assert_eq!(proposals(dir.path()), json!({"proposals": []}));
    }

    #[test]
    fn proposal_branches_are_listed_with_their_subject() {
        let dir = tempfile::tempdir().unwrap();
        let r = dir.path();
        let g = |args: &[&str]| {
            let st = std::process::Command::new("git")
                .current_dir(r)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?}");
        };
        g(&["init", "-q", "-b", "main"]);
        std::fs::write(r.join("a"), "1").unwrap();
        g(&["add", "a"]);
        g(&["commit", "-qm", "lakehouse: generate"]);
        g(&[
            "checkout",
            "-qb",
            "ekos/change/public.category/12e204d0d56e",
        ]);
        std::fs::write(r.join("a"), "2").unwrap();
        g(&[
            "commit",
            "-qam",
            "lakehouse: propose rename in public.category",
        ]);
        g(&["checkout", "-q", "main"]);
        let v = proposals(r);
        let p = &v["proposals"][0];
        assert_eq!(p["kind"], "schema change");
        assert_eq!(p["subject"], "public.category");
        assert_eq!(p["summary"], "propose rename in public.category");
        assert_eq!(p["branch"], "ekos/change/public.category/12e204d0d56e");
        // Merged (the approval): no longer waiting, though git keeps the branch.
        g(&[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "merge",
            "ekos/change/public.category/12e204d0d56e",
        ]);
        assert_eq!(proposals(r), json!({"proposals": []}));
    }
}
