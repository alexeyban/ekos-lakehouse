//! Keeping a table small (EKOS RFC 0308 §4.4): many files into few, old snapshots let go, and files no
//! snapshot names removed. Nothing a reader of a kept snapshot needs is touched, and a file is deleted
//! only after the catalog has said that its snapshots are gone.

use crate::catalog::{LakeCatalog, Outcome};
use crate::commit::{Change, Staged};
use crate::config::{CatalogConfig, LakeConfig};
use crate::session::with_current_schema;
use crate::write::{data_files, finish};
use anyhow::{Context, Result, bail, ensure};
use datafusion::error::DataFusionError;
use datafusion::physical_plan::SendableRecordBatchStream;
use datafusion::physical_plan::stream::RecordBatchStreamAdapter;
use futures::{StreamExt, TryStreamExt};
use iceberg::arrow::{ArrowReaderBuilder, schema_to_arrow_schema};
use iceberg::scan::FileScanTask;
use iceberg::spec::Operation;
use iceberg::table::Table;
use iceberg::{TableIdent, TableRequirement, TableUpdate};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct Policy {
    /// Snapshots older than this go, all but the last `retain_last`.
    pub expire_older_than: Duration,
    pub retain_last: usize,
    /// A data file under half of this is a small one.
    pub target_bytes: u64,
    /// A file no snapshot names goes when it is older than this: a younger one may be of a write that is
    /// still running.
    pub orphans_older_than: Duration,
    /// Say what would be done.
    pub dry_run: bool,
}

const DAY: Duration = Duration::from_secs(86_400);

impl Default for Policy {
    fn default() -> Self {
        Policy {
            expire_older_than: 7 * DAY,
            retain_last: 5,
            target_bytes: 128 << 20,
            orphans_older_than: 3 * DAY,
            dry_run: false,
        }
    }
}

/// Small files of one partition are put together when there are this many.
const SMALL: usize = 5;
/// Deleted rows among the rows of a file that make it worth writing again: one in ten.
const DELETED: u64 = 10;
/// Delete files a table may have before they are applied whatever they hold.
const DELETE_FILES: usize = 8;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Maintained {
    /// Data files written again, and the files in their place.
    pub compacted: usize,
    pub into: usize,
    /// Delete files that were applied.
    pub deletes_applied: usize,
    pub snapshots_expired: usize,
    /// Files of those snapshots alone.
    pub files_expired: usize,
    pub orphans: usize,
    pub orphan_bytes: u64,
    /// What was left as it is, and why.
    pub notes: Vec<String>,
}

/// The scheme is not part of a file's name: Trino and Spark write `s3a://` where others write `s3://`.
fn plain(path: &str) -> String {
    for s in ["s3a://", "s3n://"] {
        if let Some(r) = path.strip_prefix(s) {
            return format!("s3://{r}");
        }
    }
    match path.strip_prefix("file:") {
        Some(r) => format!("/{}", r.trim_start_matches('/')),
        None => path.to_string(),
    }
}

// ─────────────────────────────── listing ───────────────────────────────

#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub(crate) path: String,
    pub(crate) bytes: u64,
    modified: SystemTime,
}

/// The storage, listed. iceberg-rust's `FileIO` reads, writes and deletes, and cannot list.
#[derive(Debug, Clone)]
pub struct Storage(std::collections::HashMap<String, String>);

impl Storage {
    pub fn new(c: &LakeConfig) -> Result<Storage> {
        // An embedded catalog over a directory has no storage to sign in to.
        let local = matches!(&c.catalog, CatalogConfig::Embedded { warehouse, .. }
            if !warehouse.contains("://") || warehouse.starts_with("file://"));
        Ok(Storage(if local {
            Default::default()
        } else {
            c.storage.props()?
        }))
    }

    pub(crate) async fn list(&self, location: &str) -> Result<Vec<Found>> {
        let at = plain(location.trim_end_matches('/'));
        if at.contains("://") {
            return self.list_remote(&at).await;
        }
        ensure!(at.starts_with('/'), "{location} cannot be listed");
        let dir = PathBuf::from(at);
        tokio::task::spawn_blocking(move || {
            let mut out = vec![];
            list_dir(&dir, &mut out)?;
            Ok(out)
        })
        .await?
    }

    /// The bucket or container that a location is in, and what its files' paths begin with.
    pub(crate) fn place(&self, location: &str) -> Result<(opendal::Operator, String)> {
        let (scheme, rest) = location
            .split_once("://")
            .with_context(|| format!("{location} is not at a storage service"))?;
        let host = rest.split('/').next().unwrap_or_default();
        let get = |k: &str| self.0.get(k).map(String::as_str);
        let op = match scheme {
            "s3" => {
                let mut s = opendal::services::S3::default()
                    .bucket(host)
                    .region(get("s3.region").unwrap_or("us-east-1"));
                if let Some(e) = get("s3.endpoint") {
                    s = s.endpoint(e);
                }
                if let (Some(k), Some(v)) = (get("s3.access-key-id"), get("s3.secret-access-key")) {
                    s = s.access_key_id(k).secret_access_key(v);
                }
                if get("s3.path-style-access") != Some("true") {
                    s = s.enable_virtual_host_style();
                }
                opendal::Operator::new(s)?
            }
            "gs" => {
                let mut s = opendal::services::Gcs::default().bucket(host);
                if let Some(e) = get("gcs.service.host") {
                    s = s.endpoint(e);
                }
                if let Some(c) = get("gcs.credentials-json") {
                    s = s.credential(c);
                }
                if get("gcs.no-auth").is_some() {
                    s = s
                        .skip_signature()
                        .disable_vm_metadata()
                        .disable_config_load();
                }
                opendal::Operator::new(s)?
            }
            "abfss" => {
                let (container, at) = host.split_once('@').with_context(|| {
                    format!("{location} is not abfss://container@account.dfs.core.windows.net/…")
                })?;
                let account = at.split('.').next().unwrap_or_default();
                let mut s = opendal::services::Azdls::default()
                    .filesystem(container)
                    .endpoint(&format!("https://{at}"))
                    .account_name(account);
                if let Some(k) = get("adls.account-key") {
                    s = s.account_key(k);
                }
                if let Some(k) = get("adls.sas-token") {
                    s = s.sas_token(k);
                }
                if let (Some(t), Some(c), Some(k)) = (
                    get("adls.tenant-id"),
                    get("adls.client-id"),
                    get("adls.client-secret"),
                ) {
                    s = s.tenant_id(t).client_id(c).client_secret(k);
                }
                opendal::Operator::new(s)?
            }
            _ => bail!("{location} cannot be listed"),
        };
        Ok((op, format!("{scheme}://{host}/")))
    }

    async fn list_remote(&self, at: &str) -> Result<Vec<Found>> {
        let (op, root) = self.place(at)?;
        let prefix = at.strip_prefix(&root).unwrap_or_default();
        ensure!(!prefix.is_empty(), "a table at the bucket's root");
        let mut all = op
            .lister_with(&format!("{prefix}/"))
            .recursive(true)
            .await?;
        let mut out = vec![];
        while let Some(e) = all.try_next().await? {
            let m = e.metadata();
            if m.mode() != opendal::EntryMode::FILE {
                continue;
            }
            let t = m
                .last_modified()
                .with_context(|| format!("{} has no time", e.path()))?;
            out.push(Found {
                path: format!("{root}{}", e.path()),
                bytes: m.content_length(),
                modified: SystemTime::from(t),
            });
        }
        Ok(out)
    }
}

fn list_dir(dir: &Path, out: &mut Vec<Found>) -> Result<()> {
    for e in std::fs::read_dir(dir).with_context(|| dir.display().to_string())? {
        let e = e?;
        let m = e.metadata()?;
        if m.is_dir() {
            list_dir(&e.path(), out)?;
        } else {
            out.push(Found {
                path: e.path().to_string_lossy().into_owned(),
                bytes: m.len(),
                modified: m.modified()?,
            });
        }
    }
    Ok(())
}

// ─────────────────────────────── files ───────────────────────────────

/// Every file that a snapshot for which `of` holds needs: manifest lists, manifests, data, deletes.
async fn needed(t: &Table, of: impl Fn(i64) -> bool) -> Result<HashSet<String>> {
    let mut out = HashSet::new();
    let mut read = HashSet::new();
    for s in t.metadata().snapshots().filter(|s| of(s.snapshot_id())) {
        out.insert(plain(s.manifest_list()));
        for mf in t.manifest_list_reader(s).load().await?.entries() {
            // Snapshots share manifests.
            if !read.insert(mf.manifest_path.clone()) {
                continue;
            }
            out.insert(plain(&mf.manifest_path));
            let m = t.manifest_reader().read(mf).await?;
            let live = m.entries().iter().filter(|e| e.is_alive());
            out.extend(live.map(|e| plain(e.file_path())));
        }
    }
    Ok(out)
}

// ─────────────────────────────── compaction ───────────────────────────────

fn worth(tasks: &[FileScanTask], deleted: u64, files: usize, p: &Policy) -> HashSet<String> {
    let mut out = HashSet::new();
    let rows = |t: &FileScanTask| t.record_count().unwrap_or(0);
    let hurt: Vec<&FileScanTask> = tasks.iter().filter(|t| !t.deletes().is_empty()).collect();
    let held: u64 = hurt.iter().map(|t| rows(t)).sum();
    // All that have deletes or none: a delete file may be for several of them, and goes only with the
    // last.
    if !hurt.is_empty() && (files >= DELETE_FILES || deleted * DELETED >= held) {
        out.extend(hurt.iter().map(|t| t.data_file_path().to_string()));
    }
    let mut small: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in tasks {
        if t.file_size_in_bytes() < p.target_bytes / 2 && t.deletes().is_empty() {
            let part = format!("{:?}", t.partition());
            small
                .entry(part)
                .or_default()
                .push(t.data_file_path().to_string());
        }
    }
    out.extend(small.into_values().filter(|s| s.len() >= SMALL).flatten());
    out
}

/// Small files, and files with many deleted rows, written again without them.
async fn compact(
    catalog: &dyn LakeCatalog,
    table: &Table,
    p: &Policy,
    m: &mut Maintained,
) -> Result<Table> {
    let Some(now) = table.metadata().current_snapshot() else {
        return Ok(table.clone());
    };
    if table.metadata().partition_specs_iter().len() > 1 {
        m.notes
            .push("not compacted: the table has had another partition spec".into());
        return Ok(table.clone());
    }
    let (_, deletes) = crate::write::live_files(table).await?;
    let t = with_current_schema(table)?;
    let tasks: Vec<FileScanTask> = t
        .scan()
        .select_all()
        .build()?
        .plan_files()
        .await?
        .try_collect()
        .await?;
    let deleted = deletes.iter().map(|d| d.record_count()).sum();
    let chosen = worth(&tasks, deleted, deletes.len(), p);
    if chosen.is_empty() {
        return Ok(table.clone());
    }
    // A delete file that is not for any file now is gone with this too.
    let still: HashSet<&str> = tasks
        .iter()
        .filter(|t| !chosen.contains(t.data_file_path()))
        .flat_map(|t| t.deletes().iter().map(|d| d.file_path.as_str()))
        .collect();
    let applied: Vec<String> = deletes
        .iter()
        .map(|d| d.file_path().to_string())
        .filter(|d| !still.contains(d.as_str()))
        .collect();
    m.compacted = chosen.len();
    m.deletes_applied = applied.len();
    if p.dry_run {
        return Ok(table.clone());
    }
    let schema = Arc::new(schema_to_arrow_schema(t.metadata().current_schema())?);
    let mine: Vec<_> = tasks
        .into_iter()
        .filter(|t| chosen.contains(t.data_file_path()))
        .map(Ok)
        .collect();
    let rows = ArrowReaderBuilder::new(t.file_io().clone(), iceberg::Runtime::try_current()?)
        .build()
        .read(futures::stream::iter(mine).boxed())?
        .stream();
    let rows = rows.map_err(|e| DataFusionError::External(Box::new(e)));
    let rows: SendableRecordBatchStream = Box::pin(RecordBatchStreamAdapter::new(schema, rows));
    let (files, n) = data_files(&t, rows).await?;
    m.into = files.len();
    let mut change = Change::new(Operation::Replace);
    change.data_sequence = Some(now.sequence_number());
    change.add_data = files;
    change.remove = chosen.into_iter().chain(applied).collect();
    finish(catalog, table, change, n).await?;
    catalog.load(table.identifier()).await
}

// ─────────────────────────────── expiry ───────────────────────────────

/// The snapshots to keep: the last ones, the young ones, and all that a tag or another branch leads to.
fn kept(t: &Table, p: &Policy, now_ms: i64) -> Result<HashSet<i64>> {
    let m = t.metadata();
    let mut keep = HashSet::new();
    let after = now_ms - i64::try_from(p.expire_older_than.as_millis())?;
    let mut at = m.current_snapshot_id();
    let mut n = 0;
    while let Some(s) = at.and_then(|id| m.snapshot_by_id(id)) {
        if n < p.retain_last.max(1) || s.timestamp_ms() >= after {
            keep.insert(s.snapshot_id());
        }
        n += 1;
        at = s.parent_snapshot_id();
    }
    // A snapshot that is nobody's ancestor (rolled back) goes by its age alone.
    let young = m.snapshots().filter(|s| s.timestamp_ms() >= after);
    keep.extend(young.map(|s| s.snapshot_id()));
    let j = serde_json::to_value(m)?;
    for (name, r) in j["refs"].as_object().into_iter().flatten() {
        let mut at = r["snapshot-id"].as_i64();
        while let Some(s) = at
            .and_then(|id| m.snapshot_by_id(id))
            .filter(|_| name != "main")
        {
            keep.insert(s.snapshot_id());
            at = s.parent_snapshot_id().filter(|_| r["type"] == "branch");
        }
    }
    Ok(keep)
}

async fn expire(
    catalog: &dyn LakeCatalog,
    table: &Table,
    p: &Policy,
    m: &mut Maintained,
) -> Result<Table> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    let keep = kept(table, p, now)?;
    let old: Vec<i64> = table
        .metadata()
        .snapshots()
        .map(|s| s.snapshot_id())
        .filter(|id| !keep.contains(id))
        .collect();
    m.snapshots_expired = old.len();
    if old.is_empty() {
        return Ok(table.clone());
    }
    let theirs = needed(table, |id| !keep.contains(&id)).await?;
    let ours = needed(table, |id| keep.contains(&id)).await?;
    let gone: Vec<String> = theirs.difference(&ours).cloned().collect();
    m.files_expired = gone.len();
    if p.dry_run {
        return Ok(table.clone());
    }
    let change = Staged {
        snapshot_id: 0,
        written: vec![],
        updates: vec![TableUpdate::RemoveSnapshots {
            snapshot_ids: old.clone(),
        }],
        requirements: vec![
            TableRequirement::UuidMatch {
                uuid: table.metadata().uuid(),
            },
            // Another writer may have made a branch or gone back to a snapshot that was to go.
            TableRequirement::RefSnapshotIdMatch {
                r#ref: "main".into(),
                snapshot_id: table.metadata().current_snapshot_id(),
            },
        ],
    };
    let id = table.identifier();
    match catalog.commit(table, &change).await? {
        Outcome::Committed => {}
        Outcome::Conflict(why) => {
            (m.snapshots_expired, m.files_expired) = (0, 0);
            m.notes.push(format!(
                "no snapshot expired: the table changed meanwhile ({why})"
            ));
            return catalog.load(id).await;
        }
        Outcome::Unknown(why) => bail!("{id}: whether the snapshots are gone is not known ({why})"),
    }
    let after = catalog.load(id).await?;
    if let Some(s) = old
        .iter()
        .find(|s| after.metadata().snapshot_by_id(**s).is_some())
    {
        bail!("{id}: the catalog took the commit and still has snapshot {s}: no file was deleted");
    }
    for f in &gone {
        remove(&after, f, m).await;
    }
    Ok(after)
}

async fn remove(t: &Table, f: &str, m: &mut Maintained) {
    let local = f.starts_with('/');
    let path = if local {
        format!("file://{f}")
    } else {
        f.to_string()
    };
    if let Err(e) = t.file_io().delete(&path).await {
        // It is found again as an orphan.
        m.notes.push(format!("{f} was not deleted: {e}"));
    }
}

// ─────────────────────────────── orphans ───────────────────────────────

async fn orphans(storage: &Storage, t: &Table, p: &Policy, m: &mut Maintained) -> Result<()> {
    let meta = t.metadata();
    for k in [
        "write.data.path",
        "write.metadata.path",
        "write.object-storage.enabled",
    ] {
        if meta.properties().contains_key(k) {
            m.notes
                .push(format!("orphans not looked for: the table has `{k}`"));
            return Ok(());
        }
    }
    let mut ours = needed(t, |_| true).await?;
    ours.extend(t.metadata_location().map(plain));
    ours.extend(meta.metadata_log().iter().map(|l| plain(&l.metadata_file)));
    ours.extend(meta.statistics_iter().map(|s| plain(&s.statistics_path)));
    ours.extend(
        meta.partition_statistics_iter()
            .map(|s| plain(&s.statistics_path)),
    );
    let root = plain(meta.location().trim_end_matches('/'));
    let before = SystemTime::now()
        .checked_sub(p.orphans_older_than)
        .context("an age")?;
    let mut elsewhere = 0;
    for f in storage.list(meta.location()).await? {
        if ours.contains(&f.path) || f.modified >= before {
            continue;
        }
        // Only where Iceberg's own files are. Anything else under the location is somebody's.
        let under = f.path.strip_prefix(&root).unwrap_or_default();
        if !(under.starts_with("/data/") || under.starts_with("/metadata/")) {
            elsewhere += 1;
            continue;
        }
        m.orphans += 1;
        m.orphan_bytes += f.bytes;
        if !p.dry_run {
            remove(t, &f.path, m).await;
        }
    }
    if elsewhere > 0 {
        m.notes.push(format!(
            "{elsewhere} file(s) beside data/ and metadata/ were left"
        ));
    }
    Ok(())
}

/// Compacts, expires and cleans one table.
pub async fn maintain(
    catalog: &dyn LakeCatalog,
    storage: &Storage,
    id: &TableIdent,
    p: &Policy,
) -> Result<Maintained> {
    ensure!(
        p.orphans_older_than >= DAY || p.dry_run,
        "orphans younger than a day may be files of a write that is still running"
    );
    let mut m = Maintained::default();
    let t = catalog.load(id).await?;
    let t = match compact(catalog, &t, p, &mut m).await {
        Ok(t) => t,
        Err(e) if format!("{e:#}").contains("run the step again") => {
            (m.compacted, m.into, m.deletes_applied) = (0, 0, 0);
            m.notes.push("not compacted: rows changed meanwhile".into());
            catalog.load(id).await?
        }
        Err(e) => return Err(e),
    };
    let t = expire(catalog, &t, p, &mut m).await?;
    orphans(storage, &t, p, &mut m).await?;
    Ok(m)
}
