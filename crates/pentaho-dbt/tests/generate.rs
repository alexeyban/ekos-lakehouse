//! EKOS RFC 0281 §5 on a real Kettle transformation: the generator reads the IR `kettle-rel` builds, so
//! a Pentaho job gets its probes the same way a Talend one does. Needs the Pentaho samples corpus in
//! `EKOS_PENTAHO_GOLDEN_CORPORA` (`samples=<dir>`, as the golden test); skipped, saying so, otherwise.

use std::path::PathBuf;

use ekos_lakehouse_etl_rel::NoCatalog;
use ekos_lakehouse_etl_verify::generate::{GenOptions, generate};
use ekos_lakehouse_kettle::{SourceFile, read_package};

fn samples() -> Option<PathBuf> {
    let extra = std::env::var("EKOS_PENTAHO_GOLDEN_CORPORA").ok()?;
    extra
        .split(':')
        .filter_map(|i| i.split_once('='))
        .find(|(n, _)| *n == "samples")
        .map(|(_, d)| PathBuf::from(d))
}

#[test]
fn a_kettle_filter_and_stream_lookup_get_their_probes() {
    let Some(root) = samples() else {
        eprintln!("skipped: EKOS_PENTAHO_GOLDEN_CORPORA has no samples=<dir>");
        return;
    };
    let path = root.join("src/main/resources/transformations/Getting Started Transformation.ktr");
    let file = SourceFile {
        path: "Getting Started Transformation.ktr".into(),
        text: std::fs::read_to_string(&path).expect("the sample is in the corpus"),
    };
    let package = read_package(&[file], &[]);
    let irs: Vec<_> = package
        .transformations
        .iter()
        .map(|t| ekos_lakehouse_kettle_rel::build(&package, t, &NoCatalog))
        .collect();
    let d = generate(&irs, &GenOptions::default());
    let purposes: Vec<&str> = d
        .sources
        .iter()
        .flat_map(|s| s.purposes.iter().map(String::as_str))
        .collect();
    let filters = purposes.iter().filter(|p| p.contains("filter ")).count();
    let keys = purposes.iter().filter(|p| p.contains("key ")).count();
    eprintln!(
        "sources {:?}, filter probes {filters}, key probes {keys}, untraced {:?}",
        d.sources
            .iter()
            .map(|s| (s.source.to_string(), s.rows.len()))
            .collect::<Vec<_>>(),
        d.untraced
    );
    // Every filter and lookup either produced probes or is listed as untraced.
    for p in purposes
        .iter()
        .filter(|p| p.contains("filter ") || p.contains("key "))
    {
        eprintln!("  {p}");
    }
    assert_eq!(
        (d.sources.len(), filters, keys, d.untraced.len()),
        (2, 1, 10, 0)
    );
}
