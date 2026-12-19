//! Two ways to commit a staged change: an Iceberg REST catalog (Polaris, Lakekeeper) by its commit
//! endpoint, and an embedded SQLite catalog with iceberg-rust's `iceberg_tables` layout.

use crate::commit::Staged;
use anyhow::{Context, Result, bail};
use iceberg::io::FileIO;
use iceberg::spec::TableMetadata;
use iceberg::table::Table;
use iceberg::{Catalog, CatalogBuilder, MetadataLocation, TableIdent};
use iceberg_catalog_rest::RestCatalogBuilder;
use iceberg_storage_opendal::OpenDalStorageFactory;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Committed,
    Conflict(String),
}

pub struct Rest {
    pub catalog: Arc<dyn Catalog>,
    http: reqwest::Client,
    base: String,
    /// `None`: a catalog without sign-in (Lakekeeper's local default).
    token: Option<String>,
}

pub fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.into())
}

pub fn s3_props() -> HashMap<String, String> {
    [
        ("s3.endpoint", env("SPIKE_S3", "http://127.0.0.1:58333")),
        ("s3.access-key-id", "lakehouse".into()),
        (
            "s3.secret-access-key",
            env("EKOS_LH_S3_SECRET", "lakehouse-local-only"),
        ),
        ("s3.region", "us-east-1".into()),
        ("s3.path-style-access", "true".into()),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

impl Rest {
    pub async fn polaris() -> Result<Rest> {
        let uri = env("SPIKE_POLARIS", "http://127.0.0.1:58181") + "/api/catalog";
        let secret = env("EKOS_LH_POLARIS_SECRET", "polaris-local-only");
        let mut props = s3_props();
        for (k, v) in [
            ("uri", uri.clone()),
            ("warehouse", "lakehouse".into()),
            ("credential", format!("root:{secret}")),
            ("scope", "PRINCIPAL_ROLE:ALL".into()),
            ("rest.auth.type", "oauth2".into()),
            ("header.Polaris-Realm", "POLARIS".into()),
        ] {
            props.insert(k.into(), v);
        }
        let catalog = RestCatalogBuilder::default()
            .with_storage_factory(Arc::new(OpenDalStorageFactory::S3 {
                customized_credential_load: None,
            }))
            .load("lakehouse", props)
            .await?;
        let http = reqwest::Client::new();
        let t: serde_json::Value = http
            .post(format!("{uri}/v1/oauth/tokens"))
            .header("Polaris-Realm", "POLARIS")
            .basic_auth("root", Some(&secret))
            .form(&[
                ("grant_type", "client_credentials"),
                ("scope", "PRINCIPAL_ROLE:ALL"),
            ])
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(Rest {
            catalog: Arc::new(catalog),
            http,
            base: format!("{uri}/v1/lakehouse"),
            token: Some(t["access_token"].as_str().context("no token")?.into()),
        })
    }

    /// `SPIKE_CATALOG=lakekeeper`: Lakekeeper and its storage; otherwise the Polaris of today's stack.
    pub async fn open() -> Result<Rest> {
        if env("SPIKE_CATALOG", "polaris") != "lakekeeper" {
            return Rest::polaris().await;
        }
        let uri = env("SPIKE_LAKEKEEPER", "http://127.0.0.1:58191") + "/catalog";
        let mut props = s3_props();
        props.insert("uri".into(), uri.clone());
        props.insert("warehouse".into(), "native".into());
        let catalog = RestCatalogBuilder::default()
            .with_storage_factory(Arc::new(OpenDalStorageFactory::S3 {
                customized_credential_load: None,
            }))
            .load("native", props)
            .await?;
        let http = reqwest::Client::new();
        let c: serde_json::Value = http
            .get(format!("{uri}/v1/config?warehouse=native"))
            .send()
            .await?
            .json()
            .await?;
        let prefix = c["overrides"]["prefix"]
            .as_str()
            .or(c["defaults"]["prefix"].as_str())
            .context("no prefix")?;
        Ok(Rest {
            catalog: Arc::new(catalog),
            http,
            base: format!("{uri}/v1/{prefix}"),
            token: None,
        })
    }

    pub async fn commit(&self, id: &TableIdent, s: Staged) -> Result<Outcome> {
        let url = format!(
            "{}/namespaces/{}/tables/{}",
            self.base,
            id.namespace().join("\u{1f}"),
            id.name()
        );
        let mut r = self.http.post(url);
        if let Some(t) = &self.token {
            r = r.bearer_auth(t);
        }
        let r = r
            .header("Polaris-Realm", "POLARIS")
            .json(&serde_json::json!({
                "identifier": id, "requirements": s.requirements, "updates": s.updates
            }))
            .send()
            .await?;
        let status = r.status();
        let body = r.text().await?;
        match status.as_u16() {
            200..=299 => Ok(Outcome::Committed),
            409 => Ok(Outcome::Conflict(body)),
            _ => bail!("commit refused: {status} {body}"),
        }
    }
}

/// The embedded catalog: one row per table, the commit is a compare-and-swap on its metadata file.
pub struct Embedded {
    db: rusqlite::Connection,
    io: FileIO,
}

impl Embedded {
    pub fn open(path: &str, io: FileIO) -> Result<Embedded> {
        let db = rusqlite::Connection::open(path)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS iceberg_tables (catalog_name VARCHAR(255) NOT NULL,
               table_namespace VARCHAR(255) NOT NULL, table_name VARCHAR(255) NOT NULL,
               metadata_location VARCHAR(1000), previous_metadata_location VARCHAR(1000),
               iceberg_type VARCHAR(5), PRIMARY KEY (catalog_name, table_namespace, table_name))",
        )?;
        Ok(Embedded { db, io })
    }

    /// Register existing metadata: what moving a table from another catalog is.
    pub fn register(&self, id: &TableIdent, metadata_location: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO iceberg_tables VALUES ('embedded', ?1, ?2, ?3, NULL, 'TABLE')",
            (id.namespace().join("."), id.name(), metadata_location),
        )?;
        Ok(())
    }

    pub async fn load(&self, id: &TableIdent) -> Result<Table> {
        let loc: String = self.db.query_row(
            "SELECT metadata_location FROM iceberg_tables WHERE table_namespace = ?1 AND table_name = ?2",
            (id.namespace().join("."), id.name()),
            |r| r.get(0),
        )?;
        let meta = TableMetadata::read_from(&self.io, &loc).await?;
        Ok(Table::builder()
            .file_io(self.io.clone())
            .identifier(id.clone())
            .metadata(meta)
            .metadata_location(loc)
            .runtime(iceberg::Runtime::try_current()?)
            .build()?)
    }

    pub async fn commit(&self, base: &Table, s: Staged) -> Result<Outcome> {
        for r in &s.requirements {
            r.check(Some(base.metadata()))?;
        }
        let old = base.metadata_location_result()?.to_string();
        let mut b = base.metadata().clone().into_builder(Some(old.clone()));
        for u in s.updates {
            b = u.apply(b)?;
        }
        let new = b.build()?.metadata;
        let loc = MetadataLocation::from_str(&old)?
            .with_next_version()
            .try_with_new_metadata(&new)?;
        new.write_to(&self.io, &loc).await?;
        let n = self.db.execute(
            "UPDATE iceberg_tables SET metadata_location = ?1, previous_metadata_location = ?2
             WHERE table_namespace = ?3 AND table_name = ?4 AND metadata_location = ?2",
            (
                loc.to_string(),
                &old,
                base.identifier().namespace().join("."),
                base.identifier().name(),
            ),
        )?;
        Ok(if n == 1 {
            Outcome::Committed
        } else {
            Outcome::Conflict("the table's metadata file moved".into())
        })
    }
}
