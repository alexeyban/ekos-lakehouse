//! Against a running lakehouse stack (`deploy/docker-compose.lakehouse.yml`): `EKOS_LAKE_LIVE=1`.
//! The engine writes through the REST catalog; Trino, which shares no code with it, reads the rows back,
//! and the row checksums of reconciliation (RFC 0156 tier V3) agree.

use ekos_lakehouse_engine::config::LakeConfig;
use ekos_lakehouse_engine::session::Engine;
use ekos_lakehouse_engine::write::{append, replace, schema_of};
use ekos_lakehouse_lake_client::{NativeReader, canon};
use ekos_lakehouse_trino::{Connection, TrinoReader};
use ekos_migrate_validate::dialect::{ColumnRule, bucket_checksum_query, canon_expr};
use ekos_migrate_validate::{Dialect, EngineReader};
use iceberg::TableIdent;
use iceberg::spec::{Transform, UnboundPartitionSpec};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.into())
}

/// The secrets go to the process by variables, as a user's do.
fn config(dir: &Path) -> PathBuf {
    let p = dir.join("lake.toml");
    let text = format!(
        r#"[catalog]
kind = "rest"
uri = "{}/api/catalog"
warehouse = "lakehouse"
client-id-env = "EKOS_LAKE_ID"
client-secret-env = "EKOS_LAKE_SECRET"
scope = "PRINCIPAL_ROLE:ALL"
[catalog.headers]
Polaris-Realm = "POLARIS"
[storage]
endpoint = "{}"
region = "us-east-1"
path-style = true
access-key-env = "EKOS_LAKE_S3_KEY"
secret-key-env = "EKOS_LAKE_S3_SECRET"
"#,
        env("EKOS_LH_POLARIS", "http://127.0.0.1:58181"),
        env("EKOS_LH_S3", "http://127.0.0.1:58333"),
    );
    std::fs::write(&p, text).unwrap();
    p
}

#[test]
fn trino_and_the_engine_read_the_same_rows() {
    if std::env::var_os("EKOS_LAKE_LIVE").is_none() {
        eprintln!("skipped: set EKOS_LAKE_LIVE=1 (and the EKOS_LAKE_* secrets) with the stack up");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = config(dir.path());
    let trino = TrinoReader::new(Connection {
        base_url: env("EKOS_LH_TRINO_URL", "http://127.0.0.1:58080"),
        user: "ekos-lake-live".into(),
        catalog: None,
        schema: None,
    })
    .unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    const ROWS: &str = "SELECT value AS id, CASE WHEN value % 3 = 0 THEN 'żółć \\ x' END AS txt, \
        CAST(value AS DECIMAL(20, 4)) / 8 AS amount, value % 2 = 0 AS flag, \
        arrow_cast(1706695200000000 + value * 3600000001, 'Timestamp(Microsecond, None)') AS at, \
        CAST(TIMESTAMP '2024-01-31 10:00:00' AS TIMESTAMP WITH TIME ZONE) AS atz, \
        DATE '1850-06-15' + CAST(value AS INT) AS day, value % 5 AS part \
        FROM generate_series(1, 5000)";
    for by in [None, Some("part")] {
        let name = if by.is_some() { "live_part" } else { "live" };
        let id = TableIdent::from_strs(["lake_live", name]).unwrap();
        rt.block_on(async {
            let e = Engine::open(&LakeConfig::read(&path).unwrap())
                .await
                .unwrap();
            let c = e.catalog.as_ref();
            if c.find(&id).await.unwrap().is_some() {
                c.drop_table(&id).await.unwrap();
            }
            let q = async || e.query(ROWS).await.unwrap();
            let schema = schema_of(&Arc::new(q().await.schema().as_arrow().clone())).unwrap();
            let spec = by.map(|c| {
                let f = schema.field_by_name(c).unwrap().id;
                let b = UnboundPartitionSpec::builder();
                b.add_partition_field(f, c, Transform::Identity)
                    .unwrap()
                    .build()
            });
            let t = c.create(&id, schema, spec).await.unwrap();
            append(c, &t, q().await.execute_stream().await.unwrap())
                .await
                .unwrap();
            let t = c.load(&id).await.unwrap();
            replace(c, &t, q().await.execute_stream().await.unwrap())
                .await
                .unwrap();
            let t = c.load(&id).await.unwrap();
            append(c, &t, q().await.execute_stream().await.unwrap())
                .await
                .unwrap();
            assert!(
                c.namespaces()
                    .await
                    .unwrap()
                    .contains(&"lake_live".to_string())
            );
            assert!(
                c.tables("lake_live")
                    .await
                    .unwrap()
                    .contains(&name.to_string())
            );
        });
        let native =
            NativeReader::start(Path::new(env!("CARGO_BIN_EXE_ekos-lake")), &path).unwrap();
        let table = format!("iceberg.lake_live.{name}");
        let count = format!("SELECT count(*) FROM {table}");
        assert_eq!(native.scalar_u64(&count).unwrap(), 10_000);
        let query = |d: Dialect| {
            let cols = [
                ("ID", ColumnRule::Int),
                ("txt", ColumnRule::Text),
                ("amount", ColumnRule::Decimal(6)),
                ("flag", ColumnRule::Bool),
                ("at", ColumnRule::TimestampNaive),
                ("atz", ColumnRule::TimestampUtc),
                ("day", ColumnRule::Date),
                ("part", ColumnRule::Int),
            ]
            .map(|(c, r)| canon_expr(d, c, r));
            bucket_checksum_query(d, &table, &cols[0], &cols, 64)
        };
        let want = trino.query(&query(Dialect::Trino)).unwrap();
        assert_eq!(want.len(), 64);
        assert_eq!(
            native.query(&query(canon::dialect())).unwrap(),
            want,
            "{name}"
        );
        // As text, value by value, not only as checksums. Trino's protocol cuts a timestamp to
        // milliseconds for this client unless the statement casts it.
        let some = |at: &str, atz: &str| {
            format!("SELECT {at}, {atz}, day, flag, txt FROM {table} WHERE id = 3 LIMIT 1")
        };
        assert_eq!(
            native.query(&some("at", "atz")).unwrap(),
            trino
                .query(&some("CAST(at AS varchar)", "CAST(atz AS varchar)"))
                .unwrap()
        );
    }
}
