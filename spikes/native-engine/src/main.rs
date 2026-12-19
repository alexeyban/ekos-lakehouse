//! RFC 0308 P4.1: what iceberg-rust 0.11 can write, case by case. Each case changes a table and an
//! in-memory model the same way, reads the table back with iceberg-rust, and leaves
//! `<out>/<table>.csv` for Trino and Spark to be compared with (`check.py`).

use anyhow::{Context, Result, bail, ensure};
use catalogs::{Embedded, Outcome, Rest, s3_props};
use commit::{Change, stage};
use data::{Model, batch, equality_deletes, live, position_deletes, row, scan, schema, write};
use iceberg::spec::{Operation, Transform, UnboundPartitionSpec};
use iceberg::table::Table;
use iceberg::transaction::{AddColumn, ApplyTransactionAction, Transaction};
use iceberg::{Catalog, NamespaceIdent, TableCreation, TableIdent, TableRequirement, TableUpdate};
use native_engine_spike::{catalogs, commit, data};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

const NS: &str = "p41";

struct Ctx {
    rest: Rest,
    out: std::path::PathBuf,
}

impl Ctx {
    fn cat(&self) -> &dyn Catalog {
        self.rest.catalog.as_ref()
    }

    async fn fresh(&self, name: &str, partitioned: bool) -> Result<Table> {
        let ns = NamespaceIdent::new(NS.into());
        let id = TableIdent::new(ns.clone(), name.into());
        if self.cat().table_exists(&id).await? {
            self.cat().drop_table(&id).await?;
        }
        let b = TableCreation::builder().name(name.into()).schema(schema()?);
        let c = if partitioned {
            // Java (Polaris) refuses a create whose spec has no id; iceberg-rust leaves it out when unset.
            b.partition_spec(
                UnboundPartitionSpec::builder()
                    .with_spec_id(0)
                    .add_partition_field(2, "region", Transform::Identity)?
                    .build(),
            )
            .build()
        } else {
            b.build()
        };
        Ok(self.cat().create_table(&ns, c).await?)
    }

    async fn reload(&self, t: &Table) -> Result<Table> {
        Ok(self.cat().load_table(t.identifier()).await?)
    }

    async fn apply(&self, t: &Table, c: Change) -> Result<Table> {
        match self.rest.commit(t.identifier(), stage(t, c).await?).await? {
            Outcome::Committed => self.reload(t).await,
            Outcome::Conflict(e) => bail!("unexpected conflict: {e}"),
        }
    }

    async fn append(&self, t: &Table, rows: &[i64], v: i64, m: &mut Model) -> Result<Table> {
        let rs: Vec<_> = rows.iter().map(|&i| (i, row(i, v))).collect();
        let files = write(t, batch(&rs)?).await?;
        let tx = Transaction::new(t);
        let tx = tx.fast_append().add_data_files(files).apply(tx)?;
        m.extend(rs);
        Ok(tx.commit(self.cat()).await?)
    }

    /// The table as iceberg-rust reads it must be the model; the model goes to a file.
    async fn check(&self, t: &Table, m: &Model) -> Result<()> {
        let mut got = scan(t).await?;
        got.sort_by_key(|r| r.0);
        ensure!(
            got.len() == m.len(),
            "{}: {} rows, expected {}",
            t.identifier(),
            got.len(),
            m.len()
        );
        for (g, (id, r)) in got.iter().zip(m) {
            ensure!(
                g.0 == *id && g.1 == *r,
                "{}: row {id} differs: {:?}",
                t.identifier(),
                g.1
            );
        }
        let mut s = String::new();
        for (id, r) in m {
            s += &serde_json::to_string(&serde_json::json!([
                id,
                r.region,
                r.amount as i64,
                r.ts,
                r.note,
                r.ratio
            ]))?;
            s.push('\n');
        }
        std::fs::write(self.out.join(format!("{}.jsonl", t.identifier().name())), s)?;
        let sum = t
            .metadata()
            .current_snapshot()
            .context("no snapshot")?
            .summary();
        let total = sum
            .additional_properties
            .get("total-records")
            .cloned()
            .unwrap_or_default();
        let (d, x) = live(t).await?;
        println!(
            "  ok  {:<18} {:>6} rows, {} data + {} delete files, last {:?}, total-records {total}",
            t.identifier().name(),
            m.len(),
            d.len(),
            x.len(),
            sum.operation
        );
        Ok(())
    }
}

/// Rows `upd` get version `v`, rows `del` go, by copy-on-write of the files that hold them.
async fn cow(c: &Ctx, t: &Table, upd: &[i64], del: &[i64], v: i64, m: &mut Model) -> Result<Table> {
    let hit: HashSet<i64> = upd.iter().chain(del).copied().collect();
    let rows = scan(t).await?;
    let files: HashSet<String> = rows
        .iter()
        .filter(|r| hit.contains(&r.0))
        .map(|r| r.2.clone())
        .collect();
    let mut keep: Vec<_> = rows
        .into_iter()
        .filter(|r| files.contains(&r.2) && !hit.contains(&r.0))
        .map(|r| (r.0, r.1))
        .collect();
    keep.extend(upd.iter().map(|&i| (i, row(i, v))));
    let mut ch = Change::new(Operation::Overwrite);
    ch.add_data = write(t, batch(&keep)?).await?;
    ch.remove = files;
    for d in del {
        m.remove(d);
    }
    m.extend(upd.iter().map(|&i| (i, row(i, v))));
    c.apply(t, ch).await
}

/// The same by position deletes plus an append (merge-on-read).
async fn mor(
    c: &Ctx,
    t: &Table,
    upd: &[(i64, data::Row)],
    del: &[i64],
    m: &mut Model,
) -> Result<Table> {
    let hit: HashSet<i64> = upd.iter().map(|u| u.0).chain(del.iter().copied()).collect();
    let at: Vec<_> = scan(t)
        .await?
        .into_iter()
        .filter(|r| hit.contains(&r.0))
        .map(|r| (r.2, r.3))
        .collect();
    let (files, _) = live(t).await?;
    let mut ch = Change::new(Operation::Overwrite);
    ch.add_deletes = position_deletes(t, &at, &files).await?;
    ch.add_data = write(t, batch(upd)?).await?;
    for d in del {
        m.remove(d);
    }
    m.extend(upd.iter().cloned());
    c.apply(t, ch).await
}

async fn compact(c: &Ctx, t: &Table) -> Result<Change> {
    let seq = t
        .metadata()
        .current_snapshot()
        .context("empty")?
        .sequence_number();
    let rows: Vec<_> = scan(t).await?.into_iter().map(|r| (r.0, r.1)).collect();
    let (d, x) = live(t).await?;
    let mut ch = Change::new(Operation::Replace);
    ch.add_data = write(t, batch(&rows)?).await?;
    ch.data_sequence = Some(seq);
    ch.remove = d.into_keys().chain(x.into_keys()).collect();
    let _ = c;
    Ok(ch)
}

async fn cases(c: &Ctx) -> Result<()> {
    let ids = |a: i64, b: i64| (a..b).collect::<Vec<_>>();

    println!("append, overwrite, deletes");
    for part in [false, true] {
        let p = if part { "_part" } else { "" };
        let mut m = Model::new();
        let t = c.fresh(&format!("cow{p}"), part).await?;
        let t = c.append(&t, &ids(0, 1000), 0, &mut m).await?;
        let t = c.append(&t, &ids(1000, 2000), 0, &mut m).await?;
        let t = cow(c, &t, &ids(1500, 1600), &ids(1900, 1950), 1, &mut m).await?;
        let t = cow(c, &t, &ids(10, 12), &[], 2, &mut m).await?;
        c.check(&t, &m).await?;

        let mut m = Model::new();
        let t = c.fresh(&format!("mor_pos{p}"), part).await?;
        let t = c.append(&t, &ids(0, 1000), 0, &mut m).await?;
        let t = c.append(&t, &ids(1000, 2000), 0, &mut m).await?;
        let mut upd: Vec<_> = ids(900, 1100).into_iter().map(|i| (i, row(i, 1))).collect();
        // A row that moves to another partition.
        upd[0].1.region = "nowhere".into();
        let t = mor(c, &t, &upd, &ids(0, 50), &mut m).await?;
        // The same key twice: the second delete must hit the first update's row.
        let upd: Vec<_> = ids(900, 910).into_iter().map(|i| (i, row(i, 2))).collect();
        let t = mor(c, &t, &upd, &[], &mut m).await?;
        c.check(&t, &m).await?;
    }

    println!("equality deletes");
    let mut m = Model::new();
    let t = c.fresh("mor_eq", false).await?;
    let mut t = c.append(&t, &ids(0, 2000), 0, &mut m).await?;
    for v in 1..4 {
        let rs: Vec<_> = ids(100 * v, 100 * v + 150)
            .into_iter()
            .map(|i| (i, row(i, v)))
            .collect();
        let mut ch = Change::new(Operation::Overwrite);
        ch.add_deletes = equality_deletes(&t, &batch(&rs)?).await?;
        ch.add_data = write(&t, batch(&rs)?).await?;
        m.extend(rs);
        t = c.apply(&t, ch).await?;
    }
    c.check(&t, &m).await?;

    println!("replace the whole table (what a `table` model is)");
    let mut m = Model::new();
    let t = c.fresh("replace_all", true).await?;
    let t = c.append(&t, &ids(0, 2000), 0, &mut m).await?;
    m.clear();
    m.extend(ids(500, 900).into_iter().map(|i| (i, row(i, 5))));
    let mut ch = Change::new(Operation::Overwrite);
    ch.add_data = write(&t, batch(&m.clone().into_iter().collect::<Vec<_>>())?).await?;
    ch.remove = live(&t).await?.0.into_keys().collect();
    let t = c.apply(&t, ch).await?;
    c.check(&t, &m).await?;

    println!("compaction, with an equality delete committed while it ran");
    let mut m = Model::new();
    let mut t = c.fresh("compact", false).await?;
    for i in 0..12 {
        t = c
            .append(&t, &ids(i * 100, i * 100 + 100), 0, &mut m)
            .await?;
    }
    let upd: Vec<_> = ids(0, 30).into_iter().map(|i| (i, row(i, 1))).collect();
    let t = mor(c, &t, &upd, &ids(50, 60), &mut m).await?;
    let ch = compact(c, &t).await?;
    let rs: Vec<_> = ids(200, 210).into_iter().map(|i| (i, row(i, 9))).collect();
    let mut other = Change::new(Operation::Overwrite);
    other.add_deletes = equality_deletes(&t, &batch(&rs)?).await?;
    other.add_data = write(&t, batch(&rs)?).await?;
    let t2 = c.apply(&t, other).await?;
    m.extend(rs);
    // Committed on the old base the catalog must refuse it; re-staged on the new one it must hold.
    let stale = stage(&t, compact(c, &t).await?).await?;
    match c.rest.commit(t.identifier(), stale).await? {
        Outcome::Conflict(e) => println!(
            "  ok  stale compaction refused: {}",
            e.chars().take(120).collect::<String>()
        ),
        Outcome::Committed => bail!("a stale commit was accepted"),
    }
    let t = c.apply(&t2, ch).await?;
    c.check(&t, &m).await?;

    println!("schema evolution");
    let mut m = Model::new();
    let t = c.fresh("evolve", false).await?;
    let t = c.append(&t, &ids(0, 100), 0, &mut m).await?;
    let tx = Transaction::new(&t);
    let add = tx.update_schema().add_column(AddColumn::optional(
        "extra",
        iceberg::spec::Type::Primitive(iceberg::spec::PrimitiveType::Int),
    ));
    let t = add.apply(tx)?.commit(c.cat()).await?;
    println!("  ok  add column (built-in action)");
    // Widen: no built-in action; a new schema with the same field ids.
    let widened = {
        use iceberg::spec::{NestedField, PrimitiveType, Schema, Type};
        let fs = t
            .metadata()
            .current_schema()
            .as_struct()
            .fields()
            .iter()
            .map(|f| match f.name.as_str() {
                "amount" => NestedField::optional(
                    f.id,
                    "amount",
                    Type::Primitive(PrimitiveType::Decimal {
                        precision: 20,
                        scale: 2,
                    }),
                )
                .into(),
                "extra" => {
                    NestedField::optional(f.id, "extra", Type::Primitive(PrimitiveType::Long))
                        .into()
                }
                "note" => NestedField::optional(f.id, "remark", (*f.field_type).clone()).into(),
                _ => f.clone(),
            });
        Schema::builder().with_fields(fs).build()?
    };
    let s = commit::Staged {
        requirements: vec![
            TableRequirement::UuidMatch {
                uuid: t.metadata().uuid(),
            },
            TableRequirement::CurrentSchemaIdMatch {
                current_schema_id: t.metadata().current_schema_id(),
            },
        ],
        updates: vec![
            TableUpdate::AddSchema { schema: widened },
            TableUpdate::SetCurrentSchema { schema_id: -1 },
        ],
    };
    ensure!(
        c.rest.commit(t.identifier(), s).await? == Outcome::Committed,
        "widen refused"
    );
    let t = c.reload(&t).await?;
    use futures::TryStreamExt;
    ensure!(
        t.scan().select(["id", "extra"]).build().is_err(),
        "a scan now uses the current schema: drop the workaround"
    );
    println!("  !!  a plain scan does not see the new columns until the next snapshot");
    let t = data::with_current_schema(&t)?;
    let n: usize = t
        .scan()
        .select(["id", "amount", "extra", "remark"])
        .build()?
        .to_arrow()
        .await?
        .try_collect::<Vec<_>>()
        .await?
        .iter()
        .map(|b| b.num_rows())
        .sum();
    ensure!(n == 100, "{n} rows after widening");
    println!("  ok  widen decimal(12,2)->(20,2), int->long, rename (own commit); {n} rows read");
    let mut s = String::new();
    for (id, r) in &m {
        s += &serde_json::to_string(&serde_json::json!([
            id,
            r.region,
            r.amount as i64,
            r.ts,
            r.note,
            r.ratio
        ]))?;
        s.push('\n');
    }
    std::fs::write(c.out.join("evolve.jsonl"), s)?;

    println!("expiry and orphan files");
    let mut m = Model::new();
    let t = c.fresh("expire", false).await?;
    let mut t = c.append(&t, &ids(0, 500), 0, &mut m).await?;
    for v in 1..5 {
        t = cow(c, &t, &ids(0, 10 * v), &[], v, &mut m).await?;
    }
    let before = reachable(&t).await?;
    let tx = Transaction::new(&t);
    let ex = tx
        .expire_snapshots()
        .expire_older_than_ms(i64::MAX / 2)
        .retain_last(1);
    let t = ex.apply(tx)?.commit(c.cat()).await?;
    let after = reachable(&t).await?;
    let gone: Vec<_> = before.difference(&after).cloned().collect();
    ensure!(t.metadata().snapshots().len() == 1, "snapshots left");
    let mut still = 0;
    for g in &gone {
        still += usize::from(t.file_io().exists(g).await?);
    }
    println!(
        "  ok  expired to 1 snapshot; {} files unreferenced, {still} of them still in storage (the action deletes none)",
        gone.len()
    );
    for g in &gone {
        t.file_io().delete(g).await?;
    }
    c.check(&t, &m).await?;

    println!("embedded SQLite catalog: register the table, upsert, race");
    let t = c
        .cat()
        .load_table(&TableIdent::from_strs([NS, "mor_pos_part"])?)
        .await?;
    let db = c.out.join("catalog.db");
    let _ = std::fs::remove_file(&db);
    let e = Embedded::open(db.to_str().context("path")?, t.file_io().clone())?;
    let id = TableIdent::from_strs(["emb", "moved"])?;
    e.register(&id, t.metadata_location_result()?)?;
    let a = e.load(&id).await?;
    let b = e.load(&id).await?;
    let rows = scan(&a).await?.len();
    let mk = |t: Table| async move {
        let mut ch = Change::new(Operation::Append);
        ch.add_data = write(&t, batch(&[(90_000, row(90_000, 0))])?).await?;
        stage(&t, ch).await
    };
    let (sa, sb) = (mk(a.clone()).await?, mk(b.clone()).await?);
    ensure!(
        e.commit(&a, sa).await? == Outcome::Committed,
        "first commit refused"
    );
    ensure!(
        matches!(e.commit(&b, sb).await?, Outcome::Conflict(_)),
        "the second commit on one base was accepted"
    );
    let n = e.load(&id).await?;
    ensure!(
        scan(&n).await?.len() == rows + 1,
        "embedded commit lost rows"
    );
    println!(
        "  ok  registered {rows} rows without rewriting data, committed one, the racing commit was refused"
    );
    std::fs::write(
        c.out.join("embedded-metadata.txt"),
        n.metadata_location_result()?,
    )?;
    Ok(())
}

async fn reachable(t: &Table) -> Result<HashSet<String>> {
    let mut out = HashSet::new();
    for s in t.metadata().snapshots() {
        out.insert(s.manifest_list().to_string());
        for mf in t.manifest_list_reader(s).load().await?.consume_entries() {
            for e in t
                .manifest_reader()
                .read(&mf)
                .await?
                .entries()
                .iter()
                .filter(|e| e.is_alive())
            {
                out.insert(e.file_path().to_string());
            }
            out.insert(mf.manifest_path);
        }
    }
    Ok(out)
}

/// Cost of each write strategy: `n` rows in 8 files, then `k` rows spread over all of them upserted.
async fn perf(c: &Ctx, n: i64, k: i64) -> Result<()> {
    println!("upsert of {k} rows spread over a table of {n}");
    let step = n / k;
    let keys: Vec<i64> = (0..k).map(|i| i * step).collect();
    for how in ["cow", "pos", "eq", "rebuild"] {
        let t = c.fresh(&format!("perf_{how}"), false).await?;
        let mut m = Model::new();
        let mut files = vec![];
        for p in 0..8 {
            let rs: Vec<_> = (p * n / 8..(p + 1) * n / 8)
                .map(|i| (i, row(i, 0)))
                .collect();
            files.extend(write(&t, batch(&rs)?).await?);
        }
        let tx = Transaction::new(&t);
        let t = tx
            .fast_append()
            .add_data_files(files)
            .apply(tx)?
            .commit(c.cat())
            .await?;
        let upd: Vec<_> = keys.iter().map(|&i| (i, row(i, 1))).collect();
        let at = Instant::now();
        let t = match how {
            "cow" => cow(c, &t, &keys, &[], 1, &mut m).await?,
            "pos" => mor(c, &t, &upd, &[], &mut m).await?,
            "eq" => {
                let mut ch = Change::new(Operation::Overwrite);
                ch.add_deletes = equality_deletes(&t, &batch(&upd)?).await?;
                ch.add_data = write(&t, batch(&upd)?).await?;
                c.apply(&t, ch).await?
            }
            _ => {
                let rs: Vec<_> = (0..n)
                    .map(|i| (i, row(i, i64::from(i % step == 0 && i / step < k))))
                    .collect();
                let mut ch = Change::new(Operation::Overwrite);
                ch.add_data = write(&t, batch(&rs)?).await?;
                ch.remove = live(&t).await?.0.into_keys().collect();
                c.apply(&t, ch).await?
            }
        };
        let w = at.elapsed();
        let at = Instant::now();
        let rows = scan(&t).await?;
        let updated = rows.iter().filter(|r| r.1.ts == row(r.0, 1).ts).count() as i64;
        ensure!(
            rows.len() as i64 == n && updated == k,
            "{how}: {} rows, {updated} updated",
            rows.len()
        );
        println!(
            "  {how:<8} write {:>6.2} s   read after {:>6.2} s",
            w.as_secs_f64(),
            at.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let out = std::path::PathBuf::from(
        args.get(2)
            .context("usage: native-engine-spike cases|perf <out-dir>")?,
    );
    std::fs::create_dir_all(&out)?;
    let c = Ctx {
        rest: Rest::open().await?,
        out,
    };
    let ns = NamespaceIdent::new(NS.into());
    if !c.cat().namespace_exists(&ns).await? {
        c.cat().create_namespace(&ns, HashMap::new()).await?;
    }
    let _ = s3_props();
    match args[1].as_str() {
        "cases" => cases(&c).await,
        // A table another engine wrote, as iceberg-rust reads it.
        "read" => {
            let t = c
                .cat()
                .load_table(&TableIdent::from_strs([
                    NS,
                    args.get(3).context("table")?.as_str(),
                ])?)
                .await?;
            let m: Model = scan(&t).await?.into_iter().map(|r| (r.0, r.1)).collect();
            c.check(&t, &m).await
        }
        "perf" => perf(&c, 2_000_000, 20_000).await,
        o => bail!("unknown command {o}"),
    }
}
