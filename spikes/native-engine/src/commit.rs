//! A snapshot commit iceberg-rust 0.11 has no public action for: data files and delete files added,
//! files removed, in one snapshot. Built only from public parts (manifest writers, the manifest
//! list writer, `TableUpdate` / `TableRequirement`), so no fork is needed.

use anyhow::{Context, Result, bail};
use iceberg::spec::{
    DataFile, DataFileFormat, FormatVersion, MAIN_BRANCH, ManifestContentType, ManifestFile,
    ManifestListWriter, ManifestWriter, ManifestWriterBuilder, Operation, PartitionSpec, Snapshot,
    SnapshotReference, SnapshotRetention, SnapshotSummaryCollector, Summary,
};
use iceberg::table::Table;
use iceberg::{TableRequirement, TableUpdate};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

pub struct Change {
    pub operation: Operation,
    pub add_data: Vec<DataFile>,
    /// The data sequence number the added data files keep (compaction: the sequence number of the
    /// snapshot read, so that later equality deletes still apply). `None`: the new snapshot's.
    pub data_sequence: Option<i64>,
    pub add_deletes: Vec<DataFile>,
    /// Paths of data files and delete files that leave the table.
    pub remove: HashSet<String>,
}

impl Change {
    pub fn new(operation: Operation) -> Change {
        Change {
            operation,
            add_data: vec![],
            data_sequence: None,
            add_deletes: vec![],
            remove: HashSet::new(),
        }
    }
}

/// What a catalog is asked to do; `base` is the metadata file the change was built on.
pub struct Staged {
    pub updates: Vec<TableUpdate>,
    pub requirements: Vec<TableRequirement>,
}

struct Manifests<'a> {
    table: &'a Table,
    snapshot_id: i64,
    uuid: Uuid,
    n: usize,
}

impl Manifests<'_> {
    fn writer(
        &mut self,
        spec: &PartitionSpec,
        content: ManifestContentType,
    ) -> Result<ManifestWriter> {
        let m = self.table.metadata();
        let path = format!("{}/{}-m{}.avro", m.metadata_location()?, self.uuid, self.n);
        self.n += 1;
        let b = ManifestWriterBuilder::new(
            self.table.file_io().new_output(path)?,
            Some(self.snapshot_id),
            m.current_schema().clone(),
            spec.clone(),
        );
        if m.format_version() != FormatVersion::V2 {
            bail!("the spike writes format version 2 only");
        }
        Ok(match content {
            ManifestContentType::Data => b.build_v2_data(),
            ManifestContentType::Deletes => b.build_v2_deletes(),
        })
    }
}

pub async fn stage(table: &Table, change: Change) -> Result<Staged> {
    let meta = table.metadata();
    let snapshot_id = loop {
        let (a, b) = Uuid::new_v4().as_u64_pair();
        let id = ((a ^ b) & (i64::MAX as u64)) as i64;
        if meta.snapshot_by_id(id).is_none() {
            break id;
        }
    };
    let uuid = Uuid::new_v4();
    let mut w = Manifests {
        table,
        snapshot_id,
        uuid,
        n: 0,
    };
    let mut out: Vec<ManifestFile> = vec![];
    let mut summary = SnapshotSummaryCollector::default();
    let mut left = change.remove.clone();

    if let Some(cur) = meta.current_snapshot() {
        let list = table.manifest_list_reader(cur).load().await?;
        for mf in list.consume_entries() {
            let m = table.manifest_reader().read(&mf).await?;
            let live: Vec<_> = m.entries().iter().filter(|e| e.is_alive()).collect();
            if live.is_empty() {
                continue;
            }
            if !live.iter().any(|e| change.remove.contains(e.file_path())) {
                out.push(mf);
                continue;
            }
            let spec = meta
                .partition_spec_by_id(mf.partition_spec_id)
                .context("a manifest names an unknown partition spec")?;
            let mut mw = w.writer(spec, mf.content)?;
            for e in live {
                let seq = e
                    .sequence_number
                    .context("a live entry has no sequence number")?;
                if change.remove.contains(e.file_path()) {
                    left.remove(e.file_path());
                    summary.remove_file(&e.data_file, meta.current_schema().clone(), spec.clone());
                    mw.add_delete_file(e.data_file.clone(), seq, e.file_sequence_number)?;
                } else {
                    let snap = e.snapshot_id.context("a live entry has no snapshot id")?;
                    mw.add_existing_file(e.data_file.clone(), snap, seq, e.file_sequence_number)?;
                }
            }
            out.push(mw.write_manifest_file().await?);
        }
    }
    if !left.is_empty() {
        bail!(
            "{} file(s) to remove are not in the table's current snapshot: the base moved",
            left.len()
        );
    }

    let spec = meta.default_partition_spec().clone();
    for f in change.add_data.iter().chain(&change.add_deletes) {
        summary.add_file(f, meta.current_schema().clone(), spec.clone());
    }
    if !change.add_data.is_empty() {
        let mut mw = w.writer(&spec, ManifestContentType::Data)?;
        for f in change.add_data {
            mw.add_file(f, change.data_sequence.unwrap_or(-1))?;
        }
        out.push(mw.write_manifest_file().await?);
    }
    if !change.add_deletes.is_empty() {
        let mut mw = w.writer(&spec, ManifestContentType::Deletes)?;
        for f in change.add_deletes {
            mw.add_file(f, -1)?;
        }
        out.push(mw.write_manifest_file().await?);
    }

    let list_path = format!(
        "{}/snap-{snapshot_id}-0-{uuid}.{}",
        meta.metadata_location()?,
        DataFileFormat::Avro
    );
    let seq = meta.next_sequence_number();
    let mut lw = ManifestListWriter::v2(
        table
            .file_io()
            .new_output(list_path.clone())?
            .writer()
            .await?,
        snapshot_id,
        meta.current_snapshot_id(),
        seq,
    );
    lw.add_manifests(out.into_iter())?;
    lw.close().await?;

    let props = totals(
        summary.build(),
        meta.current_snapshot()
            .map(|s| &s.summary().additional_properties),
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis() as i64;
    let snapshot = Snapshot::builder()
        .with_snapshot_id(snapshot_id)
        .with_parent_snapshot_id(meta.current_snapshot_id())
        .with_sequence_number(seq)
        .with_timestamp_ms(now.max(meta.last_updated_ms()))
        .with_manifest_list(list_path)
        .with_summary(Summary {
            operation: change.operation,
            additional_properties: props,
        })
        .with_schema_id(meta.current_schema_id())
        .build();
    Ok(Staged {
        updates: vec![
            TableUpdate::AddSnapshot { snapshot },
            TableUpdate::SetSnapshotRef {
                ref_name: MAIN_BRANCH.into(),
                reference: SnapshotReference::new(
                    snapshot_id,
                    SnapshotRetention::branch(None, None, None),
                ),
            },
        ],
        requirements: vec![
            TableRequirement::UuidMatch { uuid: meta.uuid() },
            TableRequirement::RefSnapshotIdMatch {
                r#ref: MAIN_BRANCH.into(),
                snapshot_id: meta.current_snapshot_id(),
            },
        ],
    })
}

/// The `total-*` properties (iceberg-rust's own function for them is private).
fn totals(
    mut p: HashMap<String, String>,
    prev: Option<&HashMap<String, String>>,
) -> HashMap<String, String> {
    let n = |m: &HashMap<String, String>, k: &str| {
        m.get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0)
    };
    let rows = BTreeMap::from([
        (
            "total-data-files",
            ("added-data-files", "deleted-data-files"),
        ),
        (
            "total-delete-files",
            ("added-delete-files", "removed-delete-files"),
        ),
        ("total-records", ("added-records", "deleted-records")),
        (
            "total-files-size",
            ("added-files-size", "removed-files-size"),
        ),
        (
            "total-position-deletes",
            ("added-position-deletes", "removed-position-deletes"),
        ),
        (
            "total-equality-deletes",
            ("added-equality-deletes", "removed-equality-deletes"),
        ),
    ]);
    for (t, (a, d)) in rows {
        let v = prev.map_or(0, |m| n(m, t)) + n(&p, a) - n(&p, d);
        p.insert(t.into(), v.max(0).to_string());
    }
    p
}
