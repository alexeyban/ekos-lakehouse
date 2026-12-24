//! `lake.toml`: where the tables are. A secret is named by its environment variable, never written.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct LakeConfig {
    pub catalog: CatalogConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub engine: EngineConfig,
    /// The SQL endpoint (`ekos-lake serve`); the other commands do not read it.
    pub endpoint: Option<EndpointConfig>,
}

/// Who may read what over the PostgreSQL wire protocol (EKOS RFC 0311).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct EndpointConfig {
    #[serde(default = "loopback")]
    pub listen: std::net::SocketAddr,
    /// Arrow Flight SQL beside it, for the same users, when it has an address.
    pub flight_listen: Option<std::net::SocketAddr>,
    /// PEM files. Needed to listen on anything but the loopback address.
    pub tls_cert: Option<PathBuf>,
    pub tls_key: Option<PathBuf>,
    /// How often the list of tables and columns is read again.
    #[serde(default = "five_minutes")]
    pub refresh_secs: u64,
    #[serde(default = "connections")]
    pub max_connections: usize,
    #[serde(default)]
    pub roles: BTreeMap<String, RoleConfig>,
    #[serde(default)]
    pub users: Vec<UserConfig>,
    /// EKOS RFC 0318 §5.1: the policy document (`lakehouse policies compile`): row filters and column masks per
    /// role; labelled columns are masked unless granted. Read at start and with the table list.
    pub policies: Option<PathBuf>,
}

fn loopback() -> std::net::SocketAddr {
    std::net::SocketAddr::from(([127, 0, 0, 1], 5433))
}
fn five_minutes() -> u64 {
    300
}
fn connections() -> usize {
    64
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct RoleConfig {
    /// Schemas by name, or by their beginning: `silver_*`. `*` is every schema, bronze included.
    pub schemas: Vec<String>,
    /// Shared by the role's running queries.
    #[serde(default = "role_memory")]
    pub memory_limit_mb: usize,
    #[serde(default = "five_minutes")]
    pub query_timeout_secs: u64,
    /// Queries at the same time; the next one waits within its own time limit.
    #[serde(default = "role_queries")]
    pub max_queries: usize,
}

fn role_memory() -> usize {
    1024
}
fn role_queries() -> usize {
    4
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct UserConfig {
    pub name: String,
    pub role: String,
    /// The environment variable that holds the password.
    pub password_env: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    deny_unknown_fields,
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "kebab-case"
)]
pub enum CatalogConfig {
    /// Any Iceberg REST catalog: Lakekeeper, Polaris.
    Rest {
        /// This catalog's name, which a table that was moved to it carries (`lakehouse catalog move`).
        name: Option<String>,
        uri: String,
        warehouse: String,
        /// OAuth2 client credentials; without them the catalog is asked with no sign-in.
        client_id_env: Option<String>,
        client_secret_env: Option<String>,
        scope: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
    /// No service: a table of names in one SQLite file (`path`), or in a PostgreSQL database that several
    /// machines reach (`url-env`). `warehouse` is a directory or an `s3://` prefix.
    Embedded {
        name: Option<String>,
        path: Option<PathBuf>,
        /// The environment variable that holds `postgres://user:password@host/database`.
        url_env: Option<String>,
        warehouse: String,
    },
}

impl CatalogConfig {
    pub fn name(&self) -> Option<&str> {
        match self {
            CatalogConfig::Rest { name, .. } | CatalogConfig::Embedded { name, .. } => {
                name.as_deref()
            }
        }
    }
}

/// Where the files are, and how to sign in there: S3 and what speaks it (`s3://`), Azure Data Lake Storage
/// (`abfss://container@account.dfs.core.windows.net/…`) or Google Cloud Storage (`gs://`). The scheme is in the
/// tables' own paths. Without keys it is the machine's own identity: a role, a managed or a workload identity.
/// Nothing is needed for a warehouse in a local directory.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default, rename_all = "kebab-case")]
pub struct StorageConfig {
    pub endpoint: Option<String>,
    pub region: Option<String>,
    pub path_style: bool,
    pub access_key_env: Option<String>,
    pub secret_key_env: Option<String>,
    /// The storage account; its container has a hierarchical namespace.
    pub azure_account: Option<String>,
    pub azure_key_env: Option<String>,
    pub azure_sas_env: Option<String>,
    /// A service principal, with `azure-client-secret-env`.
    pub azure_tenant: Option<String>,
    pub azure_client: Option<String>,
    pub azure_client_secret_env: Option<String>,
    /// The variable that holds a service account's JSON key.
    pub gcs_credentials_env: Option<String>,
    /// Another address for Google's storage: an emulator, asked without signing in.
    pub gcs_emulator: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default, rename_all = "kebab-case")]
pub struct EngineConfig {
    /// Memory for query operators; beyond it they spill to disk.
    pub memory_limit_mb: usize,
    /// Where they spill; the system's temporary directory when unset.
    pub spill_dir: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        EngineConfig {
            memory_limit_mb: 2048,
            spill_dir: None,
        }
    }
}

/// Where a platform mounts secrets as files, one for each variable (EKOS RFC 0232).
const SECRETS_DIR: &str = "EKOS_SECRETS_DIR";

/// A secret by the name of its variable: the environment's, or the file of that name in
/// `EKOS_SECRETS_DIR`. The name is in the error, the value never is.
pub fn secret(var: &str) -> Result<String> {
    if let Ok(v) = std::env::var(var)
        && !v.is_empty()
    {
        return Ok(v);
    }
    if let Some(dir) = std::env::var_os(SECRETS_DIR)
        && let Some(v) = from_dir(Path::new(&dir), var)?
    {
        return Ok(v);
    }
    bail!("the environment variable {var} is not set")
}

fn from_dir(dir: &Path, var: &str) -> Result<Option<String>> {
    // A name, and not a way to another file.
    if !var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Ok(None);
    }
    match std::fs::read_to_string(dir.join(var)) {
        Ok(v) => Ok(Some(v.trim_end_matches(['\n', '\r']).to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("{SECRETS_DIR}/{var}")),
    }
}

impl LakeConfig {
    pub fn read(path: &Path) -> Result<LakeConfig> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("{}", path.display()))
    }
}

impl StorageConfig {
    /// iceberg-rust's property names.
    pub fn props(&self) -> Result<HashMap<String, String>> {
        let mut p = HashMap::new();
        let mut put = |k: &str, v: Option<String>| {
            if let Some(v) = v {
                p.insert(k.to_string(), v);
            }
        };
        put("s3.endpoint", self.endpoint.clone());
        put("s3.region", self.region.clone());
        put(
            "s3.path-style-access",
            self.path_style.then(|| "true".into()),
        );
        put(
            "s3.access-key-id",
            self.access_key_env.as_deref().map(secret).transpose()?,
        );
        put(
            "s3.secret-access-key",
            self.secret_key_env.as_deref().map(secret).transpose()?,
        );
        put("adls.account-name", self.azure_account.clone());
        put(
            "adls.account-key",
            self.azure_key_env.as_deref().map(secret).transpose()?,
        );
        put(
            "adls.sas-token",
            self.azure_sas_env.as_deref().map(secret).transpose()?,
        );
        put("adls.tenant-id", self.azure_tenant.clone());
        put("adls.client-id", self.azure_client.clone());
        put(
            "adls.client-secret",
            self.azure_client_secret_env
                .as_deref()
                .map(secret)
                .transpose()?,
        );
        let key = self.gcs_credentials_env.as_deref().map(secret);
        // The storage layer takes the key in base64, whatever its property is called.
        put(
            "gcs.credentials-json",
            key.transpose()?.map(|k| {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.encode(k)
            }),
        );
        if let Some(at) = &self.gcs_emulator {
            put("gcs.service.host", Some(at.clone()));
            put("gcs.no-auth", Some("true".into()));
        }
        Ok(p)
    }
}

/// The beginning of ekos-cdc's keys for its Iceberg catalog.
pub const CDC_SINK: &str = "ekos.sink.iceberg.catalog.";

impl LakeConfig {
    /// This lake as the sink of ekos-cdc (EKOS RFC 0303): lines of its configuration. Secrets stay names of
    /// variables.
    pub fn cdc_sink(&self) -> Result<Vec<String>> {
        let CatalogConfig::Rest {
            uri,
            warehouse,
            client_id_env,
            client_secret_env,
            scope,
            headers,
            ..
        } = &self.catalog
        else {
            bail!(
                "ekos-cdc writes through an Iceberg REST catalog, and `[catalog] kind` is `embedded`"
            );
        };
        let s = &self.storage;
        if s.azure_account.is_some()
            || s.gcs_credentials_env.is_some()
            || s.gcs_emulator.is_some()
            || warehouse.contains("://") && !warehouse.starts_with("s3")
        {
            bail!("ekos-cdc writes to S3 storage only");
        }
        let var = |v: &String| format!("${{env:{v}}}");
        let mut out = vec![("uri", uri.clone()), ("warehouse", warehouse.clone())];
        match (client_id_env, client_secret_env) {
            (Some(i), Some(k)) => {
                out.push(("credential", format!("{}:{}", var(i), var(k))));
                out.push(("rest.auth.type", "oauth2".into()));
            }
            (None, None) => {}
            _ => bail!("`client-id-env` and `client-secret-env` go together"),
        }
        let mut put = |k, v: Option<String>| out.extend(v.map(|v| (k, v)));
        put("scope", scope.clone());
        put("s3.endpoint", s.endpoint.clone());
        put("s3.region", s.region.clone());
        put("s3.access-key-id", s.access_key_env.as_ref().map(var));
        put("s3.secret-access-key", s.secret_key_env.as_ref().map(var));
        put("s3.path-style-access", s.path_style.then(|| "true".into()));
        let headers = headers
            .iter()
            .map(|(k, v)| format!("{CDC_SINK}header.{k}={v}"));
        Ok(out
            .iter()
            .map(|(k, v)| format!("{CDC_SINK}{k}={v}"))
            .chain(headers)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_catalogs_are_read() {
        let c: LakeConfig = toml::from_str(
            "[catalog]\nkind = \"rest\"\nuri = \"http://x/catalog\"\nwarehouse = \"w\"\n\
             client-id-env = \"A\"\n[catalog.headers]\nPolaris-Realm = \"POLARIS\"\n\
             [storage]\npath-style = true\n[engine]\nmemory-limit-mb = 64\n",
        )
        .unwrap();
        assert!(matches!(c.catalog, CatalogConfig::Rest { ref headers, .. } if headers.len() == 1));
        assert_eq!(c.engine.memory_limit_mb, 64);
        let c: LakeConfig = toml::from_str(
            "[catalog]\nkind = \"embedded\"\npath = \"c.db\"\nwarehouse = \"/tmp/w\"\n",
        )
        .unwrap();
        assert!(matches!(c.catalog, CatalogConfig::Embedded { .. }));
    }

    #[test]
    fn a_secret_may_be_a_file() {
        let d = std::env::temp_dir().join(format!("ekos-secrets-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("KEY"), "a b\n").unwrap();
        assert_eq!(from_dir(&d, "KEY").unwrap().as_deref(), Some("a b"));
        assert_eq!(from_dir(&d, "OTHER").unwrap(), None);
        assert_eq!(from_dir(&d.join("x"), "../KEY").unwrap(), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_unknown_key_is_refused_and_a_secret_is_never_shown() {
        let bad = "[catalog]\nkind = \"embedded\"\npath = \"c\"\nwarehouse = \"w\"\n[storage]\nsecret-key = \"s3cret\"\n";
        assert!(toml::from_str::<LakeConfig>(bad).is_err());
        let s = StorageConfig {
            access_key_env: Some("EKOS_LAKE_TEST_UNSET".into()),
            ..Default::default()
        };
        assert!(
            s.props()
                .unwrap_err()
                .to_string()
                .contains("EKOS_LAKE_TEST_UNSET")
        );
    }

    #[test]
    fn the_cdc_sink_is_this_lake_and_names_its_secrets() {
        let rest = "[catalog]\nkind = \"rest\"\nuri = \"http://x/catalog\"\nwarehouse = \"w\"\n";
        let keys = "[storage]\nendpoint = \"http://s\"\npath-style = true\naccess-key-env = \"A\"\n\
                    secret-key-env = \"B\"\n";
        let c: LakeConfig = toml::from_str(&format!("{rest}{keys}")).unwrap();
        let k = |s: &str| format!("{CDC_SINK}{s}");
        assert_eq!(
            c.cdc_sink().unwrap(),
            [
                k("uri=http://x/catalog"),
                k("warehouse=w"),
                k("s3.endpoint=http://s"),
                k("s3.access-key-id=${env:A}"),
                k("s3.secret-access-key=${env:B}"),
                k("s3.path-style-access=true"),
            ]
        );
        let polaris = "client-id-env = \"I\"\nclient-secret-env = \"K\"\nscope = \"S\"\n[catalog.headers]\nR = \"P\"\n";
        let c: LakeConfig = toml::from_str(&format!("{rest}{polaris}")).unwrap();
        let lines = c.cdc_sink().unwrap();
        for l in [
            "credential=${env:I}:${env:K}",
            "rest.auth.type=oauth2",
            "scope=S",
            "header.R=P",
        ] {
            assert!(lines.contains(&k(l)), "{l} in {lines:?}");
        }
        let embedded = "[catalog]\nkind = \"embedded\"\npath = \"c\"\nwarehouse = \"w\"\n";
        assert!(
            toml::from_str::<LakeConfig>(embedded)
                .unwrap()
                .cdc_sink()
                .is_err()
        );
        let azure = format!("{rest}[storage]\nazure-account = \"a\"\n");
        assert!(
            toml::from_str::<LakeConfig>(&azure)
                .unwrap()
                .cdc_sink()
                .is_err()
        );
    }
}
