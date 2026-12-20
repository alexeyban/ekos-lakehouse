//! The catalog behind one trait (EKOS RFC 0309): an Iceberg REST catalog, or one SQL table, in SQLite
//! or PostgreSQL, in the `iceberg_tables` layout that iceberg-rust and PyIceberg use.

use crate::commit::Staged;
use crate::config::{CatalogConfig, LakeConfig, secret};
use anyhow::{Context, Result, anyhow, bail};
use async_trait::async_trait;
use iceberg::io::{FileIO, FileIOBuilder, LocalFsStorageFactory, StorageFactory};
use iceberg::spec::{Schema, TableMetadata, TableMetadataBuilder, UnboundPartitionSpec};
use iceberg::table::Table;
use iceberg::{
    Catalog, CatalogBuilder, ErrorKind, MetadataLocation, NamespaceIdent, TableCreation, TableIdent,
};
use iceberg_catalog_rest::RestCatalogBuilder;
use iceberg_storage_opendal::OpenDalResolvingStorageFactory;
use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

/// What a catalog answered to a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Committed,
    /// The table moved since the change was staged.
    Conflict(String),
    /// No answer, or a server error: the commit may have happened.
    Unknown(String),
}

#[async_trait]
pub trait LakeCatalog: Send + Sync + std::fmt::Debug {
    /// `None` when the catalog has no such table.
    async fn find(&self, id: &TableIdent) -> Result<Option<Table>>;
    /// The namespace is created when it is missing.
    async fn create(
        &self,
        id: &TableIdent,
        schema: Schema,
        partition: Option<UnboundPartitionSpec>,
    ) -> Result<Table>;
    async fn drop_table(&self, id: &TableIdent) -> Result<()>;
    async fn namespaces(&self) -> Result<Vec<String>>;
    async fn tables(&self, namespace: &str) -> Result<Vec<String>>;
    /// Give an existing table, by its metadata file, a name in this catalog.
    async fn register(&self, id: &TableIdent, metadata_location: &str) -> Result<()>;
    /// Take a table's name out of the catalog. Its files stay.
    async fn forget(&self, id: &TableIdent) -> Result<()>;
    async fn commit(&self, base: &Table, change: &Staged) -> Result<Outcome>;

    async fn load(&self, id: &TableIdent) -> Result<Table> {
        self.find(id)
            .await?
            .ok_or_else(|| anyhow!("table {id} does not exist"))
    }
}

/// The property of a table that was moved: the name of the catalog it belongs to. Two catalogs that commit to
/// one table lose each other's snapshots.
pub const OWNER: &str = "ekos.catalog";

/// The catalog of the configuration. A change of a table that belongs to another one is refused.
pub async fn open(c: &LakeConfig) -> Result<Arc<dyn LakeCatalog>> {
    Ok(Arc::new(Owned {
        name: c.catalog.name().map(str::to_string),
        inner: open_any(c).await?,
    }))
}

/// Why a catalog of this name may not write the table.
fn not_ours(t: &Table, name: Option<&str>) -> Option<String> {
    let owner = t.metadata().properties().get(OWNER)?;
    (name != Some(owner)).then(|| {
        format!(
            "{} was moved to the catalog `{owner}` and is not written through {}: use that catalog's lake.toml, \
             where `[catalog]` has `name = \"{owner}\"`",
            t.identifier(),
            name.map_or("one without a name".into(), |n| format!("`{n}`"))
        )
    })
}

#[derive(Debug)]
struct Owned {
    inner: Arc<dyn LakeCatalog>,
    name: Option<String>,
}

#[async_trait]
impl LakeCatalog for Owned {
    async fn find(&self, id: &TableIdent) -> Result<Option<Table>> {
        self.inner.find(id).await
    }
    async fn create(
        &self,
        id: &TableIdent,
        schema: Schema,
        partition: Option<UnboundPartitionSpec>,
    ) -> Result<Table> {
        self.inner.create(id, schema, partition).await
    }
    async fn drop_table(&self, id: &TableIdent) -> Result<()> {
        if let Some(t) = self.inner.find(id).await?
            && let Some(why) = not_ours(&t, self.name.as_deref())
        {
            bail!(why);
        }
        self.inner.drop_table(id).await
    }
    async fn namespaces(&self) -> Result<Vec<String>> {
        self.inner.namespaces().await
    }
    async fn tables(&self, namespace: &str) -> Result<Vec<String>> {
        self.inner.tables(namespace).await
    }
    async fn register(&self, id: &TableIdent, metadata_location: &str) -> Result<()> {
        self.inner.register(id, metadata_location).await
    }
    async fn forget(&self, id: &TableIdent) -> Result<()> {
        self.inner.forget(id).await
    }
    async fn commit(&self, base: &Table, change: &Staged) -> Result<Outcome> {
        if let Some(why) = not_ours(base, self.name.as_deref()) {
            bail!(why);
        }
        self.inner.commit(base, change).await
    }
}

/// [`open`] without the question whose a table is: for moving it.
pub(crate) async fn open_any(c: &LakeConfig) -> Result<Arc<dyn LakeCatalog>> {
    let props = c.storage.props()?;
    Ok(match &c.catalog {
        CatalogConfig::Embedded {
            path,
            url_env,
            warehouse,
            name: _,
        } => {
            let db = match (path, url_env) {
                (Some(p), None) => Db::sqlite(p)?,
                (None, Some(v)) => Db::postgres(&secret(v)?, v)?,
                _ => bail!("[catalog] an embedded catalog has a `path` or a `url-env`"),
            };
            Arc::new(Embedded::open(db, warehouse, props).await?)
        }
        CatalogConfig::Rest {
            name: _,
            uri,
            warehouse,
            client_id_env,
            client_secret_env,
            scope,
            headers,
        } => {
            let credential = match (client_id_env, client_secret_env) {
                (Some(i), Some(s)) => Some((secret(i)?, secret(s)?)),
                (None, None) => None,
                _ => bail!("[catalog] client-id-env and client-secret-env go together"),
            };
            let cfg = RestConfig {
                uri: uri.trim_end_matches('/').to_string(),
                warehouse: warehouse.clone(),
                credential,
                scope: scope.clone(),
                headers: headers.clone().into_iter().collect(),
                storage: props,
            };
            Arc::new(Rest::open(cfg).await?)
        }
    })
}

// ─────────────────────────────── REST ───────────────────────────────

struct RestConfig {
    uri: String,
    warehouse: String,
    credential: Option<(String, String)>,
    scope: Option<String>,
    headers: Vec<(String, String)>,
    storage: HashMap<String, String>,
}

pub struct Rest {
    cfg: RestConfig,
    http: reqwest::Client,
    /// `<uri>/v1/<prefix>`.
    base: String,
    /// The client and its token are made again when the catalog refuses them: a token expires
    /// (Polaris: after an hour) and iceberg-rust does not renew it.
    session: RwLock<(Arc<dyn Catalog>, Option<String>)>,
}

impl std::fmt::Debug for Rest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rest({})", self.base)
    }
}

fn refused(e: &iceberg::Error) -> bool {
    let t = e.to_string();
    t.contains("401 Unauthorized") || t.contains("NotAuthorizedException")
}

/// Whether a catalog's answer says the table (or its namespace) is not there.
fn missing(e: &iceberg::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::TableNotFound | ErrorKind::NamespaceNotFound
    ) || e
        .to_string()
        .contains("Tried to load a table that does not exist")
}

impl Rest {
    async fn open(cfg: RestConfig) -> Result<Rest> {
        let http = reqwest::Client::new();
        let token = sign_in(&http, &cfg).await?;
        let mut r = http
            .get(format!("{}/v1/config", cfg.uri))
            .query(&[("warehouse", &cfg.warehouse)]);
        for (k, v) in &cfg.headers {
            r = r.header(k, v);
        }
        if let Some(t) = &token {
            r = r.bearer_auth(t);
        }
        let conf: serde_json::Value = r
            .send()
            .await
            .with_context(|| format!("the catalog at {}", cfg.uri))?
            .error_for_status()?
            .json()
            .await?;
        let prefix = conf["overrides"]["prefix"]
            .as_str()
            .or(conf["defaults"]["prefix"].as_str());
        let base = match prefix {
            Some(p) => format!("{}/v1/{p}", cfg.uri),
            None => format!("{}/v1", cfg.uri),
        };
        let client = rest_client(&cfg).await?;
        Ok(Rest {
            http,
            base,
            session: RwLock::new((client, token)),
            cfg,
        })
    }

    fn session(&self) -> (Arc<dyn Catalog>, Option<String>) {
        self.session
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn table_url(&self, id: &TableIdent) -> String {
        format!(
            "{}/namespaces/{}/tables/{}",
            self.base,
            segment(&id.namespace().join("\u{1f}")),
            segment(id.name())
        )
    }

    fn signed(&self, mut r: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        for (k, v) in &self.cfg.headers {
            r = r.header(k, v);
        }
        match self.session().1 {
            Some(t) => r.bearer_auth(t),
            None => r,
        }
    }

    async fn renew(&self) -> Result<()> {
        let fresh = (
            rest_client(&self.cfg).await?,
            sign_in(&self.http, &self.cfg).await?,
        );
        *self.session.write().unwrap_or_else(PoisonError::into_inner) = fresh;
        Ok(())
    }
}

/// A catalog call, signing in again once when the token is refused. A macro, because an async closure
/// that borrows its arguments cannot be proven `Send` here.
macro_rules! call {
    ($self:ident, $c:ident => $e:expr) => {{
        let $c = $self.session().0;
        match $e.await {
            Err(e) if refused(&e) => {
                $self.renew().await.context("sign in again")?;
                let $c = $self.session().0;
                $e.await
            }
            r => r,
        }
    }};
}

impl Rest {
    /// Makes the namespace when it is missing.
    async fn namespace(&self, ns: &NamespaceIdent) -> Result<()> {
        if !call!(self, c => c.namespace_exists(ns))? {
            let made = call!(self, c => c.create_namespace(ns, HashMap::new()));
            // Another process may have made it meanwhile.
            if let Err(e) = made
                && !call!(self, c => c.namespace_exists(ns))?
            {
                return Err(e.into());
            }
        }
        Ok(())
    }
}

async fn sign_in(http: &reqwest::Client, c: &RestConfig) -> Result<Option<String>> {
    let Some((id, secret)) = &c.credential else {
        return Ok(None);
    };
    let mut form = vec![("grant_type", "client_credentials")];
    if let Some(s) = &c.scope {
        form.push(("scope", s));
    }
    let mut r = http
        .post(format!("{}/v1/oauth/tokens", c.uri))
        .basic_auth(id, Some(secret))
        .form(&form);
    for (k, v) in &c.headers {
        r = r.header(k, v);
    }
    let t: serde_json::Value = r
        .send()
        .await?
        .error_for_status()
        .context("sign in to the catalog")?
        .json()
        .await?;
    let token = t["access_token"]
        .as_str()
        .context("the catalog returned no access token")?;
    Ok(Some(token.into()))
}

async fn rest_client(c: &RestConfig) -> Result<Arc<dyn Catalog>> {
    let mut p = c.storage.clone();
    p.insert("uri".into(), c.uri.clone());
    p.insert("warehouse".into(), c.warehouse.clone());
    if let Some((id, secret)) = &c.credential {
        p.insert("credential".into(), format!("{id}:{secret}"));
        p.insert("rest.auth.type".into(), "oauth2".into());
    }
    if let Some(s) = &c.scope {
        p.insert("scope".into(), s.clone());
    }
    for (k, v) in &c.headers {
        p.insert(format!("header.{k}"), v.clone());
    }
    let cat = RestCatalogBuilder::default()
        .with_storage_factory(any_storage())
        .load("lakehouse", p)
        .await?;
    Ok(Arc::new(cat))
}

#[async_trait]
impl LakeCatalog for Rest {
    async fn find(&self, id: &TableIdent) -> Result<Option<Table>> {
        match call!(self, c => c.load_table(id)) {
            Ok(t) => Ok(Some(t)),
            Err(e) if missing(&e) => Ok(None),
            Err(e) => Err(e).with_context(|| format!("load {id}")),
        }
    }

    async fn create(
        &self,
        id: &TableIdent,
        schema: Schema,
        partition: Option<UnboundPartitionSpec>,
    ) -> Result<Table> {
        let ns = id.namespace();
        self.namespace(ns).await?;
        call!(self, c => c.create_table(ns, creation(id, schema.clone(), partition.clone(), None)))
            .with_context(|| format!("create {id}"))
    }

    async fn drop_table(&self, id: &TableIdent) -> Result<()> {
        Ok(call!(self, c => c.drop_table(id))?)
    }

    async fn namespaces(&self) -> Result<Vec<String>> {
        let l = call!(self, c => c.list_namespaces(None))?;
        Ok(l.iter().map(|n| n.join(".")).collect())
    }

    async fn tables(&self, namespace: &str) -> Result<Vec<String>> {
        let ns = NamespaceIdent::from_strs(namespace.split('.'))?;
        let l = call!(self, c => c.list_tables(&ns))?;
        Ok(l.into_iter().map(|t| t.name().to_string()).collect())
    }

    async fn register(&self, id: &TableIdent, metadata_location: &str) -> Result<()> {
        self.namespace(id.namespace()).await?;
        call!(self, c => c.register_table(id, metadata_location.into()))?;
        Ok(())
    }

    async fn forget(&self, id: &TableIdent) -> Result<()> {
        // Said outright: what a catalog does with the files otherwise is its own choice.
        let url = format!("{}?purgeRequested=false", self.table_url(id));
        for attempt in 0..2 {
            let r = self.signed(self.http.delete(&url)).send().await?;
            match r.status().as_u16() {
                200..=299 => return Ok(()),
                401 if attempt == 0 => self.renew().await?,
                s => bail!(
                    "the catalog keeps {id}: HTTP {s}: {}",
                    r.text().await.unwrap_or_default()
                ),
            }
        }
        bail!("the catalog keeps {id}: not signed in")
    }

    async fn commit(&self, base: &Table, change: &Staged) -> Result<Outcome> {
        let id = base.identifier();
        let url = self.table_url(id);
        let body = serde_json::json!({
            "identifier": id, "requirements": change.requirements, "updates": change.updates
        });
        for attempt in 0..2 {
            let r = self.signed(self.http.post(&url).json(&body));
            let r = match r.send().await {
                Ok(r) => r,
                Err(e) => return Ok(Outcome::Unknown(e.to_string())),
            };
            let status = r.status().as_u16();
            let text = r.text().await.unwrap_or_default();
            match status {
                200..=299 => return Ok(Outcome::Committed),
                401 if attempt == 0 => self.renew().await?,
                409 => return Ok(Outcome::Conflict(text)),
                500..=599 => return Ok(Outcome::Unknown(format!("HTTP {status}: {text}"))),
                _ => bail!("the catalog refused the commit to {id}: HTTP {status}: {text}"),
            }
        }
        bail!("the catalog refused the commit to {id}: not signed in")
    }
}

/// One URL path segment, percent-encoded (a namespace's levels are joined by U+001F).
fn segment(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b => format!("%{b:02X}"),
        })
        .collect()
}

fn creation(
    id: &TableIdent,
    schema: Schema,
    partition: Option<UnboundPartitionSpec>,
    location: Option<String>,
) -> TableCreation {
    TableCreation {
        name: id.name().to_string(),
        location,
        schema,
        // Java's parser wants a spec's id, which iceberg-rust leaves out when it is unset: Polaris
        // then answers a bare 400 (RFC 0309 §2).
        partition_spec: partition.map(|p| p.with_spec_id(0)),
        sort_order: None,
        properties: HashMap::from([("write.format.default".into(), "parquet".into())]),
        format_version: iceberg::spec::FormatVersion::V2,
    }
}

// ───────────────────────────── embedded ─────────────────────────────

/// The catalog in one SQL table: a row per table, and a commit is a compare-and-swap on the name of the
/// table's metadata file.
pub struct Embedded {
    db: Db,
    io: FileIO,
    warehouse: String,
}

/// Where that SQL table is. Statements are the same for both; parameters are `?1`, `?2`, ….
enum Db {
    Sqlite(Mutex<rusqlite::Connection>),
    /// Connected at the first use, and again when the server closed the connection.
    Postgres {
        config: Box<tokio_postgres::Config>,
        client: tokio::sync::Mutex<Option<Arc<tokio_postgres::Client>>>,
    },
}

const TABLE: &str = "CREATE TABLE IF NOT EXISTS iceberg_tables (
    catalog_name VARCHAR(255) NOT NULL, table_namespace VARCHAR(255) NOT NULL,
    table_name VARCHAR(255) NOT NULL, metadata_location VARCHAR(1000),
    previous_metadata_location VARCHAR(1000), iceberg_type VARCHAR(5),
    PRIMARY KEY (catalog_name, table_namespace, table_name))";

impl Db {
    fn sqlite(path: &Path) -> Result<Db> {
        let db = rusqlite::Connection::open(path).with_context(|| format!("{}", path.display()))?;
        db.busy_timeout(std::time::Duration::from_secs(10))?;
        Ok(Db::Sqlite(Mutex::new(db)))
    }

    fn postgres(url: &str, var: &str) -> Result<Db> {
        // The parser's own error may quote the URL, and the password in it.
        let config = tokio_postgres::Config::from_str(url)
            .map_err(|_| anyhow!("{var} is not postgres://user:password@host/database"))?;
        Ok(Db::Postgres {
            config: Box::new(config),
            client: Default::default(),
        })
    }

    async fn client(
        config: &tokio_postgres::Config,
        kept: &tokio::sync::Mutex<Option<Arc<tokio_postgres::Client>>>,
    ) -> Result<Arc<tokio_postgres::Client>> {
        let mut kept = kept.lock().await;
        if let Some(c) = kept.as_ref().filter(|c| !c.is_closed()) {
            return Ok(c.clone());
        }
        let (c, connection) = config
            .connect(tokio_postgres::NoTls)
            .await
            .context("connect to the catalog's database")?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::warn!("the catalog's database: {e}");
            }
        });
        let c = Arc::new(c);
        *kept = Some(c.clone());
        Ok(c)
    }

    /// Runs a statement; returns how many rows it changed.
    async fn run(&self, sql: &str, args: &[&str]) -> Result<u64> {
        match self {
            Db::Sqlite(db) => {
                let db = db.lock().unwrap_or_else(PoisonError::into_inner);
                Ok(db.execute(sql, rusqlite::params_from_iter(args))? as u64)
            }
            Db::Postgres { config, client } => {
                let args: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
                    args.iter().map(|a| a as _).collect();
                let c = Self::client(config, client).await?;
                Ok(c.execute(&sql.replace('?', "$"), &args).await?)
            }
        }
    }

    /// A query's first column.
    async fn texts(&self, sql: &str, args: &[&str]) -> Result<Vec<String>> {
        match self {
            Db::Sqlite(db) => {
                let db = db.lock().unwrap_or_else(PoisonError::into_inner);
                let mut q = db.prepare(sql)?;
                let rows = q.query_map(rusqlite::params_from_iter(args), |r| r.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            }
            Db::Postgres { config, client } => {
                let args: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> =
                    args.iter().map(|a| a as _).collect();
                let c = Self::client(config, client).await?;
                let rows = c.query(&sql.replace('?', "$"), &args).await?;
                Ok(rows
                    .iter()
                    .map(|r| r.try_get(0))
                    .collect::<Result<_, _>>()?)
            }
        }
    }

    async fn prepare(&self) -> Result<()> {
        if let Err(e) = self.run(TABLE, &[]).await {
            // Two processes made it at the same moment, which PostgreSQL answers with an error to one.
            self.run(TABLE, &[]).await.map_err(|_| e)?;
        }
        Ok(())
    }
}

impl std::fmt::Debug for Embedded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Embedded({})", self.warehouse)
    }
}

const NAME: &str = "lakehouse";

/// Storage by the scheme of each path: a catalog may hold tables in more than one.
fn any_storage() -> Arc<dyn StorageFactory> {
    Arc::new(OpenDalResolvingStorageFactory::new())
}

impl Embedded {
    /// In one SQLite file.
    pub async fn sqlite(
        path: &Path,
        warehouse: &str,
        props: HashMap<String, String>,
    ) -> Result<Embedded> {
        Embedded::open(Db::sqlite(path)?, warehouse, props).await
    }

    async fn open(db: Db, warehouse: &str, props: HashMap<String, String>) -> Result<Embedded> {
        let warehouse = warehouse.trim_end_matches('/');
        let (warehouse, factory): (String, Arc<dyn StorageFactory>) =
            if ["s3://", "gs://", "abfss://"]
                .iter()
                .any(|s| warehouse.starts_with(s))
            {
                (warehouse.into(), any_storage())
            } else if warehouse.contains("://") && !warehouse.starts_with("file://") {
                bail!("a warehouse is a directory, or at s3://, gs:// or abfss://, not {warehouse}")
            } else {
                let dir = Path::new(warehouse.trim_start_matches("file://"));
                std::fs::create_dir_all(dir).with_context(|| format!("{}", dir.display()))?;
                let dir = std::path::absolute(dir)?;
                (
                    format!("file://{}", dir.display()),
                    Arc::new(LocalFsStorageFactory),
                )
            };
        db.prepare().await?;
        Ok(Embedded {
            db,
            io: FileIOBuilder::new(factory).with_props(props).build(),
            warehouse,
        })
    }

    async fn at(&self, id: &TableIdent, location: &str) -> Result<Table> {
        Ok(Table::builder()
            .file_io(self.io.clone())
            .identifier(id.clone())
            .metadata(TableMetadata::read_from(&self.io, location).await?)
            .metadata_location(location)
            .runtime(iceberg::Runtime::try_current()?)
            .build()?)
    }
}

#[async_trait]
impl LakeCatalog for Embedded {
    async fn find(&self, id: &TableIdent) -> Result<Option<Table>> {
        let l = self
            .db
            .texts(
                "SELECT metadata_location FROM iceberg_tables
             WHERE catalog_name = ?1 AND table_namespace = ?2 AND table_name = ?3",
                &[NAME, &id.namespace().join("."), id.name()],
            )
            .await?;
        match l.first() {
            Some(l) => Ok(Some(self.at(id, l).await?)),
            None => Ok(None),
        }
    }

    async fn create(
        &self,
        id: &TableIdent,
        schema: Schema,
        partition: Option<UnboundPartitionSpec>,
    ) -> Result<Table> {
        // A location of its own each time: a table dropped and made again shares no file with the
        // old one.
        let location = format!(
            "{}/{}/{}-{}",
            self.warehouse,
            id.namespace().join("/"),
            id.name(),
            uuid::Uuid::new_v4().simple()
        );
        let c = creation(id, schema, partition, Some(location));
        let meta = TableMetadataBuilder::from_table_creation(c)?
            .build()?
            .metadata;
        let at = MetadataLocation::try_new_with_metadata(&meta)?;
        meta.write_to(&self.io, &at).await?;
        self.register(id, &at.to_string()).await?;
        self.load(id).await
    }

    async fn drop_table(&self, id: &TableIdent) -> Result<()> {
        let name = [NAME, &id.namespace().join("."), id.name()];
        self.db
            .run(
                "DELETE FROM iceberg_tables
                 WHERE catalog_name = ?1 AND table_namespace = ?2 AND table_name = ?3",
                &name,
            )
            .await?;
        Ok(())
    }

    async fn forget(&self, id: &TableIdent) -> Result<()> {
        self.drop_table(id).await
    }

    async fn namespaces(&self) -> Result<Vec<String>> {
        self.db.texts(
            "SELECT DISTINCT table_namespace FROM iceberg_tables WHERE catalog_name = ?1 ORDER BY 1",
            &[NAME],
        )
        .await
    }

    async fn tables(&self, namespace: &str) -> Result<Vec<String>> {
        self.db
            .texts(
                "SELECT table_name FROM iceberg_tables
             WHERE catalog_name = ?1 AND table_namespace = ?2 ORDER BY 1",
                &[NAME, namespace],
            )
            .await
    }

    async fn register(&self, id: &TableIdent, metadata_location: &str) -> Result<()> {
        let n = self.db.run(
            "INSERT INTO iceberg_tables VALUES (?1, ?2, ?3, ?4, NULL, 'TABLE') ON CONFLICT DO NOTHING",
            &[
                NAME,
                &id.namespace().join("."),
                id.name(),
                metadata_location,
            ],
        )
        .await?;
        if n == 0 {
            bail!("table {id} already exists");
        }
        Ok(())
    }

    async fn commit(&self, base: &Table, change: &Staged) -> Result<Outcome> {
        for r in &change.requirements {
            if let Err(e) = r.check(Some(base.metadata())) {
                return Ok(Outcome::Conflict(e.to_string()));
            }
        }
        let old = base.metadata_location_result()?.to_string();
        let mut b = base.metadata().clone().into_builder(Some(old.clone()));
        for u in &change.updates {
            b = u.clone().apply(b)?;
        }
        let new = b.build()?.metadata;
        let at = MetadataLocation::from_str(&old)?
            .with_next_version()
            .try_with_new_metadata(&new)?;
        new.write_to(&self.io, &at).await?;
        let id = base.identifier();
        let n = self
            .db
            .run(
                "UPDATE iceberg_tables SET metadata_location = ?1, previous_metadata_location = ?2
             WHERE catalog_name = ?3 AND table_namespace = ?4 AND table_name = ?5
               AND metadata_location = ?2",
                &[
                    &at.to_string(),
                    &old,
                    NAME,
                    &id.namespace().join("."),
                    id.name(),
                ],
            )
            .await?;
        if n == 1 {
            return Ok(Outcome::Committed);
        }
        self.io.delete(at.to_string()).await?;
        Ok(Outcome::Conflict(format!("{id} moved since it was read")))
    }
}

#[cfg(test)]
mod tests {
    use super::segment;

    #[test]
    fn a_path_segment_cannot_leave_its_place() {
        assert_eq!(segment("a\u{1f}b"), "a%1Fb");
        assert_eq!(segment("../x?y"), "..%2Fx%3Fy");
    }
}
