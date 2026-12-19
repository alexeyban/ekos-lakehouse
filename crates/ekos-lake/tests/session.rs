//! The control plane's reader through the real binary.

use ekos_lakehouse_lake_client::NativeReader;
use ekos_lakehouse_lake_client::canon::{self, DataFusionLiterals};
use ekos_migrate_validate::{EngineReader, conformance};
use std::path::Path;

fn reader(dir: &Path) -> NativeReader {
    let cfg = dir.join("lake.toml");
    let text = format!(
        "[catalog]\nkind = \"embedded\"\npath = \"{0}/c.db\"\nwarehouse = \"{0}/wh\"\n",
        dir.display()
    );
    std::fs::write(&cfg, text).unwrap();
    NativeReader::start(Path::new(env!("CARGO_BIN_EXE_ekos-lake")), &cfg).unwrap()
}

/// RFC 0255 §3.4: the dialect is trusted because this passes.
#[test]
fn the_canonical_form_conforms() {
    let dir = tempfile::tempdir().unwrap();
    let r = conformance::run(&reader(dir.path()), &DataFusionLiterals);
    assert!(r.passed(), "{r:#?}");
    assert_eq!((r.cases_checked, r.hashes_checked), (31, 4));
}

#[test]
fn values_are_text_as_trino_returns_them_and_an_error_does_not_end_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let r = reader(dir.path());
    assert_eq!(r.dialect(), canon::dialect());
    assert!(r.query("SELECT no_such_column").is_err());
    assert!(r.query("COPY (SELECT 1 AS x) TO '/tmp/never'").is_err());
    let got = r
        .query(
            "SELECT CAST('2024-01-02 03:04:05.12' AS TIMESTAMP), \
             CAST('2024-01-02 03:04:05.12Z' AS TIMESTAMP WITH TIME ZONE), NULL, true, \
             CAST('1.50' AS DECIMAL(10, 2)), DATE '2024-02-29', 'a\nb'",
        )
        .unwrap();
    assert_eq!(
        got[0],
        [
            "2024-01-02 03:04:05.120000",
            "2024-01-02 03:04:05.120000 UTC",
            "",
            "true",
            "1.50",
            "2024-02-29",
            "a\nb"
        ]
    );
}
