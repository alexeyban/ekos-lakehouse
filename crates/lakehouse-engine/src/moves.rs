//! Tables from one catalog to another by name alone (EKOS RFC 0309 §3): the new catalog gets the table's
//! metadata file as it is, and no data is rewritten. The table then carries the name of the catalog it
//! belongs to, and a commit through any other is refused.

use crate::catalog::{LakeCatalog, OWNER, Outcome, open_any};
use crate::commit::Staged;
use crate::config::LakeConfig;
use crate::maintain::Storage;
use crate::write::live_files;
use anyhow::{Context, Result, bail, ensure};
use futures::{StreamExt, TryStreamExt};
use iceberg::table::Table;
use iceberg::{NamespaceIdent, TableIdent, TableRequirement, TableUpdate};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Moved,
    /// It is in the new catalog, and belongs to it.
    AlreadyThere,
    /// What a dry run says of the rest.
    WouldMove,
}

/// What happened to one table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Moved {
    pub state: State,
    pub snapshot_id: Option<i64>,
    /// Files copied to the new storage.
    pub copied: usize,
    pub copied_bytes: u64,
}

pub struct Mover {
    from: Arc<dyn LakeCatalog>,
    to: Arc<dyn LakeCatalog>,
    /// The catalogs' names.
    old: Option<String>,
    new: String,
    /// The storages, when the files are to go along.
    copy: Option<(Storage, Storage)>,
}

/// Files of one table at the same time.
const COPIES: usize = 8;

impl Mover {
    pub async fn open(from: &LakeConfig, to: &LakeConfig, copy: bool) -> Result<Mover> {
        let new = to.catalog.name().context(
            "the new configuration's [catalog] needs a `name`: the tables will carry it, so that no other catalog \
             writes them",
        )?;
        ensure!(
            from.catalog.name() != Some(new),
            "both catalogs are named `{new}`"
        );
        Ok(Mover {
            from: open_any(from).await.context("the catalog of now")?,
            to: open_any(to).await.context("the new catalog")?,
            old: from.catalog.name().map(str::to_string),
            new: new.into(),
            copy: if copy {
                Some((Storage::new(from)?, Storage::new(to)?))
            } else {
                None
            },
        })
    }

    /// Every table of the old catalog, as `namespace.table`.
    pub async fn all(&self) -> Result<Vec<String>> {
        let mut out = vec![];
        for ns in self.from.namespaces().await? {
            for t in self.from.tables(&ns).await? {
                out.push(format!("{ns}.{t}"));
            }
        }
        Ok(out)
    }

    /// Moves one table. `None`: the old catalog has none of this name. When something fails the table belongs
    /// to the old catalog again.
    pub async fn table(&self, name: &str, apply: bool) -> Result<Option<Moved>> {
        let id = ident(name)?;
        let Some(t) = self.from.find(&id).await? else {
            return Ok(None);
        };
        let owner = t.metadata().properties().get(OWNER);
        if let Some(o) = owner
            && *o != self.new
            && Some(o) != self.old.as_ref()
        {
            bail!("it belongs to the catalog `{o}`: this one has only its old name");
        }
        let mut out = Moved {
            state: State::AlreadyThere,
            snapshot_id: t.metadata().current_snapshot_id(),
            copied: 0,
            copied_bytes: 0,
        };
        let there = self.to.find(&id).await?;
        let mut old_name = false;
        if let Some(n) = &there {
            let owner = |t: &Table| t.metadata().properties().get(OWNER).cloned();
            ensure!(
                n.metadata().uuid() == t.metadata().uuid(),
                "the new catalog has another table of this name"
            );
            if owner(n).as_ref() == Some(&self.new) && owner(&t).as_ref() == Some(&self.new) {
                return Ok(Some(out));
            }
            // It came from there: that name leads to the table as it was then.
            old_name = owner(n).is_some() && owner(n) == self.old;
            ensure!(
                old_name,
                "the new catalog has this table already, and no move of ours says why"
            );
        }
        out.state = State::WouldMove;
        if !apply {
            return Ok(Some(out));
        }
        // First the old catalog: from here on our engine does not write the table through it.
        self.own(&t, Some(&self.new)).await?;
        match self.hand_over(&id, old_name, &mut out).await {
            Ok(()) => {
                out.state = State::Moved;
                Ok(Some(out))
            }
            Err(e) => {
                let t = self.from.load(&id).await?;
                self.own(&t, self.old.as_deref())
                    .await
                    .with_context(|| format!("{e:#}; and the table could not be given back"))?;
                Err(e)
            }
        }
    }

    async fn hand_over(&self, id: &TableIdent, old_name: bool, out: &mut Moved) -> Result<()> {
        let t = self.from.load(id).await?;
        if let Some((from, to)) = &self.copy {
            (out.copied, out.copied_bytes) = copy(&t, from, to).await?;
        }
        if old_name {
            self.to.forget(id).await?;
        }
        let at = t.metadata_location_result()?;
        self.to
            .register(id, at)
            .await
            .context("register in the new catalog")?;
        // Read through the new catalog and its storage: the manifests, and so the list of every file.
        let n = self
            .to
            .load(id)
            .await
            .context("read it from the new catalog")?;
        ensure!(
            n.metadata().current_snapshot_id() == t.metadata().current_snapshot_id(),
            "the new catalog shows another snapshot"
        );
        live_files(&n)
            .await
            .context("read it from the new catalog")?;
        out.snapshot_id = n.metadata().current_snapshot_id();
        Ok(())
    }

    /// Takes the table's name out of the old catalog, once it belongs to the new one. Its files stay.
    pub async fn forget(&self, name: &str) -> Result<()> {
        let id = ident(name)?;
        if let Some(t) = self.from.find(&id).await? {
            let owner = t.metadata().properties().get(OWNER);
            ensure!(
                owner == Some(&self.new) && self.to.find(&id).await?.is_some(),
                "{name} is not moved"
            );
            self.from.forget(&id).await?;
        }
        Ok(())
    }

    /// Writes into the old catalog whose the table is. A commit of another writer meanwhile is taken in.
    async fn own(&self, t: &Table, name: Option<&str>) -> Result<()> {
        let mut t = t.clone();
        for _ in 0..6 {
            let update = match name {
                Some(n) => TableUpdate::SetProperties {
                    updates: HashMap::from([(OWNER.to_string(), n.to_string())]),
                },
                None => TableUpdate::RemoveProperties {
                    removals: vec![OWNER.to_string()],
                },
            };
            let change = Staged {
                updates: vec![update],
                requirements: vec![TableRequirement::UuidMatch {
                    uuid: t.metadata().uuid(),
                }],
                written: vec![],
                snapshot_id: 0,
            };
            let why = match self.from.commit(&t, &change).await? {
                Outcome::Committed => return Ok(()),
                Outcome::Conflict(why) | Outcome::Unknown(why) => why,
            };
            t = self.from.load(t.identifier()).await?;
            if t.metadata().properties().get(OWNER).map(String::as_str) == name {
                return Ok(());
            }
            tracing::info!(why, "the table moved; writing its owner again");
        }
        bail!(
            "{} is written all the time: stop its writers",
            t.identifier()
        )
    }
}

fn ident(name: &str) -> Result<TableIdent> {
    let (ns, t) = name
        .rsplit_once('.')
        .with_context(|| format!("{name} is not namespace.table"))?;
    Ok(TableIdent::new(
        NamespaceIdent::from_strs(ns.split('.'))?,
        t.into(),
    ))
}

/// Every file under the table's location, to the same path in the other storage. One that is there with the
/// same size is not copied again: an Iceberg file never changes.
async fn copy(t: &Table, from: &Storage, to: &Storage) -> Result<(usize, u64)> {
    let home = t.metadata().location().trim_end_matches('/').to_string() + "/";
    let (data, deletes) = live_files(t).await?;
    if let Some(f) = data
        .iter()
        .chain(&deletes)
        .find(|f| !f.file_path().starts_with(&home))
    {
        bail!(
            "{} is not under the table's location: copy the bucket by other means, and move the names alone",
            f.file_path()
        );
    }
    let rest = home.strip_prefix("s3://").with_context(|| {
        format!("files at {home} keep their paths, so only s3:// can go to another storage")
    })?;
    let (bucket, _) = rest
        .split_once('/')
        .context("a table at the bucket's root")?;
    let (a, b) = (from.bucket(bucket)?, to.bucket(bucket)?);
    let there: BTreeMap<String, u64> = match to.list(&home).await {
        Ok(l) => l.into_iter().map(|f| (f.path, f.bytes)).collect(),
        Err(_) => BTreeMap::new(),
    };
    let todo: Vec<_> = from
        .list(&home)
        .await?
        .into_iter()
        .filter(|f| there.get(&f.path) != Some(&f.bytes))
        .collect();
    let bytes = todo.iter().map(|f| f.bytes).sum();
    let root = format!("s3://{bucket}/");
    let n = todo.len();
    futures::stream::iter(todo)
        .map(|f| {
            let (a, b, root) = (a.clone(), b.clone(), &root);
            async move {
                let path = f.path.trim_start_matches(root.as_str());
                let mut w = b.writer(path).await?;
                let mut r = a.reader(path).await?.into_bytes_stream(..).await?;
                while let Some(part) = r.try_next().await? {
                    w.write(part).await?;
                }
                let m = w.close().await?;
                ensure!(
                    m.content_length() == f.bytes
                        || b.stat(path).await?.content_length() == f.bytes,
                    "{path} arrived with another size"
                );
                anyhow::Ok(())
            }
        })
        .buffer_unordered(COPIES)
        .try_collect::<Vec<()>>()
        .await?;
    Ok((n, bytes))
}
