//! The relational IR (RFC 0202).

use crate::Connection;
use ekos_lakehouse_etl_expr::{Expr, Fidelity, KType};
use serde::{Deserialize, Serialize};

/// One field of a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub ty: KType,
    #[serde(default = "minus_one")]
    pub length: i32,
    #[serde(default = "minus_one")]
    pub precision: i32,
}

fn minus_one() -> i32 {
    -1
}

impl Field {
    pub fn new(name: &str, ty: KType) -> Field {
        Field {
            name: name.to_string(),
            ty,
            length: -1,
            precision: -1,
        }
    }
}

/// Where a node's index sits in [`Ir::nodes`].
pub type NodeId = usize;

/// A table a source reads or a sink writes, as the Kettle step names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRef {
    pub connection: Option<Connection>,
    pub schema: Option<String>,
    pub table: String,
}

/// What a Table input reads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceQuery {
    /// The step's SQL after variable substitution, in the connection's dialect, with the
    /// tables it reads.
    Sql {
        text: String,
        tables: Vec<TableRef>,
        /// Table input's row limit (0 in Kettle means none).
        limit: Option<u64>,
        /// Run-time values the text holds as holes `{{<source>}}` (EKOS RFC 0285).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        vars: Vec<ekos_lakehouse_etl_expr::RunValue>,
    },
    /// A file as landed in the lakehouse (EKOS RFC 0279): one text column per field the step
    /// declares, plus `ekos_file` and `ekos_line`, converted to the step's types by each field's
    /// expression.
    File(FileSource),
}

/// The columns every landed file has besides its fields: the file's path, and its line or record
/// number from 1 (EKOS RFC 0279 §1).
pub const LANDED_FILE: &str = "ekos_file";
pub const LANDED_LINE: &str = "ekos_line";

/// How a file is laid out, for whoever lands it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFormat {
    Delimited,
    Fixed,
    Excel,
    Json,
    Xml,
    /// One row per file a mask matches (Kettle's Get file names).
    FileNames,
}

/// One field of a landed file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileField {
    pub name: String,
    /// Where the landing reads it: a JSON or XML path, `position:length` for a fixed-width file;
    /// empty for a delimited column (its order).
    pub source: String,
    /// The field's value over the landed text columns (Kettle's conversion, trim, null-if).
    pub expr: Expr,
}

/// A file a step reads (EKOS RFC 0279).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileSource {
    /// The landed table: a slug of the file's base name (or its mask).
    pub name: String,
    /// The path or mask as the step writes it, static variables resolved.
    pub path: String,
    pub format: FileFormat,
    /// The landing spec: separator, enclosure, header lines, encoding, sheet, loop path, …
    pub options: std::collections::BTreeMap<String, String>,
    pub fields: Vec<FileField>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinKind {
    Inner,
    Left,
    Right,
    Full,
    Cross,
}

/// One value a lookup returns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookupValue {
    /// The field in the lookup stream or table.
    pub name: String,
    /// Its name in the output.
    pub rename: String,
    /// Used when no row matches (not when the matched value is null).
    pub default: Option<Expr>,
    pub ty: KType,
}

/// An aggregate of a Group by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agg {
    pub name: String,
    /// `sum`, `avg`, `min`, `max`, `count`, `count_distinct`, `count_all`, `string_agg`,
    /// `first`, `last`, `stddev`, `median`, `percentile`.
    pub func: String,
    pub subject: Option<String>,
    /// The percentile (0–100) or the separator of a concatenation.
    pub arg: Option<String>,
    pub ty: KType,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKey {
    pub field: String,
    pub ascending: bool,
    pub case_sensitive: bool,
}

/// A window value: Add sequence, Analytic query.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "fn", rename_all = "snake_case")]
pub enum WindowFn {
    /// `start + (row_number() - 1) * increment`.
    Sequence {
        start: i64,
        increment: i64,
    },
    Lag {
        subject: String,
        offset: i64,
    },
    Lead {
        subject: String,
        offset: i64,
    },
}

/// How a sink writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SinkMode {
    /// Table output: insert every row (truncate first when asked).
    Insert,
    /// Insert / update: update matching rows, insert the rest.
    Upsert,
    /// Update: update matching rows only.
    Update,
    /// Delete matching rows.
    Delete,
    /// Dimension lookup/update with update on: a slowly changing dimension.
    Dimension,
    /// Combination lookup/update: a junk dimension keyed by its natural fields.
    Combination,
}

/// A slowly changing dimension's bookkeeping columns (Dimension lookup/update).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scd {
    pub technical_key: String,
    pub version: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    /// Per field: `insert` (type 2, new version), `update` / `punch_through` (type 1).
    pub field_modes: Vec<(String, String)>,
    /// The dimension's date range (`min_year`, `max_year`): a key's first version starts at
    /// `min_year`-01-01 00:00:00 and an open version ends at `max_year`-12-31 23:59:59.999
    /// (EKOS RFC 0282: measured on PDI 9.4).
    #[serde(default = "default_min_year")]
    pub min_year: i32,
    #[serde(default = "default_max_year")]
    pub max_year: i32,
    /// `use_start_date_alternative`: the first version starts at another date than `min_year`.
    #[serde(default)]
    pub start_date_alternative: bool,
}

fn default_min_year() -> i32 {
    1900
}

fn default_max_year() -> i32 {
    2199
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sink {
    pub mode: SinkMode,
    pub target: TableRef,
    /// `(stream field, table column)` written.
    pub columns: Vec<(String, String)>,
    /// `(stream field, table column)` matched on.
    pub keys: Vec<(String, String)>,
    pub truncate: bool,
    pub scd: Option<Scd>,
}

/// What a node does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Source {
        query: SourceQuery,
    },
    /// Inline rows (Data grid).
    Values {
        rows: Vec<Vec<Expr>>,
    },
    /// One row repeated `count` times (Generate rows).
    Generate {
        row: Vec<Expr>,
        count: u64,
    },
    /// The output is exactly these fields, in order.
    Project {
        items: Vec<(String, Expr)>,
    },
    Filter {
        predicate: Expr,
    },
    /// Inputs `[left, right]`; output is left's fields then right's.
    Join {
        kind: JoinKind,
        keys: Vec<(String, String)>,
        condition: Option<Expr>,
    },
    /// Inputs `[main]` with `table`, or `[main, lookup stream]`: a left join that returns at
    /// most one lookup row per main row.
    Lookup {
        table: Option<TableRef>,
        keys: Vec<(String, String)>,
        values: Vec<LookupValue>,
        /// A slowly changing dimension read as of a date: `(stream date field — current time
        /// when `None`, valid-from column, valid-to column)`.
        valid_at: Option<(Option<String>, String, String)>,
        /// Drop main rows with no match (Database lookup "do not pass the row").
        inner: bool,
    },
    Aggregate {
        group_by: Vec<String>,
        aggs: Vec<Agg>,
    },
    /// Appends window values to every row.
    Window {
        partition: Vec<String>,
        order: Vec<SortKey>,
        items: Vec<(String, WindowFn)>,
    },
    /// One row per distinct `keys` (all fields when empty), optionally with a count.
    Distinct {
        keys: Vec<String>,
        count: Option<String>,
    },
    Sort {
        keys: Vec<SortKey>,
    },
    Union,
    /// Fails the run when any row reaches it (Abort): a test, not a model.
    Assert {
        message: String,
    },
    Sink {
        sink: Sink,
    },
    /// A SQL statement run from a trigger rather than on rows (Talend `tDBRow`, EKOS RFC 0267
    /// phase 2): its verb (`UPDATE`, `DELETE`, `INSERT`, `MERGE`, `TRUNCATE`), the table it
    /// changes, the tables it reads, and for `UPDATE` / `DELETE` its lowered `SET` and `WHERE`.
    /// `sql` is the folded text in the source engine's dialect. No inputs.
    Statement {
        verb: String,
        target: Option<TableRef>,
        reads: Vec<TableRef>,
        set: Vec<(String, Expr)>,
        predicate: Option<Expr>,
        sql: String,
    },
    Gap {
        reason: String,
    },
    /// EKOS RFC 0286: each input row becomes zero or more rows, one per element of an array
    /// computed from it (`fields` = one name), or one per fixed row of expressions over it
    /// (`fields` = the row's names). The output is the input's fields (a field named like an
    /// unnested one is replaced in place) then the unnested fields, then the 1-based `ordinal`.
    /// With `keep_empty`, an input row whose array is empty or null is kept, its fields null.
    Unnest {
        source: UnnestSource,
        fields: Vec<String>,
        ordinal: Option<String>,
        keep_empty: bool,
    },
    /// EKOS RFC 0285: run-time plumbing mapped to the orchestrator (a context load, a variable
    /// set, a wait): no rows of its own, and nothing reads it as data. `became` says what it is
    /// now, for the reviewer and the orchestration manifest.
    Orchestration {
        became: String,
    },
}

/// What an [`Op::Unnest`] expands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnnestSource {
    /// An array expression over the input row (`split(…)`, a JSON array): one field per element.
    Array(Expr),
    /// The same rows for every input row, each of expressions over it (Row normaliser).
    Rows(Vec<Vec<Expr>>),
}

/// One node: the step it came from, its inputs, output schema and fidelity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelNode {
    pub id: NodeId,
    /// The step's name (inlined sub-transformation steps are `mapping/step`).
    pub step: String,
    pub step_type: String,
    /// For a routed output (Filter rows, Switch/case): the step it feeds.
    pub branch: Option<String>,
    pub op: Op,
    pub inputs: Vec<NodeId>,
    pub schema: Vec<Field>,
    pub fidelity: Fidelity,
    pub notes: Vec<String>,
    /// The step's source line, for evidence.
    pub line: u32,
}

impl RelNode {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.schema.iter().find(|f| f.name == name)
    }

    pub fn is_gap(&self) -> bool {
        matches!(self.op, Op::Gap { .. })
    }
}

/// The IR of one transformation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ir {
    pub transformation: String,
    pub nodes: Vec<RelNode>,
}

impl Ir {
    pub fn node(&self, id: NodeId) -> &RelNode {
        &self.nodes[id]
    }

    /// Nodes no other node reads.
    pub fn leaves(&self) -> Vec<NodeId> {
        let used: std::collections::BTreeSet<NodeId> = self
            .nodes
            .iter()
            .flat_map(|n| n.inputs.iter().copied())
            .collect();
        self.nodes
            .iter()
            .map(|n| n.id)
            .filter(|id| !used.contains(id))
            .collect()
    }

    /// Every node `id` depends on, itself included.
    pub fn upstream(&self, id: NodeId) -> Vec<NodeId> {
        let mut seen = vec![id];
        let mut i = 0;
        while i < seen.len() {
            for &up in &self.nodes[seen[i]].inputs {
                if !seen.contains(&up) {
                    seen.push(up);
                }
            }
            i += 1;
        }
        seen
    }

    /// Per fidelity, how many nodes (one per step and branch).
    pub fn fidelity_counts(&self) -> std::collections::BTreeMap<Fidelity, usize> {
        let mut m = std::collections::BTreeMap::new();
        for n in &self.nodes {
            *m.entry(n.fidelity).or_default() += 1;
        }
        m
    }
}

/// RFC 0205: SQL a model drafted for a code step and the translator checked.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Draft {
    /// `(output field, Trino expression over the step's input fields)`.
    pub columns: Vec<(String, String)>,
    /// Rows kept, when the step drops some.
    pub keep_when: Option<String>,
    /// The model that drafted it.
    pub model: String,
}

/// What a build may use beyond the package: decompiled plugin code (RFC 0203) and drafts
/// (RFC 0205), the latter keyed by `(transformation path, step name)`.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    pub plugin_code: std::collections::BTreeMap<String, String>,
    pub drafts: std::collections::BTreeMap<(String, String), Draft>,
}
