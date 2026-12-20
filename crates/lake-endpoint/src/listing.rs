//! The tables and their columns, read once for every client and again on an interval: a client lists the
//! catalog on each connection, and the catalog answers one table at a time.

use crate::access::Schemas;
use anyhow::Result;
use datafusion::arrow::datatypes::SchemaRef;
use ekos_lakehouse_engine::catalog::LakeCatalog;
use ekos_lakehouse_engine::session::client_schema;
use iceberg::{NamespaceIdent, TableIdent};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Debug, Clone)]
pub struct Listed {
    pub oid: i32,
    pub columns: SchemaRef,
}

#[derive(Debug, Clone, Default)]
pub struct Namespace {
    pub oid: i32,
    pub tables: BTreeMap<String, Listed>,
}

pub type Snapshot = BTreeMap<String, Namespace>;

#[derive(Debug)]
pub struct Listing {
    catalog: Arc<dyn LakeCatalog>,
    now: RwLock<Arc<Snapshot>>,
    /// An object keeps its number while the server runs: clients join on it across queries.
    oids: Mutex<HashMap<(String, String), i32>>,
}

impl Listing {
    pub fn new(catalog: Arc<dyn LakeCatalog>) -> Listing {
        Listing {
            catalog,
            now: RwLock::default(),
            oids: Mutex::default(),
        }
    }

    fn oid(&self, ns: &str, table: &str) -> i32 {
        let mut o = self.oids.lock().unwrap();
        let next = 16_384 + o.len() as i32;
        *o.entry((ns.into(), table.into())).or_insert(next)
    }

    /// Read everything again. A table that cannot be read keeps the columns it had, or is left out.
    pub async fn refresh(&self) -> Result<usize> {
        let before = self.now.read().unwrap().clone();
        let turns = Arc::new(Semaphore::new(16));
        let mut reads = JoinSet::new();
        let mut next = Snapshot::new();
        for ns in self.catalog.namespaces().await? {
            for table in self.catalog.tables(&ns).await? {
                let (catalog, turns, ns) = (self.catalog.clone(), turns.clone(), ns.clone());
                reads.spawn(async move {
                    let _turn = turns.acquire_owned().await;
                    let id = NamespaceIdent::from_strs(ns.split('.'))
                        .map(|n| TableIdent::new(n, table.clone()));
                    let read = match id {
                        Ok(id) => catalog.load(&id).await.and_then(|t| client_schema(&t)),
                        Err(e) => Err(e.into()),
                    };
                    (ns, table, read)
                });
            }
            let oid = self.oid(&ns, "");
            next.insert(
                ns,
                Namespace {
                    oid,
                    tables: BTreeMap::new(),
                },
            );
        }
        let mut n = 0;
        while let Some(r) = reads.join_next().await {
            let (ns, table, read) = r?;
            let columns = match read {
                Ok(c) => Some(c),
                Err(e) => {
                    tracing::warn!("{ns}.{table} cannot be listed: {e:#}");
                    let old = before.get(&ns).and_then(|s| s.tables.get(&table));
                    old.map(|t| t.columns.clone())
                }
            };
            let Some(columns) = columns else { continue };
            let oid = self.oid(&ns, &table);
            if let Some(s) = next.get_mut(&ns) {
                s.tables.insert(table, Listed { oid, columns });
                n += 1;
            }
        }
        *self.now.write().unwrap() = Arc::new(next);
        Ok(n)
    }

    /// What a role may know of.
    pub fn seen_by(&self, schemas: &Schemas) -> Snapshot {
        let all = self.now.read().unwrap().clone();
        all.iter()
            .filter(|(n, _)| schemas.allow(n))
            .map(|(n, s)| (n.clone(), s.clone()))
            .collect()
    }
}
