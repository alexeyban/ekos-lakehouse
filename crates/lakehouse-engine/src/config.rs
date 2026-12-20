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
        uri: String,
        warehouse: String,
        /// OAuth2 client credentials; without them the catalog is asked with no sign-in.
        client_id_env: Option<String>,
        client_secret_env: Option<String>,
        scope: Option<String>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
    },
    /// One SQLite file, for a single binary. `warehouse` is a directory or an `s3://` prefix.
    Embedded { path: PathBuf, warehouse: String },
}

/// S3-compatible storage. Nothing is needed for a warehouse in a local directory.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct StorageConfig {
    pub endpoint: Option<String>,
    pub region: Option<String>,
    #[serde(default)]
    pub path_style: bool,
    pub access_key_env: Option<String>,
    pub secret_key_env: Option<String>,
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

/// A secret by the name of its variable. The name is in the error, the value never is.
pub fn secret(var: &str) -> Result<String> {
    match std::env::var(var) {
        Ok(v) if !v.is_empty() => Ok(v),
        _ => bail!("the environment variable {var} is not set"),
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
    pub(crate) fn props(&self) -> Result<HashMap<String, String>> {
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
        Ok(p)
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
}
