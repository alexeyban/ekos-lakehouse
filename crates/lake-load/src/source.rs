//! The source's side of a load: ekos-cdc's readers, on a thread of their own, behind a bounded queue.

use crate::{Marks, watermark};
use anyhow::{Context, Result};
use cdc_arrow::Row as Cells;
use cdc_arrow::event::Fields;
use cdc_core::config::Config;
use cdc_core::envelope::TableDef;
use cdc_core::read::{ReadRequest, Row, RowSink};
use cdc_core::schema::Schema as Connect;
use datafusion::arrow::array::RecordBatch;
use datafusion::error::DataFusionError;
use datafusion::physical_plan::SendableRecordBatchStream;
use datafusion::physical_plan::stream::RecordBatchStreamAdapter;
use iceberg::spec::Schema;
use std::sync::Arc;
use tokio::sync::mpsc::{Sender, channel};

/// A text no source holds: ekos-cdc's readers never leave a value out, as a change event may.
const NOTHING: &str = "\u{0}ekos-no-placeholder\u{0}";

/// Where rows come from.
pub trait TableSource: Send + Sync {
    /// Reads into `sink`, blocking.
    fn read(&self, req: &ReadRequest, sink: &mut dyn RowSink) -> Result<u64>;
    /// `column >= value` in the source's SQL; `source_type` is the column's type there.
    fn at_or_after(&self, column: &str, source_type: &str, v: watermark::Value) -> Result<String>;
}

/// A database, by an ekos-cdc configuration.
pub struct Cdc(pub Config);

impl TableSource for Cdc {
    fn read(&self, req: &ReadRequest, sink: &mut dyn RowSink) -> Result<u64> {
        cdc_read::read(&self.0, req, sink)
    }
    fn at_or_after(&self, column: &str, source_type: &str, v: watermark::Value) -> Result<String> {
        watermark::condition(&self.0.require("connector.class")?, column, source_type, v)
    }
}

enum Sent {
    Rows(RecordBatch),
    /// The whole table was read. A queue that closes without it means the reader died.
    End,
}

struct Batches {
    to: Sender<Result<Sent>>,
    schema: Schema,
    fields: Option<Arc<Fields>>,
    marks: Marks,
    /// Columns whose trailing spaces go, by name, and then by place in the rows.
    unpad: Vec<String>,
    unpad_at: Vec<usize>,
}

impl RowSink for Batches {
    fn table(&mut self, t: &TableDef) -> Result<()> {
        let row = t
            .columns
            .iter()
            .fold(Connect::strct(), |s, c| s.field(&c.name, c.schema.clone()));
        self.fields = Some(Arc::new(Fields::of(&row.to_json(None))?));
        self.unpad_at = t
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| self.unpad.iter().any(|u| u.eq_ignore_ascii_case(&c.name)))
            .map(|(i, _)| i)
            .collect();
        Ok(())
    }

    fn rows(&mut self, rows: Vec<Row>) -> Result<()> {
        let fields = self.fields.clone().context("rows before their table")?;
        let unpad = |mut values: Row| {
            for &i in &self.unpad_at {
                if let Some(serde_json::Value::String(v)) = values.get_mut(i) {
                    v.truncate(v.trim_end_matches(' ').len());
                }
            }
            values
        };
        let cells: Vec<Cells> = rows
            .into_iter()
            .map(unpad)
            .map(|values| Cells {
                fields: fields.clone(),
                values,
                op: self.marks.op,
                lsn: self.marks.run.lsn.clone(),
                loaded_at: self.marks.loaded_at,
                run_id: self.marks.run.id.clone(),
            })
            .collect();
        let b = cdc_arrow::arrow::batch(&self.schema, &cells, NOTHING)?;
        // Closed when the writer failed: the read stops too.
        // PostgreSQL's and SQL Server's readers call this from a runtime of their own, where tokio's
        // blocking send panics. `unconstrained`: inside one task its budget would never be renewed.
        let sent = tokio::task::unconstrained(self.to.send(Ok(Sent::Rows(b))));
        futures::executor::block_on(sent).map_err(|_| anyhow::anyhow!("the load stopped"))
    }
}

/// The table's rows in `schema`'s types, read while they are written. The stream fails when the read
/// does, so nothing is committed. The columns in `unpad` lose their trailing spaces.
pub(crate) fn stream(
    source: Arc<dyn TableSource>,
    req: ReadRequest,
    schema: &Schema,
    marks: Marks,
    unpad: Vec<String>,
) -> Result<SendableRecordBatchStream> {
    let arrow = Arc::new(iceberg::arrow::schema_to_arrow_schema(schema)?);
    let (to, from) = channel(4);
    let mut sink = Batches {
        to: to.clone(),
        schema: schema.clone(),
        fields: None,
        marks,
        unpad,
        unpad_at: vec![],
    };
    let name = format!("{}.{}", req.schema, req.table);
    // Not a runtime's blocking task: a reader may start a runtime of its own.
    std::thread::Builder::new()
        .name(format!("read {name}"))
        .spawn(move || {
            let r = source.read(&req, &mut sink).map(|_| Sent::End);
            let _ = to.blocking_send(r.with_context(|| format!("read {name}")));
        })?;
    let fail = |e: anyhow::Error| DataFusionError::External(e.into());
    let rows = futures::stream::unfold(Some(from), move |from| async move {
        let mut from = from?;
        match from.recv().await {
            Some(Ok(Sent::Rows(b))) => Some((Ok(b), Some(from))),
            Some(Ok(Sent::End)) => None,
            Some(Err(e)) => Some((Err(fail(e)), None)),
            None => Some((
                Err(fail(anyhow::anyhow!(
                    "the reader ended before the table did"
                ))),
                None,
            )),
        }
    });
    Ok(Box::pin(RecordBatchStreamAdapter::new(arrow, rows)))
}
