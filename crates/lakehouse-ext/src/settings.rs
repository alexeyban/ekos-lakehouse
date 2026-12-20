//! `[extensions.lakehouse]` in `ekos.toml` (RFC 0191 settings table).
//!
//! Endpoints only. Credentials are never written here: a secret is named by the environment
//! variable that holds it, the rule EKOS Migrate already follows (RFC 0157).

use serde::{Deserialize, Serialize};

/// `engine` in `[extensions.lakehouse]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Trino,
    Native,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::Trino => "trino",
            Engine::Native => "native",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct Settings {
    /// EKOS RFC 0308, P4.19: what the lakehouse runs on. `native` is `ekos-lake` for bronze and silver and
    /// DuckDB for the marts: `[extensions.lakehouse.native]` `enabled` and `silver`, and gold's engine, in
    /// one word. Default `trino`. `lakehouse switch` changes a project that is built already.
    pub engine: Option<Engine>,
    /// Trino coordinator, e.g. `http://127.0.0.1:58080`.
    pub trino_url: Option<String>,
    /// Polaris health endpoint (management port), e.g. `http://127.0.0.1:58182/q/health`.
    pub polaris_health_url: Option<String>,
    /// The S3 endpoint the warehouse lives on (SeaweedFS in the sandbox), e.g.
    /// `http://127.0.0.1:58333`.
    pub s3_url: Option<String>,
    /// Dagster webserver, e.g. `http://127.0.0.1:53000`.
    pub dagster_url: Option<String>,
    /// RFC 0216: `postgres` (default) or `oracle`.
    pub source_engine: Option<ekos_lakehouse_bronze::SourceEngine>,
    /// The source PostgreSQL as `host:port`. The doctor only checks it accepts connections.
    pub source: Option<String>,
    /// The source database, the role EKOS reads it as, and the environment variable that holds
    /// that role's password (never the password itself). For `oracle`, `source-database` names
    /// the project's `[[databases]]` entry instead, which holds the connection (RFC 0211): one
    /// definition for EKOS's analysis and the lakehouse.
    pub source_database: Option<String>,
    pub source_user: Option<String>,
    pub source_password_env: Option<String>,
    /// RFC 0199: a file holding the source password (owner-readable only), relative to the
    /// workspace — read when `source-password-env` is unset or not exported, as in a console job
    /// or the orchestrator's container. The installer writes it; ekos.toml holds only the path.
    pub source_password_file: Option<String>,
    /// The Trino catalog the source is read through (RFC 0192 §1 says which settings it needs).
    pub source_catalog: Option<String>,
    /// The Iceberg catalog in Trino that bronze is written to.
    pub target_catalog: Option<String>,
    /// Source schemas to land. Default: `public`.
    pub schemas: Option<Vec<String>>,
    /// Bronze namespace prefix. Default: `bronze_`.
    pub namespace_prefix: Option<String>,
    /// `"schema.table" = "column"` watermarks (RFC 0192 §3).
    pub watermarks: std::collections::BTreeMap<String, String>,
    pub full_refresh_max_rows: Option<i64>,
    /// The pipeline repository `generate` writes and `reconcile` reads the deployed plan from,
    /// relative to the project. Default: `pipeline`.
    pub pipeline_dir: Option<String>,
    /// Cron for the bronze job (default hourly) and for Iceberg maintenance (default 03:00).
    pub bronze_schedule: Option<String>,
    pub maintenance_schedule: Option<String>,
    /// Approved masks, `"schema.table.column" = "null" | "hmac"` (RFC 0193 §2).
    pub pii: std::collections::BTreeMap<String, ekos_lakehouse_silver::MaskMethod>,
    /// Tables that keep SCD2 history in silver (RFC 0193 §4).
    pub history: Vec<String>,
    /// EKOS RFC 0227: keep `Y`/`N` flags as text in silver. Default false: converted to boolean
    /// where a check constraint or the application model says the column is a flag.
    pub flags_as_text: Option<bool>,
    /// A change class's action, overriding RFC 0190's default (`rename = "auto"`), RFC 0194.
    pub policy: ekos_lakehouse_changes::Policy,
    /// Push proposal branches to this git remote and open pull requests with `gh` (RFC 0194).
    pub git_remote: Option<String>,
    /// The local Ollama model that drafts a gold mart's prose terms (RFC 0195). Default `llama3`.
    pub gold_model: Option<String>,
    /// Default `http://127.0.0.1:11434`.
    pub ollama_url: Option<String>,
    /// A table with no successful run for this long is late (RFC 0196). Default 120.
    pub late_after_minutes: Option<i64>,
    /// The environment variable holding the alert webhook's URL (a URL with a token is a secret).
    pub alert_webhook_env: Option<String>,
    /// An OTLP/HTTP endpoint (a collector), e.g. `http://127.0.0.1:54318`.
    pub otlp_endpoint: Option<String>,
    /// Pentaho packages to translate, `name = "path"` relative to the workspace (RFC 0200).
    /// Empty: every observed directory that holds a `.ktr` or `.kjb`.
    pub pentaho_packages: std::collections::BTreeMap<String, String>,
    /// Kettle reads `''` as null; silver models apply `nullif(c, '')` to text (RFC 0202).
    /// Default true; false for a Kettle run with `KETTLE_EMPTY_STRING_DIFFERS_FROM_NULL=Y`.
    pub pentaho_empty_string_is_null: Option<bool>,
    /// EKOS RFC 0280: other lakehouse sources the Talend and Pentaho translators may read, each
    /// bound to connections by name or by engine.
    pub etl_sources: Vec<EtlSource>,
    /// EKOS RFC 0213: `generate`, `sync` and `gold draft` refuse to run until every review
    /// subject of the source model has a valid sign-off. Default false.
    pub require_signoff: Option<bool>,
    /// EKOS RFC 0287: the name on the evidence pack. Default `EKOS`.
    pub evidence_brand: Option<String>,
    /// EKOS RFC 0226: `generate` builds only the extraction plan an operator approved (step 5).
    /// Default false.
    pub require_plan_approval: Option<bool>,
    /// RFC 0225: the column the application sets on every write it makes (iDempiere `UPDATED`).
    /// A table loads incrementally on it where EKOS's write-behaviour facts say the code keeps it.
    pub application_watermark: Option<String>,
    /// Tables smaller than this stay in full even with an application watermark. Default 0.
    pub incremental_min_rows: Option<i64>,
    /// Days between delete audits of tables the code never hard-deletes. Default 7.
    pub delete_audit_days: Option<u32>,
    /// `"schema.table" = "retain" | "propagate"` for tables only purged. Default `retain`.
    pub purge_policy: std::collections::BTreeMap<String, ekos_lakehouse_bronze::PurgePolicy>,
    /// The mass-delete guard (plan D9): more than this percentage of a table's keys, or more
    /// than `mass-delete-rows` keys, vanishing in one check is not applied. Defaults 5 and 10,000.
    pub mass_delete_percent: Option<u32>,
    pub mass_delete_rows: Option<u64>,
    /// EKOS RFC 0230: `[extensions.lakehouse.docs]` — where step 2's documentation is written and
    /// the store it is published to.
    pub docs: crate::docs::DocsSettings,
    /// EKOS RFC 0258: `[extensions.lakehouse.dashboards]` — the Superset dashboards whose health
    /// is evaluated, and whether the health is written onto them.
    pub dashboards: crate::dashboards::DashboardsSettings,
    /// EKOS RFC 0259: `[extensions.lakehouse.gold]` — the engine gold marts are built on.
    pub gold: GoldSettings,
    /// EKOS RFC 0308: `[extensions.lakehouse.native]` — the engine bronze is read and written with, and
    /// where `ekos-lake` and its configuration are.
    pub native: NativeSettings,
    /// EKOS RFC 0303: `[extensions.lakehouse.cdc]` — streaming an Oracle source with ekos-cdc.
    pub cdc: CdcSettings,
    /// For `oracle`: the `[[databases]]` entry `source-database` names, filled in by [`load`].
    #[serde(skip)]
    pub database: Option<ekos_compiler_core::DatabaseConfig>,
    /// The source engines of this build (RFC 0255 §3.3), filled in by [`load_with`]. Never in
    /// `ekos.toml`: `source-engine` names one of them.
    #[serde(skip)]
    pub engines: crate::engines::Engines,
}

/// `[[extensions.lakehouse.etl-sources]]` (EKOS RFC 0280): connections a translated job reads,
/// bound to another lakehouse project's plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct EtlSource {
    /// The Kettle or Talend connection's name. Either this or `engine`.
    pub connection: Option<String>,
    /// Any connection to this engine (`mysql`, `sqlserver`, `oracle`, `postgres`).
    pub engine: Option<String>,
    /// With `engine`: only connections to this database.
    pub database: Option<String>,
    /// The other project's `lakehouse.lock.json` (or its pipeline repository), relative to the
    /// workspace.
    pub lock: String,
}

impl EtlSource {
    /// The binding, its plan read from `lock` under `root`.
    pub fn load(
        &self,
        root: &std::path::Path,
    ) -> anyhow::Result<ekos_lakehouse_etl_dbt::catalog::ExtraSource> {
        use ekos_lakehouse_etl_dbt::catalog::{ConnectionMatch, ExtraSource};
        let mut path = root.join(&self.lock);
        if path.is_dir() {
            path = path.join("lakehouse.lock.json");
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("etl-sources: {}: {e}", path.display()))?;
        let plan: ekos_lakehouse_bronze::plan::Plan = serde_json::from_str(&text)
            .map_err(|e| anyhow::anyhow!("etl-sources: {}: {e}", path.display()))?;
        let matches = match (&self.connection, &self.engine) {
            (Some(c), None) => ConnectionMatch::Name(c.clone()),
            (None, Some(e)) => {
                if !e.eq_ignore_ascii_case(plan.settings.source_engine.as_str()) {
                    anyhow::bail!(
                        "etl-sources: engine `{e}`, but {} is landed from `{}`",
                        path.display(),
                        plan.settings.source_engine
                    );
                }
                ConnectionMatch::Engine {
                    engine: e.to_ascii_lowercase(),
                    database: self.database.clone(),
                }
            }
            _ => anyhow::bail!(
                "etl-sources: give exactly one of `connection` and `engine` (lock `{}`)",
                self.lock
            ),
        };
        Ok(ExtraSource {
            label: self.connection.clone().unwrap_or_else(|| self.lock.clone()),
            matches,
            plan,
        })
    }
}

/// Every configured `etl-sources` entry with its plan, refused when two sources would produce
/// one silver model name.
pub fn etl_sources(
    s: &Settings,
    root: &std::path::Path,
    own: &ekos_lakehouse_bronze::plan::Plan,
) -> anyhow::Result<Vec<ekos_lakehouse_etl_dbt::catalog::ExtraSource>> {
    let extras = s
        .etl_sources
        .iter()
        .map(|e| e.load(root))
        .collect::<anyhow::Result<Vec<_>>>()?;
    let map = ekos_lakehouse_etl_dbt::catalog::SourceMap::with_extras(
        &extras,
        own,
        s.source_database.as_deref(),
    );
    if let Some((model, a, b)) = map.collisions().into_iter().next() {
        anyhow::bail!(
            "etl-sources: `{a}` and `{b}` both land the silver model `{model}`; give one a \
             different namespace or leave the table out"
        );
    }
    Ok(extras)
}

/// `[extensions.lakehouse.cdc]` (EKOS RFC 0303). Names, endpoints and variable names only.
/// Set `user` (and `cdb-service`) to offer the `cdc` load mode: `lakehouse plan` then runs
/// `ekos-cdc preflight` and proposes `cdc` for every keyed table when it passes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct CdcSettings {
    /// `auto` (default): propose `cdc` where the preflight passes; `off`: never.
    pub mode: Option<String>,
    /// The ekos-cdc executable. Default `ekos-cdc` (on `PATH`).
    pub binary: Option<String>,
    /// The capture user: a common user (`C##EKOSCDC`) in a container database.
    pub user: Option<String>,
    /// The variable holding its password. Default `ORACLE_CDC_PASSWORD`. (Not `EKOS_CDC_…`:
    /// ekos-cdc reads those as configuration keys.)
    pub password_env: Option<String>,
    /// The container database's service, where LogMiner runs (`FREE`, `XE`, `ORCLCDB`).
    pub cdb_service: Option<String>,
    /// The pluggable database. Default: the service of the `[[databases]]` connect string.
    /// Empty for a non-CDB database.
    pub pdb: Option<String>,
    /// The Polaris realm header. Default `POLARIS`; empty for another REST catalog.
    pub realm: Option<String>,
    /// How long `reconcile` waits for bronze to reach the source's current SCN. Default 120.
    pub quiesce_timeout_secs: Option<u64>,
    /// EKOS RFC 0304: the signal table, `SCHEMA.TABLE` in the PDB (`ID VARCHAR2(42)`,
    /// `TYPE VARCHAR2(32)`, `DATA VARCHAR2(2048)`; the capture user needs `INSERT` on it). Set,
    /// `lakehouse cdc resnapshot` reads a table again while streaming goes on.
    pub signal_table: Option<String>,
    /// EKOS RFC 0306: a MySQL-engine source's server, `mysql` (default) or `mariadb` — which
    /// Debezium connector's output ekos-cdc writes. ekos-cdc's preflight names a mismatch.
    pub flavor: Option<String>,
}

impl CdcSettings {
    pub fn binary(&self) -> String {
        self.binary.clone().unwrap_or_else(|| "ekos-cdc".into())
    }

    pub fn enabled(&self) -> bool {
        self.user.is_some() && self.mode.as_deref() != Some("off")
    }
}

/// `[extensions.lakehouse.gold]` (EKOS RFC 0259). Endpoints and variable names only.
/// EKOS RFC 0308 §3: `[extensions.lakehouse.native]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct NativeSettings {
    /// Read and write bronze with `ekos-lake` in place of Trino: `plan`, `sync`, `load`, `deletes`,
    /// `reconcile`, `doctor` and the marts' comparison need no Trino then. Default false.
    pub enabled: bool,
    /// Write silver's project in the native dialect, for `ekos-lake build`, and not for dbt-trino.
    /// Default false. Gold is then DuckDB's (`[extensions.lakehouse.gold] engine = "duckdb"`), and
    /// the generated Dagster code calls `lakehouse load` and `build`.
    pub silver: bool,
    /// The `ekos-lake` program. Default: `ekos-lake`, found on `PATH`.
    pub program: Option<String>,
    /// Its configuration, relative to the project. Default `lake.toml`.
    pub config: Option<String>,
    /// The project's directory, which `config` is relative to; filled in by the command.
    #[serde(skip)]
    pub base: std::path::PathBuf,
}

impl NativeSettings {
    pub fn program(&self) -> std::path::PathBuf {
        self.program.as_deref().unwrap_or("ekos-lake").into()
    }

    pub fn config(&self) -> std::path::PathBuf {
        self.base
            .join(self.config.as_deref().unwrap_or("lake.toml"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields, default)]
pub struct GoldSettings {
    /// `trino` (default) or `duckdb`.
    pub engine: Option<ekos_lakehouse_bronze::GoldEngine>,
    /// The published marts file, relative to the pipeline repository. Default
    /// `.lakehouse/marts/marts.duckdb` (never committed). It is built beside itself as
    /// `marts.next.duckdb` and replaced only when the build, its tests and its reconciliation pass.
    pub marts_file: Option<String>,
    /// Polaris' Iceberg REST endpoint. Default `http://127.0.0.1:58181/api/catalog`.
    pub catalog_url: Option<String>,
    /// The Iceberg catalog to attach. Default `lakehouse`.
    pub warehouse: Option<String>,
    /// Default `us-east-1`. The S3 endpoint is `s3-url`.
    pub s3_region: Option<String>,
    /// The environment variables (names, never values) holding the S3 key pair — default
    /// `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` — and the catalog's OAuth2 client — default
    /// `EKOS_LH_POLARIS_CLIENT_ID` / `EKOS_LH_POLARIS_CLIENT_SECRET`.
    pub s3_key_id_env: Option<String>,
    pub s3_secret_env: Option<String>,
    pub client_id_env: Option<String>,
    pub client_secret_env: Option<String>,
    /// The `dbt` executable with dbt-duckdb installed. Default `dbt`.
    pub dbt: Option<String>,
    /// The Python with the `duckdb` module that reads the marts file read-only for the
    /// reconciliation. Default `python3`.
    pub python: Option<String>,
}

impl Settings {
    /// What the project runs on: wholly native, or Trino (which a project with the native bronze alone
    /// still needs for silver).
    pub fn runs_on(&self) -> Engine {
        if self.native.silver {
            Engine::Native
        } else {
            Engine::Trino
        }
    }

    /// `engine` in the settings it stands for. A setting that says otherwise is refused, not overruled.
    fn apply_engine(&mut self) -> anyhow::Result<()> {
        match self.engine {
            None => {}
            Some(Engine::Trino) => anyhow::ensure!(
                !self.native.enabled && !self.native.silver,
                "`engine = \"trino\"` and `[extensions.lakehouse.native]` `enabled` or `silver` say different \
                 things: keep one"
            ),
            Some(Engine::Native) => {
                use ekos_lakehouse_bronze::GoldEngine;
                anyhow::ensure!(
                    self.gold.engine != Some(GoldEngine::Trino),
                    "`engine = \"native\"` builds the marts with DuckDB, and `[extensions.lakehouse.gold]` says \
                     `engine = \"trino\"`: remove that"
                );
                self.gold.engine = Some(GoldEngine::Duckdb);
                self.native.enabled = true;
                self.native.silver = true;
            }
        }
        Ok(())
    }

    /// The read path into bronze: the engine the project loads it with.
    pub fn bronze_reader(&self) -> anyhow::Result<Box<dyn ekos_migrate_validate::EngineReader>> {
        if self.native.enabled {
            let r = ekos_lakehouse_lake_client::NativeReader::start(
                &self.native.program(),
                &self.native.config(),
            )?;
            return Ok(Box::new(r));
        }
        let c = self.trino_connection()?;
        Ok(Box::new(ekos_lakehouse_trino::TrinoReader::new(c)?))
    }

    pub fn silver_settings(&self) -> ekos_lakehouse_silver::SilverSettings {
        ekos_lakehouse_silver::SilverSettings {
            pii: self.pii.clone(),
            history: self.history.clone(),
            flags_as_text: self.flags_as_text.unwrap_or(false),
        }
    }
}

impl Settings {
    pub fn plan_settings(&self) -> ekos_lakehouse_bronze::plan::PlanSettings {
        let d = ekos_lakehouse_bronze::plan::PlanSettings::default();
        ekos_lakehouse_bronze::plan::PlanSettings {
            source_catalog: self.source_catalog.clone().unwrap_or(d.source_catalog),
            target_catalog: self.target_catalog.clone().unwrap_or(d.target_catalog),
            namespace_prefix: self.namespace_prefix.clone().unwrap_or(d.namespace_prefix),
            modes: ekos_lakehouse_bronze::ModeSettings {
                watermarks: self.watermarks.clone(),
                full_refresh_max_rows: self
                    .full_refresh_max_rows
                    .unwrap_or(d.modes.full_refresh_max_rows),
                application_watermark: self.application_watermark.clone(),
                incremental_min_rows: self.incremental_min_rows.unwrap_or(0),
                delete_audit_days: self.delete_audit_days.unwrap_or(d.modes.delete_audit_days),
                purge_policy: self.purge_policy.clone(),
            },
            bronze_schedule: self.bronze_schedule.clone().unwrap_or(d.bronze_schedule),
            maintenance_schedule: self
                .maintenance_schedule
                .clone()
                .unwrap_or(d.maintenance_schedule),
            source_engine: self.engine(),
            gold_engine: self.gold.engine.unwrap_or_default(),
            silver_engine: if self.native.silver {
                ekos_lakehouse_bronze::plan::SilverEngine::Native
            } else {
                Default::default()
            },
            cdc: self.cdc_target(),
        }
    }

    /// EKOS RFC 0303: where ekos-cdc reads and writes, when the source is Oracle and
    /// `[extensions.lakehouse.cdc]` names a capture user and the container database — or, EKOS
    /// RFC 0322, when the source is SQL Server and it names a capture user.
    pub fn cdc_target(&self) -> Option<ekos_lakehouse_bronze::cdc::CdcTarget> {
        let c = &self.cdc;
        if !c.enabled() {
            return None;
        }
        if self.engine() == ekos_lakehouse_bronze::SourceEngine::SQLSERVER {
            return self.sqlserver_cdc_target();
        }
        if self.engine() == ekos_lakehouse_bronze::SourceEngine::POSTGRES {
            return self.postgres_cdc_target();
        }
        if self.engine() == ekos_lakehouse_bronze::SourceEngine::MYSQL {
            return self.mysql_cdc_target();
        }
        if self.engine() != ekos_lakehouse_bronze::SourceEngine::ORACLE {
            return None;
        }
        let db = self.database.as_ref()?;
        let (host, port, service) = ekos_lakehouse_bronze::cdc::easy_connect(&db.connect)?;
        let g = self.duckdb_gold();
        let s3 = self
            .s3_url
            .clone()
            .unwrap_or_else(|| "http://127.0.0.1:58333".into());
        Some(ekos_lakehouse_bronze::cdc::CdcTarget {
            engine: ekos_lakehouse_bronze::SourceEngine::ORACLE,
            database: String::new(),
            trust_server_certificate: false,
            source: db.name.clone(),
            host,
            port,
            cdb_service: c.cdb_service.clone()?,
            pdb: c.pdb.clone().unwrap_or(service),
            user: c.user.clone()?,
            password_env: c
                .password_env
                .clone()
                .unwrap_or_else(|| "ORACLE_CDC_PASSWORD".into()),
            catalog_url: g.catalog_url,
            warehouse: g.warehouse,
            realm: c.realm.clone().unwrap_or_else(|| "POLARIS".into()),
            client_id_env: g.client_id_env,
            client_secret_env: g.client_secret_env,
            s3_endpoint: s3,
            s3_region: g.s3_region,
            s3_key_id_env: g.s3_key_id_env,
            s3_secret_env: g.s3_secret_env,
            signal_table: c.signal_table.clone().unwrap_or_default().to_uppercase(),
            mariadb: false,
        })
    }

    /// EKOS RFC 0307: ekos-cdc's PostgreSQL connector over the lakehouse's own source settings
    /// (`source` host:port, `source-database`); the capture user is `[extensions.lakehouse.cdc]`'s
    /// (it needs `REPLICATION`, which the read-only source role does not have).
    fn postgres_cdc_target(&self) -> Option<ekos_lakehouse_bronze::cdc::CdcTarget> {
        let c = &self.cdc;
        let (host, port) = self.source_host_port().ok()?;
        let database = self.source_database.clone()?;
        let g = self.duckdb_gold();
        Some(ekos_lakehouse_bronze::cdc::CdcTarget {
            engine: ekos_lakehouse_bronze::SourceEngine::POSTGRES,
            source: database.clone(),
            database,
            host,
            port,
            user: c.user.clone()?,
            password_env: c
                .password_env
                .clone()
                .unwrap_or_else(|| "PG_CDC_PASSWORD".into()),
            catalog_url: g.catalog_url,
            warehouse: g.warehouse,
            realm: c.realm.clone().unwrap_or_else(|| "POLARIS".into()),
            client_id_env: g.client_id_env,
            client_secret_env: g.client_secret_env,
            s3_endpoint: self
                .s3_url
                .clone()
                .unwrap_or_else(|| "http://127.0.0.1:58333".into()),
            s3_region: g.s3_region,
            s3_key_id_env: g.s3_key_id_env,
            s3_secret_env: g.s3_secret_env,
            ..Default::default()
        })
    }

    /// EKOS RFC 0306: ekos-cdc's MySQL / MariaDB connector over the `[[databases]]` entry's
    /// `host[:port]` and its owners (the databases read). The capture user is
    /// `[extensions.lakehouse.cdc]`'s: it needs `REPLICATION SLAVE` and `REPLICATION CLIENT`.
    fn mysql_cdc_target(&self) -> Option<ekos_lakehouse_bronze::cdc::CdcTarget> {
        let c = &self.cdc;
        let db = self.database.as_ref()?;
        let conn = ekos_plugin_mysql::MySqlConnection::parse(&db.connect, &db.user, "").ok()?;
        let g = self.duckdb_gold();
        Some(ekos_lakehouse_bronze::cdc::CdcTarget {
            engine: ekos_lakehouse_bronze::SourceEngine::MYSQL,
            database: db.owners.join(","),
            source: db.name.clone(),
            host: conn.host,
            port: conn.port,
            user: c.user.clone()?,
            password_env: c
                .password_env
                .clone()
                .unwrap_or_else(|| "MYSQL_CDC_PASSWORD".into()),
            catalog_url: g.catalog_url,
            warehouse: g.warehouse,
            realm: c.realm.clone().unwrap_or_else(|| "POLARIS".into()),
            client_id_env: g.client_id_env,
            client_secret_env: g.client_secret_env,
            s3_endpoint: self
                .s3_url
                .clone()
                .unwrap_or_else(|| "http://127.0.0.1:58333".into()),
            s3_region: g.s3_region,
            s3_key_id_env: g.s3_key_id_env,
            s3_secret_env: g.s3_secret_env,
            mariadb: c.flavor.as_deref() == Some("mariadb"),
            ..Default::default()
        })
    }

    /// EKOS RFC 0322: ekos-cdc's SQL Server connector over the `[[databases]]` entry's
    /// `host[:port]/database`; no container database, no signal table.
    fn sqlserver_cdc_target(&self) -> Option<ekos_lakehouse_bronze::cdc::CdcTarget> {
        let c = &self.cdc;
        let db = self.database.as_ref()?;
        let conn =
            ekos_plugin_sqlserver::SqlServerConnection::parse(&db.connect, &db.user, "").ok()?;
        let g = self.duckdb_gold();
        Some(ekos_lakehouse_bronze::cdc::CdcTarget {
            engine: ekos_lakehouse_bronze::SourceEngine::SQLSERVER,
            database: conn.database,
            trust_server_certificate: conn.trust_server_certificate,
            source: db.name.clone(),
            host: conn.host,
            port: conn.port,
            cdb_service: String::new(),
            pdb: String::new(),
            user: c.user.clone()?,
            password_env: c
                .password_env
                .clone()
                .unwrap_or_else(|| "SQLSERVER_CDC_PASSWORD".into()),
            catalog_url: g.catalog_url,
            warehouse: g.warehouse,
            realm: c.realm.clone().unwrap_or_else(|| "POLARIS".into()),
            client_id_env: g.client_id_env,
            client_secret_env: g.client_secret_env,
            s3_endpoint: self
                .s3_url
                .clone()
                .unwrap_or_else(|| "http://127.0.0.1:58333".into()),
            s3_region: g.s3_region,
            s3_key_id_env: g.s3_key_id_env,
            s3_secret_env: g.s3_secret_env,
            signal_table: String::new(),
            mariadb: false,
        })
    }

    /// Where dbt-duckdb reads silver (EKOS RFC 0259 L2): the catalog and S3 endpoints, and the
    /// names of the variables holding their credentials.
    pub fn duckdb_gold(&self) -> ekos_lakehouse_gold::duckdb::DuckDbGold {
        let d = ekos_lakehouse_gold::duckdb::DuckDbGold::default();
        let g = &self.gold;
        let (s3_endpoint, s3_use_ssl) = self
            .s3_url
            .as_deref()
            .map(ekos_lakehouse_gold::duckdb::s3_endpoint_of)
            .unwrap_or((d.s3_endpoint, d.s3_use_ssl));
        ekos_lakehouse_gold::duckdb::DuckDbGold {
            catalog_url: g.catalog_url.clone().unwrap_or(d.catalog_url),
            warehouse: g.warehouse.clone().unwrap_or(d.warehouse),
            s3_endpoint,
            s3_use_ssl,
            s3_region: g.s3_region.clone().unwrap_or(d.s3_region),
            s3_key_id_env: g.s3_key_id_env.clone().unwrap_or(d.s3_key_id_env),
            s3_secret_env: g.s3_secret_env.clone().unwrap_or(d.s3_secret_env),
            client_id_env: g.client_id_env.clone().unwrap_or(d.client_id_env),
            client_secret_env: g.client_secret_env.clone().unwrap_or(d.client_secret_env),
        }
    }

    pub fn engine(&self) -> ekos_lakehouse_bronze::SourceEngine {
        self.source_engine.clone().unwrap_or_default()
    }

    /// The schemas to land. Default: `public`; for `oracle`, the database entry's owners.
    pub fn schemas(&self) -> Vec<String> {
        self.schemas
            .clone()
            .unwrap_or_else(|| match &self.database {
                Some(db) => db.owners.clone(),
                None => vec!["public".into()],
            })
    }

    /// Host and port of `source`.
    pub fn source_host_port(&self) -> anyhow::Result<(String, u16)> {
        let s = self
            .source
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("set `source` (host:port) in [extensions.lakehouse]"))?;
        let (h, p) = s
            .rsplit_once(':')
            .ok_or_else(|| anyhow::anyhow!("`source` must be host:port, got {s}"))?;
        Ok((h.to_string(), p.parse()?))
    }

    pub fn trino_connection(&self) -> anyhow::Result<ekos_lakehouse_trino::Connection> {
        Ok(ekos_lakehouse_trino::Connection {
            base_url: self
                .trino_url
                .clone()
                .ok_or_else(|| anyhow::anyhow!("set `trino-url` in [extensions.lakehouse]"))?,
            user: "ekos".into(),
            catalog: None,
            schema: None,
        })
    }
}

/// What a relative `pipeline-dir` is resolved against. The workspace, as before — except for an
/// EKOS home project whose workspace is someone's source tree (no installer marker
/// `.lakehouse/project.json` there): its pipeline goes beside its `ekos.toml` in the home, because
/// a project run must leave the sources untouched (EKOS RFC 0178).
pub fn pipeline_base(cwd: &std::path::Path, config_path: &std::path::Path) -> std::path::PathBuf {
    let config_dir = config_path.parent().unwrap_or(cwd);
    let home_project = !same_dir(config_dir, cwd);
    if home_project && !cwd.join(".lakehouse/project.json").is_file() {
        config_dir.to_path_buf()
    } else {
        cwd.to_path_buf()
    }
}

fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.as_os_str().is_empty()
        || a == b
        || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// The project's settings with the built-in engines; see [`load_with`].
pub fn load(config: &ekos_compiler_core::EkosConfig) -> anyhow::Result<Settings> {
    load_with(config, &crate::engines::Engines::builtin())
}

/// The project's settings; an absent table means nothing is configured yet. `source-engine` must
/// name one of `engines`, and that engine's provider checks the keys it reads and refuses the
/// ones it does not (RFC 0255 §3.3): for Oracle, `source-database` names one of the project's
/// `[[databases]]` entries (RFC 0216 §2.2).
pub fn load_with(
    config: &ekos_compiler_core::EkosConfig,
    engines: &crate::engines::Engines,
) -> anyhow::Result<Settings> {
    let mut s = config
        .extension_settings::<Settings>(crate::NAME)?
        .unwrap_or_default();
    s.engines = engines.clone();
    let provider = engines.get(&s.engine())?.clone();
    provider.check_settings(&mut s, &config.databases)?;
    s.apply_engine()?;
    anyhow::ensure!(
        s.native.enabled || !s.native.silver,
        "`[extensions.lakehouse.native] silver = true` needs `enabled = true` there: silver reads the \
         bronze that ekos-lake loads"
    );
    Ok(s)
}

/// RFC 0216 §2.2: an Oracle source's connection is its `[[databases]]` entry; EKOS RFC 0322: so
/// is a SQL Server source's.
pub(crate) fn resolve_database(
    s: &mut Settings,
    databases: &[ekos_compiler_core::DatabaseConfig],
) -> anyhow::Result<()> {
    let postgres_only = [
        ("source", s.source.is_some()),
        ("source-user", s.source_user.is_some()),
        ("source-password-env", s.source_password_env.is_some()),
        ("source-password-file", s.source_password_file.is_some()),
    ];
    let set: Vec<&str> = postgres_only
        .iter()
        .filter(|(_, on)| *on)
        .map(|(k, _)| *k)
        .collect();
    if !set.is_empty() {
        anyhow::bail!(
            "{} {} PostgreSQL's: {} source's connection is its [[databases]] entry",
            set.join(", "),
            if set.len() == 1 { "is" } else { "are" },
            match s.engine().as_str() {
                "sqlserver" => "a SQL Server",
                "mysql" => "a MySQL",
                _ => "an Oracle",
            }
        );
    }
    let Some(name) = s.source_database.clone() else {
        anyhow::bail!("set `source-database` to the name of a [[databases]] entry");
    };
    let db = databases.iter().find(|d| d.name == name).ok_or_else(|| {
        anyhow::anyhow!(
            "source-database = {name:?} names no [[databases]] entry (have: {})",
            databases
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    // The entry must be of the engine's kind: an Oracle entry read as SQL Server would fail late.
    let want = match s.engine().as_str() {
        "sqlserver" => "sqlserver",
        "mysql" => "mysql",
        _ => "oracle",
    };
    let kind = format!("{:?}", db.kind).to_lowercase();
    if !kind.contains(want) {
        anyhow::bail!(
            "source-database = {name:?} is a [[databases]] entry of kind {kind}, not {want}"
        );
    }
    s.database = Some(db.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORACLE: &str = r#"
[[databases]]
name = "erp"
kind = "oracle"
connect = "db:1521/XEPDB1"
user = "ekos_ro"
password-env = "ERP_PW"
owners = ["ADEMPIERE"]
"#;

    /// Silver in the native dialect over a bronze that Trino loads is nobody's profile.
    #[test]
    fn native_silver_needs_the_native_bronze() {
        let of = |enabled: bool| {
            let c: ekos_compiler_core::EkosConfig = toml::from_str(&format!(
                "[extensions.lakehouse.native]\nsilver = true\nenabled = {enabled}\n"
            ))
            .unwrap();
            load(&c).map(|s| s.native.silver)
        };
        assert!(of(true).unwrap());
        assert!(of(false).unwrap_err().to_string().contains("enabled"));
    }

    #[test]
    fn one_word_for_the_engine() {
        let of = |text: &str| {
            let c: ekos_compiler_core::EkosConfig =
                toml::from_str(&format!("[extensions.lakehouse]\n{text}")).unwrap();
            load(&c)
        };
        let s = of("engine = \"native\"\n").unwrap();
        assert!(s.native.enabled && s.native.silver && s.runs_on() == Engine::Native);
        assert!(!s.plan_settings().gold_engine.is_trino());
        assert!(!s.plan_settings().silver_engine.is_trino());
        let s = of("engine = \"trino\"\n").unwrap();
        assert_eq!((s.runs_on(), s.native.enabled), (Engine::Trino, false));
        for bad in [
            "engine = \"native\"\n[extensions.lakehouse.gold]\nengine = \"trino\"\n",
            "engine = \"trino\"\n[extensions.lakehouse.native]\nenabled = true\n",
            "engine = \"spark\"\n",
        ] {
            assert!(of(bad).is_err(), "{bad}");
        }
    }

    /// A home project's pipeline never lands in its sources (EKOS RFC 0178).
    #[test]
    fn a_home_projects_pipeline_is_kept_out_of_its_sources() {
        let sources = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("ekos.toml");
        assert_eq!(pipeline_base(sources.path(), &config), home.path());
        // A project in its own directory, as before.
        let local = sources.path().join("ekos.toml");
        assert_eq!(pipeline_base(sources.path(), &local), sources.path());
        // The installer's projects: the workspace is the pipeline's own directory.
        std::fs::create_dir_all(sources.path().join(".lakehouse")).unwrap();
        std::fs::write(sources.path().join(".lakehouse/project.json"), "{}").unwrap();
        assert_eq!(pipeline_base(sources.path(), &config), sources.path());
    }

    /// RFC 0216 §2.2: an Oracle source's connection is its [[databases]] entry.
    /// EKOS RFC 0322: a SQL Server source is a `[[databases]]` entry of its kind, and a capture
    /// user offers the `cdc` mode with ekos-cdc's SQL Server connector.
    #[test]
    fn a_sql_server_source_is_a_databases_entry_and_streams() {
        const SQLSERVER: &str = "[[databases]]\nname = \"aw\"\nkind = \"sqlserver\"\n\
            connect = \"db:1433/AdventureWorks2022?trust-server-certificate=true\"\n\
            user = \"ekos_ro\"\npassword-env = \"AW_PW\"\nowners = [\"Sales\"]\n";
        let c: ekos_compiler_core::EkosConfig = toml::from_str(&format!(
            "{SQLSERVER}[extensions.lakehouse]\nsource-engine = \"sqlserver\"\nsource-database = \"aw\"\n\
             [extensions.lakehouse.cdc]\nuser = \"ekoscdc\"\n"
        ))
        .unwrap();
        let s = load(&c).unwrap();
        assert_eq!(s.schemas(), ["Sales"]);
        let t = s.plan_settings().cdc.expect("a capture user offers cdc");
        assert_eq!(t.engine, ekos_lakehouse_bronze::SourceEngine::SQLSERVER);
        assert_eq!((t.host.as_str(), t.port), ("db", 1433));
        assert_eq!(t.database, "AdventureWorks2022");
        assert!(t.trust_server_certificate);
        assert_eq!(t.password_env, "SQLSERVER_CDC_PASSWORD");

        let wrong_kind: ekos_compiler_core::EkosConfig = toml::from_str(&format!(
            "{ORACLE}[extensions.lakehouse]\nsource-engine = \"sqlserver\"\nsource-database = \"erp\"\n"
        ))
        .unwrap();
        let e = load(&wrong_kind).unwrap_err().to_string();
        assert!(e.contains("of kind oracle, not sqlserver"), "{e}");
    }

    #[test]
    fn an_oracle_source_is_a_databases_entry() {
        let c: ekos_compiler_core::EkosConfig = toml::from_str(&format!(
            "{ORACLE}[extensions.lakehouse]\nsource-engine = \"oracle\"\nsource-database = \"erp\"\n"
        ))
        .unwrap();
        let s = load(&c).unwrap();
        assert_eq!(s.database.as_ref().unwrap().connect, "db:1521/XEPDB1");
        assert_eq!(s.schemas(), ["ADEMPIERE"]);
        assert_eq!(
            s.plan_settings().source_engine,
            ekos_lakehouse_bronze::SourceEngine::ORACLE
        );

        let unknown: ekos_compiler_core::EkosConfig = toml::from_str(&format!(
            "{ORACLE}[extensions.lakehouse]\nsource-engine = \"oracle\"\nsource-database = \"crm\"\n"
        ))
        .unwrap();
        let e = load(&unknown).unwrap_err().to_string();
        assert!(
            e.contains("names no [[databases]] entry (have: erp)"),
            "{e}"
        );

        let mixed: ekos_compiler_core::EkosConfig = toml::from_str(&format!(
            "{ORACLE}[extensions.lakehouse]\nsource-engine = \"oracle\"\nsource-database = \"erp\"\n\
             source = \"db:5432\"\nsource-user = \"x\"\n"
        ))
        .unwrap();
        let e = load(&mixed).unwrap_err().to_string();
        assert!(e.starts_with("source, source-user are PostgreSQL's"), "{e}");
    }

    #[test]
    fn reads_its_table_and_refuses_unknown_keys() {
        let c: ekos_compiler_core::EkosConfig = toml::from_str(
            "[extensions.lakehouse]\ntrino-url = \"http://t:8080\"\nsource = \"db:5432\"\n",
        )
        .unwrap();
        let s = load(&c).unwrap();
        assert_eq!(s.trino_url.as_deref(), Some("http://t:8080"));
        assert_eq!(s.source.as_deref(), Some("db:5432"));
        assert_eq!(s.s3_url, None);

        let c: ekos_compiler_core::EkosConfig =
            toml::from_str("[extensions.lakehouse]\npassword = \"x\"\n").unwrap();
        let err = load(&c).unwrap_err().to_string();
        assert!(err.contains("[extensions.lakehouse]"), "{err}");

        let none = load(&ekos_compiler_core::EkosConfig::default()).unwrap();
        assert_eq!(none, Settings::default());
    }

    fn lock(dir: &std::path::Path, name: &str, engine: &str, tables: &[&str]) {
        use ekos_lakehouse_bronze::{SourceColumn, SourceTable, TypeKind};
        let tables: Vec<SourceTable> = tables
            .iter()
            .map(|t| SourceTable {
                schema: "public".into(),
                oid: 0,
                name: t.to_string(),
                primary_key: vec!["id".into()],
                columns: vec![SourceColumn {
                    name: "id".into(),
                    pg_type: "bigint".into(),
                    kind: TypeKind::Base,
                    not_null: true,
                    trino_type: Some("bigint".into()),
                    numeric_used: None,
                    comment: None,
                    enum_labels: vec![],
                    pii_candidate: None,
                    infinite_values: None,
                    attnum: 1,
                    has_default: false,
                }],
                row_estimate: 1,
                update_triggers: vec![],
                foreign_keys: vec![],
                comment: None,
            })
            .collect();
        let mut p = ekos_lakehouse_bronze::plan::plan(&tables, &Default::default());
        p.settings.source_engine = ekos_lakehouse_bronze::SourceEngine::new(engine).unwrap();
        std::fs::create_dir_all(dir.join(name)).unwrap();
        std::fs::write(
            dir.join(name).join("lakehouse.lock.json"),
            serde_json::to_string(&p).unwrap(),
        )
        .unwrap();
    }

    /// EKOS RFC 0280: `[[extensions.lakehouse.etl-sources]]`.
    #[test]
    fn etl_sources_bind_other_lock_files_and_refuse_what_cannot_be_bound() {
        use ekos_lakehouse_etl_dbt::catalog::ConnectionMatch;
        let root = tempfile::tempdir().unwrap();
        lock(root.path(), "marlo", "mysql", &["projects"]);
        lock(root.path(), "crm", "sqlserver", &["orders"]);
        let own = ekos_lakehouse_bronze::plan::plan(&[], &Default::default());
        let s: Settings = toml::from_str(
            r#"
            [[etl-sources]]
            connection = "ORI"
            lock = "marlo"

            [[etl-sources]]
            engine = "sqlserver"
            database = "crm"
            lock = "crm/lakehouse.lock.json"
            "#,
        )
        .unwrap();
        let got = etl_sources(&s, root.path(), &own).unwrap();
        assert_eq!(got[0].matches, ConnectionMatch::Name("ORI".into()));
        assert_eq!(got[0].plan.settings.source_engine.as_str(), "mysql");
        assert_eq!(
            got[1].matches,
            ConnectionMatch::Engine {
                engine: "sqlserver".into(),
                database: Some("crm".into())
            }
        );
        let refused = |toml_text: &str, own: &ekos_lakehouse_bronze::plan::Plan| {
            let s: Settings = toml::from_str(toml_text).unwrap();
            etl_sources(&s, root.path(), own).unwrap_err().to_string()
        };
        assert!(refused("[[etl-sources]]\nlock = \"marlo\"", &own).contains("exactly one"));
        assert!(
            refused(
                "[[etl-sources]]\nconnection = \"A\"\nengine = \"mysql\"\nlock = \"marlo\"",
                &own
            )
            .contains("exactly one")
        );
        assert!(
            refused(
                "[[etl-sources]]\nengine = \"oracle\"\nlock = \"marlo\"",
                &own
            )
            .contains("is landed from `mysql`")
        );
        assert!(
            refused(
                "[[etl-sources]]\nconnection = \"A\"\nlock = \"nowhere\"",
                &own
            )
            .contains("nowhere")
        );
        // The project's own source lands `public.projects` too: one silver model name, refused.
        let mut own_projects = own.clone();
        own_projects.tables = got[0].plan.tables.clone();
        assert!(
            refused(
                "[[etl-sources]]\nconnection = \"ORI\"\nlock = \"marlo\"",
                &own_projects
            )
            .contains("both land the silver model `public__projects`")
        );
    }
}
