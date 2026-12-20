//! What dbt-trino 1.11 does with a model's query, on the native engine: `table`, `incremental` and
//! snapshots (history), each in one snapshot of the table.

use crate::project::{Kind, Node, quoted};
use anyhow::{Context, Result, bail, ensure};
use datafusion::arrow::array::RecordBatch;
use datafusion::arrow::datatypes::SchemaRef;
use datafusion::catalog::{MemTable, TableProvider};
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::prelude::{DataFrame, ParquetReadOptions, SessionContext};
use ekos_lakehouse_engine::rewrite::{Rewrite, SOURCE, TARGET, rewrite};
use ekos_lakehouse_engine::schema;
use ekos_lakehouse_engine::session::{Engine, columns};
use ekos_lakehouse_engine::write::{append, replace_as, schema_of};
use futures::StreamExt;
use iceberg::TableIdent;
use iceberg::table::Table;
use std::sync::Arc;

/// What a build did.
#[derive(Debug, Clone, Default)]
pub struct Built {
    pub rows: u64,
    /// `replace`, `append`, `merge_on_read`, …
    pub how: String,
    pub reason: String,
    pub snapshot_id: Option<i64>,
}

pub fn ident(n: &Node) -> Result<TableIdent> {
    let (s, a) = (n.schema.to_lowercase(), n.alias.to_lowercase());
    Ok(TableIdent::from_strs([s.as_str(), a.as_str()])?)
}

/// Whether the model's query is rendered for an existing table it adds to.
pub async fn adds(engine: &Engine, n: &Node, full_refresh: bool) -> Result<bool> {
    Ok(n.kind == Kind::Model
        && n.text("materialized") == Some("incremental")
        && !full(n, full_refresh)
        && engine.catalog.find(&ident(n)?).await?.is_some())
}

fn full(n: &Node, asked: bool) -> bool {
    n.config
        .get("full_refresh")
        .and_then(|v| v.as_bool())
        .unwrap_or(asked)
}

pub async fn build(engine: &Engine, n: &Node, sql: &str, adding: bool) -> Result<Built> {
    if n.kind == Kind::Snapshot {
        return history(engine, n, sql).await;
    }
    match n.text("materialized").unwrap_or("table") {
        // A view has no place in an Iceberg catalog here. Its rows are those of this run.
        "table" | "view" => table(engine, n, sql).await,
        "incremental" if !adding => table(engine, n, sql).await,
        "incremental" => incremental(engine, n, sql).await,
        m => bail!("the materialization `{m}` is not supported"),
    }
}

/// The table named, made with the query's columns when it is not there.
async fn target(engine: &Engine, n: &Node, s: &SchemaRef) -> Result<(Table, bool)> {
    let id = ident(n)?;
    if let Some(t) = engine.catalog.find(&id).await? {
        return Ok((t, true));
    }
    Ok((
        engine.catalog.create(&id, schema_of(s)?, None).await?,
        false,
    ))
}

async fn table(engine: &Engine, n: &Node, sql: &str) -> Result<Built> {
    let df = engine.query(sql).await?;
    let s = columns(&df).await?;
    let (t, there) = target(engine, n, &s).await?;
    let w = replace_as(
        engine.catalog.as_ref(),
        &t,
        Some(&schema_of(&s)?),
        df.execute_stream().await?,
    )
    .await?;
    Ok(Built {
        rows: w.rows,
        how: if there { "replace" } else { "create" }.into(),
        reason: String::new(),
        snapshot_id: w.snapshot_id,
    })
}

/// Past this a query's rows wait in a file.
const IN_MEMORY: usize = 64 << 20;

/// A query's rows, kept: a merge reads them twice, and the query may not give the same ones again.
struct Kept {
    table: Arc<dyn TableProvider>,
    schema: SchemaRef,
    _file: Option<tempfile::TempDir>,
}

async fn keep(df: DataFrame) -> Result<Kept> {
    let schema = columns(&df).await?;
    let mut rows = df.execute_stream().await?;
    let (mut held, mut size): (Vec<RecordBatch>, usize) = (vec![], 0);
    let mut file = None;
    while let Some(b) = rows.next().await {
        // The plan's columns may be told as never null where a value may be.
        let b = RecordBatch::try_new(nullable(&schema), b?.columns().to_vec())?;
        size += b.get_array_memory_size();
        held.push(b);
        if size > IN_MEMORY {
            if file.is_none() {
                let dir = tempfile::tempdir()?;
                let f = std::fs::File::create(dir.path().join("rows.parquet"))?;
                file = Some((dir, ArrowWriter::try_new(f, nullable(&schema), None)?));
            }
            if let Some((_, w)) = &mut file {
                for b in held.drain(..) {
                    w.write(&b)?;
                }
            }
            size = 0;
        }
    }
    let schema = nullable(&schema);
    let Some((dir, mut w)) = file else {
        let table = Arc::new(MemTable::try_new(schema.clone(), vec![held])?);
        return Ok(Kept {
            table,
            schema,
            _file: None,
        });
    };
    for b in held {
        w.write(&b)?;
    }
    w.close()?;
    let path = dir.path().join("rows.parquet");
    let o = ParquetReadOptions::default().schema(&schema);
    let path = path.to_str().context("a temporary file's name")?;
    let df = SessionContext::new().read_parquet(path, o).await?;
    Ok(Kept {
        table: df.into_view(),
        schema,
        _file: Some(dir),
    })
}

fn nullable(s: &SchemaRef) -> SchemaRef {
    let f: Vec<_> = s
        .fields()
        .iter()
        .map(|f| f.as_ref().clone().with_nullable(true))
        .collect();
    Arc::new(datafusion::arrow::datatypes::Schema::new(f))
}

fn names(t: &Table) -> Vec<String> {
    let s = t.metadata().current_schema();
    s.as_struct()
        .fields()
        .iter()
        .map(|f| f.name.clone())
        .collect()
}

fn on(keys: &[String]) -> String {
    let k: Vec<String> = keys
        .iter()
        .map(|k| format!("t.{0} = s.{0}", quoted(k)))
        .collect();
    k.join(" AND ")
}

async fn incremental(engine: &Engine, n: &Node, sql: &str) -> Result<Built> {
    if let Some(o) = n.text("on_schema_change") {
        ensure!(o == "ignore", "`on_schema_change: {o}` is not supported");
    }
    let (id, keys) = (ident(n)?, n.names("unique_key")?);
    let t = engine.catalog.load(&id).await?;
    let has = names(&t);
    // The table's columns, each taken from the query: dbt leaves out a column the table lacks.
    let mine: Vec<String> = has.iter().map(|c| quoted(c)).collect();
    // dbt-trino's default is to append, with a key or without one.
    let strategy = n.text("incremental_strategy").unwrap_or("append");
    if matches!(strategy, "append" | "default") || keys.is_empty() {
        ensure!(
            matches!(strategy, "append" | "default" | "merge" | "delete+insert"),
            "the incremental strategy `{strategy}` is not supported"
        );
        let df = engine
            .query(&format!("SELECT {} FROM ({sql}\n) AS q", mine.join(", ")))
            .await?;
        let w = append(engine.catalog.as_ref(), &t, df.execute_stream().await?).await?;
        return Ok(Built {
            rows: w.rows,
            how: "append".into(),
            reason: String::new(),
            snapshot_id: w.snapshot_id,
        });
    }
    let k = keep(engine.query(sql).await?).await?;
    for c in has.iter().chain(&keys) {
        ensure!(
            k.schema.field_with_name(&c.to_lowercase()).is_ok(),
            "the query has no column `{c}`, which the table has"
        );
    }
    let new = format!(
        "SELECT {}, CAST(NULL AS VARCHAR) AS _file, CAST(NULL AS BIGINT) AS _pos FROM {SOURCE} s",
        mine.iter()
            .map(|c| format!("s.{c} AS {c}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let on = on(&keys);
    let (rows, gone) = match strategy {
        "merge" => {
            let only = n.names("merge_update_columns")?;
            let except = n.names("merge_exclude_columns")?;
            ensure!(
                only.is_empty() || except.is_empty(),
                "`merge_update_columns` and `merge_exclude_columns` are there together"
            );
            let updated = |c: &String| {
                if only.is_empty() {
                    !except.contains(&c.to_lowercase())
                } else {
                    only.contains(&c.to_lowercase())
                }
            };
            let set: Vec<String> = has
                .iter()
                .map(|c| {
                    let q = quoted(c);
                    let from = if updated(c) { "s" } else { "t" };
                    format!("{from}.{q} AS {q}")
                })
                .collect();
            let rows = format!(
                "SELECT {}, t._file, t._pos FROM {TARGET} t JOIN {SOURCE} s ON {on} \
                 UNION ALL {new} LEFT ANTI JOIN {TARGET} t ON {on}",
                set.join(", ")
            );
            (rows, None)
        }
        "delete+insert" => {
            let gone =
                format!("SELECT t._file, t._pos FROM {TARGET} t LEFT SEMI JOIN {SOURCE} s ON {on}");
            (new, Some(gone))
        }
        s => bail!("the incremental strategy `{s}` is not supported"),
    };
    let r = Rewrite {
        rows: &rows,
        gone: gone.as_deref(),
        columns: None,
        strategy: None,
    };
    let r = rewrite(engine, &t, vec![("source", k.table.clone())], r).await?;
    Ok(Built {
        rows: r.replaced + r.added,
        how: r.strategy.name().into(),
        reason: format!("{}; {} added", r.reason, r.added),
        snapshot_id: r.written.snapshot_id,
    })
}

/// The columns dbt adds to a history table, in its order.
const VERSION: [&str; 4] = [
    "dbt_scd_id",
    "dbt_updated_at",
    "dbt_valid_from",
    "dbt_valid_to",
];

/// dbt's snapshot: one row for each version of a key, open (`dbt_valid_to` null) or closed.
async fn history(engine: &Engine, n: &Node, sql: &str) -> Result<Built> {
    let keys = n.names("unique_key")?;
    ensure!(!keys.is_empty(), "a snapshot needs a `unique_key`");
    let closes = match (
        n.text("hard_deletes"),
        n.config.get("invalidate_hard_deletes"),
    ) {
        (Some("invalidate"), _) | (None, Some(serde_json::Value::Bool(true))) => true,
        (None | Some("ignore"), _) => false,
        (Some(h), _) => bail!("`hard_deletes: {h}` is not supported"),
    };
    // One moment for the whole run, to the millisecond, as Trino's `current_timestamp`.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    let now = format!(
        "arrow_cast(CAST({} AS BIGINT), 'Timestamp(Microsecond, Some(\"+00:00\"))')",
        now.as_millis() * 1000
    );
    let strategy = n
        .text("strategy")
        .context("a snapshot needs a `strategy`")?;
    let by_time = match strategy {
        "timestamp" => true,
        "check" => false,
        s => bail!("the snapshot strategy `{s}` is not supported"),
    };
    let updated = match n.names("updated_at")?.as_slice() {
        [c] => format!("s.{}", quoted(c)),
        [] if by_time => bail!("the `timestamp` strategy needs `updated_at`"),
        _ => now.clone(),
    };
    let scd: Vec<String> = keys
        .iter()
        .map(|k| format!("s.{}", quoted(k)))
        .chain([updated.clone()])
        .map(|e| format!("coalesce(ekos_text({e}), '')"))
        .collect();
    // dbt-trino's hash: the MD5 of the key's texts and the moment's, with `|` between them.
    let scd = format!("md5({})", scd.join(" || '|' || "));
    let version = |valid_to: &str| {
        format!(
            "{scd} AS dbt_scd_id, {updated} AS dbt_updated_at, {updated} AS dbt_valid_from, {valid_to} AS dbt_valid_to"
        )
    };

    let k = keep(engine.query(sql).await?).await?;
    let mine: Vec<String> = k.schema.fields().iter().map(|f| f.name().clone()).collect();
    for c in &mine {
        ensure!(
            !VERSION.contains(&c.as_str()),
            "the query has a column `{c}`, which history adds"
        );
    }
    let id = ident(n)?;
    let Some(t) = engine.catalog.find(&id).await? else {
        let sql = format!(
            "SELECT s.*, {} FROM {SOURCE} s",
            version(&format!("nullif({updated}, {updated})"))
        );
        let df = engine
            .query_given(&sql, vec![("source", k.table.clone())])
            .await?;
        let s = columns(&df).await?;
        let (t, _) = target(engine, n, &s).await?;
        let w = append(engine.catalog.as_ref(), &t, df.execute_stream().await?).await?;
        return Ok(Built {
            rows: w.rows,
            how: "create".into(),
            reason: String::new(),
            snapshot_id: w.snapshot_id,
        });
    };

    let has = names(&t);
    let there = |c: &str| has.iter().any(|h| h.eq_ignore_ascii_case(c));
    for v in VERSION {
        ensure!(
            there(v),
            "{id} has no column `{v}`: it is not a history table"
        );
    }
    let changed = if by_time {
        format!("t.dbt_valid_from < {updated}")
    } else {
        let all = n.text("check_cols") == Some("all");
        let check = if all {
            mine.clone()
        } else {
            n.names("check_cols")?
        };
        ensure!(!check.is_empty(), "the `check` strategy needs `check_cols`");
        if check.iter().any(|c| !there(c)) {
            // dbt: a column the history does not have yet is a change of every row.
            "true".into()
        } else {
            let c: Vec<String> = check
                .iter()
                .map(|c| format!("t.{0} IS DISTINCT FROM s.{0}", quoted(c)))
                .collect();
            c.join(" OR ")
        }
    };
    // A column new in the query joins the table, empty in the versions before it.
    let wide = schema_of(&k.schema)?;
    let mut want: Vec<(String, iceberg::spec::Type)> = vec![];
    for f in t.metadata().current_schema().as_struct().fields() {
        want.push((f.name.clone(), (*f.field_type).clone()));
    }
    let before = want.len();
    for f in wide.as_struct().fields() {
        if !there(&f.name) {
            want.push((f.name.clone(), (*f.field_type).clone()));
        }
    }
    let columns = match want.len() > before {
        true => schema::next(&t, &schema::of(&want)?)?,
        false => None,
    };
    let on = on(&keys);
    let key = quoted(&keys[0]);
    // The version before: its own values, with an end.
    let old = |end: &str| -> String {
        let c: Vec<String> = want
            .iter()
            .map(|(c, _)| match c.as_str() {
                "dbt_valid_to" => format!("{end} AS dbt_valid_to"),
                c if there(c) => format!("t.{0} AS {0}", quoted(c)),
                c => format!("NULL AS {}", quoted(c)),
            })
            .collect();
        format!("SELECT {}, t._file, t._pos FROM {TARGET} t", c.join(", "))
    };
    let new: Vec<String> = want
        .iter()
        .map(|(c, _)| match c.as_str() {
            "dbt_scd_id" => format!("{scd} AS dbt_scd_id"),
            "dbt_updated_at" | "dbt_valid_from" => format!("{updated} AS {c}"),
            c if mine.iter().any(|m| m.eq_ignore_ascii_case(c)) => {
                format!("s.{0} AS {0}", quoted(c))
            }
            c => format!("NULL AS {}", quoted(c)),
        })
        .collect();
    let mut rows = format!(
        "{} JOIN {SOURCE} s ON {on} WHERE t.dbt_valid_to IS NULL AND ({changed}) UNION ALL \
         SELECT * FROM (SELECT {}, CAST(NULL AS VARCHAR) AS _file, CAST(NULL AS BIGINT) AS _pos FROM {SOURCE} s \
         LEFT JOIN (SELECT * FROM {TARGET} WHERE dbt_valid_to IS NULL) t ON {on} \
         WHERE t.{key} IS NULL OR ({changed})) AS i \
         WHERE NOT EXISTS (SELECT 1 FROM {TARGET} d WHERE d.dbt_scd_id = i.dbt_scd_id)",
        old(&updated),
        new.join(", ")
    );
    if closes {
        rows += &format!(
            " UNION ALL {} LEFT ANTI JOIN {SOURCE} s ON {on} WHERE t.dbt_valid_to IS NULL",
            old(&now)
        );
    }
    let r = Rewrite {
        rows: &rows,
        gone: None,
        columns,
        strategy: None,
    };
    let r = rewrite(engine, &t, vec![("source", k.table.clone())], r).await?;
    Ok(Built {
        rows: r.replaced + r.added,
        how: r.strategy.name().into(),
        reason: format!("{}; {} added", r.reason, r.added),
        snapshot_id: r.written.snapshot_id,
    })
}
