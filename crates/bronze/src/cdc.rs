//! EKOS RFC 0303 §7: the `cdc` load mode's configuration for ekos-cdc, rendered from the plan.
//!
//! Only names, endpoints and variable names are in the plan and the generated file — never a
//! secret: ekos-cdc resolves `${env:NAME}` when it reads the file.

use crate::engine::SourceEngine;
use crate::mode::LoadMode;
use crate::plan::Plan;
use serde::{Deserialize, Serialize};

/// Where ekos-cdc reads and writes, recorded in the plan (`lakehouse.lock.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct CdcTarget {
    /// EKOS RFC 0322: the source engine, `oracle`, `sqlserver` or (EKOS RFC 0307) `postgres`.
    /// Absent in a lock written for Oracle, which was the only one.
    #[serde(default = "oracle", skip_serializing_if = "is_oracle")]
    pub engine: SourceEngine,
    /// SQL Server: the database ekos-cdc reads (`database.names`); PostgreSQL: `database.dbname`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub database: String,
    /// SQL Server: accept a self-signed certificate (the `[[databases]]` connect string's
    /// `?trust-server-certificate=true`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trust_server_certificate: bool,
    /// The `[[databases]]` entry's name: the topic prefix and the generated file's name.
    pub source: String,
    pub host: String,
    pub port: u16,
    /// The container database's service (LogMiner runs in the root container).
    pub cdb_service: String,
    /// The pluggable database holding the tables; empty for a non-CDB database.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pdb: String,
    /// The capture user (a common user, `c##…`, in a CDB) and the variable holding its password.
    pub user: String,
    pub password_env: String,
    /// The Iceberg REST catalog, its warehouse and Polaris realm, and the variables holding its
    /// OAuth2 client.
    pub catalog_url: String,
    pub warehouse: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub realm: String,
    pub client_id_env: String,
    pub client_secret_env: String,
    /// The S3 endpoint, region and the variables holding its key pair.
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_key_id_env: String,
    pub s3_secret_env: String,
    /// EKOS RFC 0304: the signal table (`SCHEMA.TABLE` in the PDB) for incremental snapshots.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub signal_table: String,
    /// EKOS RFC 0306: the source is MariaDB (ekos-cdc writes what Debezium's MariaDB connector
    /// writes); MySQL otherwise. `database` lists the databases read, comma-separated.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mariadb: bool,
}

/// EKOS RFC 0306: the replica id ekos-cdc registers with, one per source and stable across runs
/// (a MySQL server refuses two replicas with one id).
pub fn mysql_server_id(source: &str) -> u32 {
    let h = source
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    5400 + h % 10_000
}

fn oracle() -> SourceEngine {
    SourceEngine::ORACLE
}

fn is_oracle(e: &SourceEngine) -> bool {
    *e == SourceEngine::ORACLE
}

/// Types ekos-cdc does not carry in a change: Oracle's LOBs (`lob.enabled` is not supported), the
/// SQL Server types its connector refuses (`UNSUPPORTED`, EKOS RFC 0305) and pgvector's (EKOS RFC
/// 0307). A table holding one stays in a batch mode. Oracle spells types in upper case, SQL Server
/// and PostgreSQL in lower.
const NOT_STREAMED: &[&str] = &[
    // EKOS RFC 0306: MySQL's spatial types and VECTOR, which ekos-cdc leaves out of a change.
    "point",
    "linestring",
    "polygon",
    "multipoint",
    "multilinestring",
    "multipolygon",
    "geometrycollection",
    "vector",
    "CLOB",
    "NCLOB",
    "BLOB",
    "LONG",
    "LONG RAW",
    "BFILE",
    "XMLTYPE",
    "geography",
    "geometry",
    "hierarchyid",
    "sql_variant",
    // EKOS RFC 0307: pgvector's types. ekos-cdc carries them as text; Debezium's vector logical
    // types are not recorded against it yet, so such a table keeps its batch mode.
    "vector",
    "halfvec",
    "sparsevec",
];

/// Why a table cannot be streamed, or `None` when it can.
pub fn not_streamable(t: &crate::plan::TablePlan) -> Option<String> {
    if t.primary_key.is_empty() {
        return Some("no primary key: bronze's current state is found by key".into());
    }
    let lobs: Vec<&str> = t
        .columns
        .iter()
        .filter(|m| NOT_STREAMED.contains(&m.pg_type.split('(').next().unwrap_or("").trim()))
        .map(|m| m.column.as_str())
        .collect();
    (!lobs.is_empty()).then(|| {
        format!(
            "columns {} are of types ekos-cdc does not carry in a change",
            lobs.join(", ")
        )
    })
}

/// `host:port/service` (Easy Connect, optionally `//`-prefixed) → its parts; port 1521 when
/// omitted.
pub fn easy_connect(s: &str) -> Option<(String, u16, String)> {
    let s = s.trim().trim_start_matches("//");
    let (hostport, service) = s.split_once('/')?;
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (hostport.to_string(), 1521),
    };
    let service = service.split(['?', ':']).next()?.to_string();
    (!host.is_empty() && !service.is_empty()).then_some((host, port, service))
}

/// The tables the plan streams, as Debezium's `table.include.list` names them (`SCHEMA.TABLE`).
pub fn tables(plan: &Plan) -> Vec<String> {
    let mut v: Vec<String> = plan
        .tables
        .iter()
        .filter(|t| matches!(t.decision.mode, LoadMode::Cdc))
        .map(|t| format!("{}.{}", t.schema, t.table))
        .collect();
    v.sort();
    v
}

/// `cdc/<source>.properties`: ekos-cdc's configuration for the plan's CDC tables, or `None` when
/// the plan has none. Deterministic: the same plan renders the same bytes. The run adds where
/// its state lives (offsets, schema history, progress) — machine paths never enter the
/// repository.
pub fn properties(plan: &Plan) -> Option<(String, String)> {
    let t = plan.settings.cdc.as_ref()?;
    let list = tables(plan);
    if list.is_empty() {
        return None;
    }
    Some((
        format!("cdc/{}.properties", t.source),
        render(t, &plan.settings.namespace_prefix, &list),
    ))
}

/// A PostgreSQL identifier from a source name: lower case, letters, digits and `_` only (slot names
/// allow no more).
pub fn pg_name(source: &str) -> String {
    source
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// The properties text for `tables` (`SCHEMA.TABLE`).
pub fn render(t: &CdcTarget, namespace_prefix: &str, tables: &[String]) -> String {
    let list = tables;
    let mut lines = vec![
        "# Generated by ekos-lakehouse (EKOS RFC 0303). Do not edit: regenerate.".to_string(),
        "# Run with `lakehouse cdc run`; secrets come from the environment.".to_string(),
        format!("name={}-cdc", t.source),
        format!("topic.prefix={}", t.source),
        format!("database.hostname={}", t.host),
        format!("database.port={}", t.port),
    ];
    if t.engine == SourceEngine::POSTGRES {
        // EKOS RFC 0307: ekos-cdc's PostgreSQL connector on a logical replication slot. One slot
        // and one publication per source, named after it; the publication lists the CDC tables.
        let name = pg_name(&t.source);
        lines.extend([
            "connector.class=io.debezium.connector.postgresql.PostgresConnector".to_string(),
            format!("database.dbname={}", t.database),
            "plugin.name=pgoutput".to_string(),
            format!("slot.name={name}_ekos_cdc"),
            format!("publication.name={name}_ekos_cdc"),
            "publication.autocreate.mode=filtered".to_string(),
        ]);
    } else if t.engine == SourceEngine::MYSQL {
        // EKOS RFC 0306: ekos-cdc's MySQL / MariaDB connector on the binlog. `bigint unsigned` lands
        // as decimal(20,0), so it streams in precise mode.
        lines.extend([
            format!(
                "connector.class=io.debezium.connector.{}",
                if t.mariadb {
                    "mariadb.MariaDbConnector"
                } else {
                    "mysql.MySqlConnector"
                }
            ),
            format!("database.server.id={}", mysql_server_id(&t.source)),
            format!("database.include.list={}", t.database),
            "bigint.unsigned.handling.mode=precise".to_string(),
        ]);
    } else if t.engine == SourceEngine::SQLSERVER {
        // EKOS RFC 0305: ekos-cdc's SQL Server connector, reading the change tables.
        lines.extend([
            "connector.class=io.debezium.connector.sqlserver.SqlServerConnector".to_string(),
            format!("database.names={}", t.database),
        ]);
        if t.trust_server_certificate {
            lines.push("database.trustServerCertificate=true".to_string());
        }
    } else {
        lines.push(format!("database.dbname={}", t.cdb_service));
        if !t.pdb.is_empty() {
            lines.push(format!("database.pdb.name={}", t.pdb));
        }
    }
    lines.extend([
        format!("database.user={}", t.user),
        format!("database.password=${{env:{}}}", t.password_env),
        format!(
            "table.include.list={}",
            list.iter()
                .cloned()
                .chain((!t.signal_table.is_empty()).then(|| t.signal_table.clone()))
                .collect::<Vec<_>>()
                .join(",")
        ),
        "snapshot.mode=initial".to_string(),
    ]);
    if !t.signal_table.is_empty() {
        let db = if t.pdb.is_empty() {
            &t.cdb_service
        } else {
            &t.pdb
        };
        lines.push(format!("signal.data.collection={db}.{}", t.signal_table));
        // The signal table's own rows (requests, watermarks) are not bronze data.
        lines.push(format!("ekos.sink.iceberg.exclude={}", t.signal_table));
    }
    lines.extend([
        "ekos.sink.type=iceberg".to_string(),
        format!("ekos.sink.iceberg.catalog.uri={}", t.catalog_url),
        format!("ekos.sink.iceberg.catalog.warehouse={}", t.warehouse),
        format!(
            "ekos.sink.iceberg.catalog.credential=${{env:{}}}:${{env:{}}}",
            t.client_id_env, t.client_secret_env
        ),
        "ekos.sink.iceberg.catalog.scope=PRINCIPAL_ROLE:ALL".to_string(),
        "ekos.sink.iceberg.catalog.rest.auth.type=oauth2".to_string(),
    ]);
    if !t.realm.is_empty() {
        lines.push(format!(
            "ekos.sink.iceberg.catalog.header.Polaris-Realm={}",
            t.realm
        ));
    }
    lines.extend([
        format!("ekos.sink.iceberg.catalog.s3.endpoint={}", t.s3_endpoint),
        format!("ekos.sink.iceberg.catalog.s3.region={}", t.s3_region),
        format!(
            "ekos.sink.iceberg.catalog.s3.access-key-id=${{env:{}}}",
            t.s3_key_id_env
        ),
        format!(
            "ekos.sink.iceberg.catalog.s3.secret-access-key=${{env:{}}}",
            t.s3_secret_env
        ),
        "ekos.sink.iceberg.catalog.s3.path-style-access=true".to_string(),
        format!("ekos.sink.iceberg.namespace={namespace_prefix}{{schema}}"),
        // The lakehouse owns bronze's tables and columns: `generate` creates them, `sync` adds
        // approved columns; a column bronze does not hold is left out.
        "ekos.sink.iceberg.create.tables=false".to_string(),
        "ekos.sink.iceberg.evolve=ignore".to_string(),
        "offset.flush.interval.ms=10000".to_string(),
    ]);
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_renders_a_slot_and_publication_per_source() {
        let t = CdcTarget {
            engine: SourceEngine::POSTGRES,
            database: "idempiere".into(),
            source: "iDempiere-PG".into(),
            host: "127.0.0.1".into(),
            port: 55440,
            user: "ekos_cdc".into(),
            password_env: "PG_CDC_PASSWORD".into(),
            ..Default::default()
        };
        let text = render(&t, "bronze_", &["adempiere.c_order".into()]);
        for line in [
            "connector.class=io.debezium.connector.postgresql.PostgresConnector",
            "database.dbname=idempiere",
            "plugin.name=pgoutput",
            "slot.name=idempiere_pg_ekos_cdc",
            "publication.name=idempiere_pg_ekos_cdc",
            "publication.autocreate.mode=filtered",
            "table.include.list=adempiere.c_order",
            "database.password=${env:PG_CDC_PASSWORD}",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} in\n{text}");
        }
        assert!(!text.contains("database.names"));
    }

    /// EKOS RFC 0306: MySQL and MariaDB render the binlog connector of their flavour, a stable
    /// replica id, the databases read and precise `bigint unsigned`.
    #[test]
    fn mysql_and_mariadb_render_the_binlog_connector() {
        let mut t = CdcTarget {
            engine: SourceEngine::MYSQL,
            database: "dolibarr".into(),
            source: "dolibarr".into(),
            host: "127.0.0.1".into(),
            port: 3306,
            user: "dolibarr_cdc".into(),
            password_env: "MYSQL_CDC_PASSWORD".into(),
            ..Default::default()
        };
        let text = render(&t, "bronze_", &["dolibarr.llx_societe".into()]);
        for line in [
            "connector.class=io.debezium.connector.mysql.MySqlConnector",
            "database.include.list=dolibarr",
            "bigint.unsigned.handling.mode=precise",
            "table.include.list=dolibarr.llx_societe",
            "database.password=${env:MYSQL_CDC_PASSWORD}",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} in\n{text}");
        }
        let id = format!("database.server.id={}", mysql_server_id("dolibarr"));
        assert!(text.lines().any(|l| l == id));
        t.mariadb = true;
        let text = render(&t, "bronze_", &["dolibarr.llx_societe".into()]);
        assert!(text.contains("connector.class=io.debezium.connector.mariadb.MariaDbConnector"));
    }

    fn sqlserver_target() -> CdcTarget {
        CdcTarget {
            engine: SourceEngine::SQLSERVER,
            database: "AdventureWorks2022".into(),
            trust_server_certificate: true,
            source: "aw".into(),
            host: "db".into(),
            port: 1433,
            user: "ekoscdc".into(),
            password_env: "AW_CDC_PASSWORD".into(),
            catalog_url: "http://c/api/catalog".into(),
            warehouse: "lakehouse".into(),
            ..Default::default()
        }
    }

    /// EKOS RFC 0322: a SQL Server target renders ekos-cdc's SQL Server configuration.
    #[test]
    fn a_sql_server_target_renders_the_sql_server_connector() {
        let text = render(
            &sqlserver_target(),
            "bronze_",
            &["Sales.SalesOrderHeader".into()],
        );
        for line in [
            "connector.class=io.debezium.connector.sqlserver.SqlServerConnector",
            "database.names=AdventureWorks2022",
            "database.trustServerCertificate=true",
            "database.port=1433",
            "table.include.list=Sales.SalesOrderHeader",
            "ekos.sink.iceberg.namespace=bronze_{schema}",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} missing:\n{text}");
        }
        assert!(!text.contains("database.dbname") && !text.contains("pdb"));
        // An Oracle lock is unchanged: no engine field.
        let oracle = serde_json::to_string(&CdcTarget {
            engine: SourceEngine::ORACLE,
            ..Default::default()
        })
        .unwrap();
        assert!(!oracle.contains("engine"), "{oracle}");
        let back: CdcTarget =
            serde_json::from_str(&serde_json::to_string(&sqlserver_target()).unwrap()).unwrap();
        assert_eq!(back.engine, SourceEngine::SQLSERVER);
    }

    #[test]
    fn easy_connect_strings_split() {
        assert_eq!(
            easy_connect("db:1521/XEPDB1"),
            Some(("db".into(), 1521, "XEPDB1".into()))
        );
        assert_eq!(
            easy_connect("//10.0.0.5/FREEPDB1"),
            Some(("10.0.0.5".into(), 1521, "FREEPDB1".into()))
        );
        assert_eq!(easy_connect("nohost"), None);
    }
}
