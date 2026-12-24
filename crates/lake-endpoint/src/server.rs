//! The listening side: what must hold before it starts, and one task for each client.

use crate::access::{Role, Users};
use crate::connection::{Connection, Handlers};
use crate::functions;
use crate::listing::Listing;
use crate::meaning;
use crate::statement::Reader;
use crate::system::{Catalogue, Seen};
use anyhow::{Context, Result, ensure};
use datafusion::prelude::{SessionConfig, SessionContext};
use datafusion_pg_catalog::pg_catalog::context::EmptyContextProvider;
use datafusion_pg_catalog::pg_catalog::{PgCatalogSchemaProvider, PgCatalogStaticTables};
use datafusion_pg_catalog::setup_pg_catalog;
use ekos_lakehouse_engine::catalog::{self, LakeCatalog};
use ekos_lakehouse_engine::config::{EndpointConfig, LakeConfig};
use ekos_lakehouse_engine::session::CATALOG;
use pgwire::api::auth::sasl::scram::ScramAuth;
use pgwire::messages::startup::SecretKey;
use pgwire::tokio::process_socket;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::rustls::{self, ServerConfig};

/// What clients are told they talk to: they choose their SQL by it.
pub const VERSION: &str = "16.6 (EKOS lakehouse)";

pub struct Server {
    pub(crate) users: Arc<Users>,
    pub(crate) reader: Reader,
    lake: Arc<dyn LakeCatalog>,
    listing: Arc<Listing>,
    static_tables: Arc<PgCatalogStaticTables>,
    certificate: Option<Vec<u8>>,
    clients: Mutex<HashMap<i32, (SecretKey, Weak<Connection>)>>,
    next: AtomicI32,
    /// Where queries are planned and run. An operator may compute for seconds without a pause; on the
    /// connections' own threads that stops every client, and the clock that should stop the query.
    pub(crate) work: Handle,
    /// EKOS RFC 0318 §5.1: row filters and masks, when `[endpoint] policies` names a file.
    pub(crate) policies: Option<Arc<crate::policy::Policies>>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Server")
    }
}

impl Server {
    pub(crate) fn version(&self) -> &'static str {
        VERSION
    }

    pub(crate) fn scram(&self) -> ScramAuth {
        let mut s = ScramAuth::new(self.users.clone());
        if let Some(c) = &self.certificate {
            // Binds the sign-in to the certificate. Without it, for a key it has no name for, the
            // connection is encrypted all the same.
            if let Err(e) = s.configure_certificate(c) {
                tracing::debug!("no channel binding: {e}");
            }
        }
        s
    }

    /// What a user may know of.
    pub(crate) fn seen_by(&self, user: &str) -> crate::listing::Snapshot {
        let role = self.users.role(user);
        role.map(|r| self.listing.seen_by(&r.schemas))
            .unwrap_or_default()
    }

    pub(crate) fn remember(&self, c: &Arc<Connection>, key: &SecretKey) -> i32 {
        let pid = self.next.fetch_add(1, Ordering::Relaxed);
        let mut all = self.clients.lock().unwrap();
        all.insert(pid, (key.clone(), Arc::downgrade(c)));
        pid
    }

    pub(crate) fn forget(&self, pid: i32) {
        self.clients.lock().unwrap().remove(&pid);
    }

    pub(crate) fn cancel(&self, pid: i32, key: &SecretKey) {
        let found = {
            let all = self.clients.lock().unwrap();
            all.get(&pid)
                .filter(|(k, _)| bytes(k) == bytes(key))
                .and_then(|(_, c)| c.upgrade())
        };
        if let Some(c) = found {
            c.cancel();
        }
    }

    /// A session for one client. Its settings are its own; memory and turns are its role's.
    pub(crate) fn session(
        &self,
        role: &Arc<Role>,
    ) -> Result<SessionContext, datafusion::error::DataFusionError> {
        let cfg = SessionConfig::new()
            .with_default_catalog_and_schema(CATALOG, "public")
            .with_create_default_catalog_and_schema(false)
            .set_str("datafusion.execution.time_zone", "+00:00")
            .set_str("datafusion.sql_parser.dialect", "postgresql")
            // `1.10` is a numeric, as in PostgreSQL, and not the nearest double.
            .set_bool("datafusion.sql_parser.parse_float_as_decimal", true)
            .set_usize("datafusion.sql_parser.recursion_limit", 150)
            .set_bool("datafusion.sql_parser.map_string_types_to_utf8view", false);
        let ctx = SessionContext::new_with_config_rt(cfg, role.runtime.clone());
        let seen = Seen {
            role: role.clone(),
            listing: self.listing.clone(),
        };
        let pg = PgCatalogSchemaProvider::try_new(
            seen.clone(),
            self.static_tables.clone(),
            EmptyContextProvider,
        )?;
        let shown = Arc::new(Catalogue {
            seen,
            policies: self.policies.clone(),
            lake: self.lake.clone(),
            pg: OnceLock::from(Arc::new(pg) as Arc<dyn datafusion::catalog::SchemaProvider>),
        });
        // The library registers its functions together with a `pg_catalog` of everything the session
        // holds. It gets a catalog of its own to put that in, which is then replaced.
        let aside = Arc::new(datafusion::catalog::MemoryCatalogProvider::new());
        ctx.register_catalog(CATALOG, aside);
        setup_pg_catalog(&ctx, CATALOG, EmptyContextProvider).map_err(|e| *e)?;
        ctx.register_catalog(CATALOG, shown);
        meaning::register(&ctx)?;
        functions::register(&ctx, &format!("PostgreSQL {VERSION}"));
        Ok(ctx)
    }
}

/// Threads for queries, for as long as the process lives. Planning recurses with a statement's depth.
fn workers() -> Result<Handle> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .thread_name("query")
        .thread_stack_size(16 << 20)
        .enable_all()
        .build()?;
    let handle = rt.handle().clone();
    // A runtime may not be dropped from async code, and this one never is.
    std::mem::forget(rt);
    Ok(handle)
}

/// A cancel comes on a connection of its own, where the protocol's version, and with it the key's form, is
/// not known: four bytes are read there as bytes, and were a number at the sign-in.
fn bytes(k: &SecretKey) -> Vec<u8> {
    match k {
        SecretKey::I32(n) => n.to_be_bytes().to_vec(),
        SecretKey::Bytes(b) => b.to_vec(),
    }
}

fn pem(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("read {}", path.display()))
}

/// The PostgreSQL side's acceptor, the certificate, and the key, for the Flight side.
type Tls = (TlsAcceptor, (Vec<u8>, Vec<u8>));

fn tls(e: &EndpointConfig) -> Result<Option<Tls>> {
    let (cert, key) = match (&e.tls_cert, &e.tls_key) {
        (Some(c), Some(k)) => (pem(c)?, pem(k)?),
        (None, None) => {
            for a in [Some(e.listen), e.flight_listen].into_iter().flatten() {
                ensure!(
                    a.ip().is_loopback(),
                    "[endpoint] {a} is open to other machines, and needs tls-cert and tls-key"
                );
            }
            return Ok(None);
        }
        _ => anyhow::bail!("[endpoint] tls-cert and tls-key come together"),
    };
    let chain: Vec<CertificateDer> =
        CertificateDer::pem_slice_iter(&cert).collect::<Result<_, _>>()?;
    ensure!(!chain.is_empty(), "tls-cert holds no certificate");
    let der = PrivateKeyDer::from_pem_slice(&key).context("tls-key holds no private key")?;
    let mut c =
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(chain, der)?;
    c.alpn_protocols = vec![b"postgresql".to_vec()];
    Ok(Some((TlsAcceptor::from(Arc::new(c)), (cert, key))))
}

/// Arrow Flight SQL in a task of its own; the address it has.
async fn flight(
    at: SocketAddr,
    server: Arc<Server>,
    pair: Option<(Vec<u8>, Vec<u8>)>,
) -> Result<SocketAddr> {
    use tonic::transport::server::TcpIncoming;
    use tonic::transport::{Identity, ServerTlsConfig};
    let listener = TcpListener::bind(at)
        .await
        .with_context(|| format!("listen on {at}"))?;
    let at = listener.local_addr()?;
    let mut b = tonic::transport::Server::builder()
        .http2_keepalive_interval(Some(Duration::from_secs(60)))
        .concurrency_limit_per_connection(32);
    if let Some((cert, key)) = pair {
        // `tonic` takes the process's; more than one is compiled in. Already chosen is fine.
        let _ = rustls::crypto::ring::default_provider().install_default();
        b = b.tls_config(ServerTlsConfig::new().identity(Identity::from_pem(cert, key)))?;
    }
    let s = b.add_service(crate::flight::Flight::service(server)?);
    let incoming = TcpIncoming::from(listener).with_nodelay(Some(true));
    tokio::spawn(async move {
        if let Err(e) = s.serve_with_incoming(incoming).await {
            tracing::error!("Flight SQL stopped: {e}");
        }
    });
    Ok(at)
}

/// Everything is checked, and the tables are listed, before the port is opened. `ready` is told the
/// address and the number of tables.
pub async fn serve(
    c: &LakeConfig,
    ready: impl FnOnce(SocketAddr, Option<SocketAddr>, usize),
) -> Result<()> {
    let users = Arc::new(Users::read(c)?);
    let e = c.endpoint.as_ref().context("no [endpoint]")?;
    let (acceptor, pair) = tls(e)?.unzip();
    ensure!(e.refresh_secs > 0, "[endpoint] refresh-secs = 0");
    let lake = catalog::open(c).await.context("open the lake")?;
    let listing = Arc::new(Listing::new(lake.clone()));
    let n = listing.refresh().await.context("list the tables")?;
    let policies = match &e.policies {
        Some(path) => Some(Arc::new(
            crate::policy::Policies::read(path).context("[endpoint] policies")?,
        )),
        None => None,
    };
    let server = Arc::new(Server {
        users,
        reader: Reader::new(),
        lake,
        listing: listing.clone(),
        static_tables: Arc::new(PgCatalogStaticTables::try_new()?),
        certificate: pair.as_ref().map(|p| p.0.clone()),
        clients: Mutex::default(),
        next: AtomicI32::new(1000),
        work: workers()?,
        policies: policies.clone(),
    });
    let every = Duration::from_secs(e.refresh_secs);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(every).await;
            if let Err(e) = listing.refresh().await {
                tracing::warn!("the list of tables was not refreshed: {e:#}");
            }
            if let Some(p) = &policies {
                p.reload();
            }
        }
    });
    let listener = TcpListener::bind(e.listen)
        .await
        .with_context(|| format!("listen on {}", e.listen))?;
    let flight = match e.flight_listen {
        Some(a) => Some(flight(a, server.clone(), pair).await?),
        None => None,
    };
    ready(listener.local_addr()?, flight, n);
    let places = Arc::new(Semaphore::new(e.max_connections));
    loop {
        let (socket, from) = match listener.accept().await {
            Ok(s) => s,
            Err(e) => {
                // Out of file descriptors, as a rule: do not spin.
                tracing::warn!("accept: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let Ok(place) = places.clone().try_acquire_owned() else {
            tracing::warn!("{from} was turned away: {} connections", e.max_connections);
            continue;
        };
        let (server, acceptor) = (server.clone(), acceptor.clone());
        tokio::spawn(async move {
            let _place = place;
            let handlers = Handlers::new(server);
            if let Err(e) = process_socket(socket, acceptor, handlers).await {
                tracing::debug!("{from}: {e}");
            }
        });
    }
}
