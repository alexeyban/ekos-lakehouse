//! Generated test data (EKOS RFC 0281 §5): input rows built from the relational IR so that every filter is
//! seen on both sides of its boundary, every join and lookup both hits and misses, every key used for
//! grouping is duplicated, and every column meets the known traps of its type. Deterministic: no random
//! numbers; the same IR gives the same rows in the same order.
//!
//! One base row per source (the same typical value per type in every source, so base rows join with
//! each other), then one row per probe that changes only the columns the probe is about.

use std::collections::BTreeMap;

use ekos_lakehouse_etl_expr::{BinOp, Expr, KType, Lit};
use ekos_lakehouse_etl_rel::{Field, Ir, NodeId, Op, SourceQuery, TableRef};
use serde::{Deserialize, Serialize};
use sqlparser::ast::{SelectItem, SetExpr, Statement};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;

use crate::compare::Row;

/// A source table or file, as the IR names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SourceId {
    /// `files` for a Talend file, `file` for a Pentaho file, else the table's schema.
    pub schema: Option<String>,
    pub table: String,
}

impl std::fmt::Display for SourceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.schema {
            Some(s) => write!(f, "{s}.{}", self.table),
            None => write!(f, "{}", self.table),
        }
    }
}

/// One source's generated rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GenSource {
    pub source: SourceId,
    pub columns: Vec<Field>,
    pub rows: Vec<Row>,
    /// Why each row exists, by row.
    pub purposes: Vec<String>,
}

/// An IR fact no row could be built for, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Untraced {
    pub transformation: String,
    pub step: String,
    pub fact: String,
    pub why: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Dataset {
    pub sources: Vec<GenSource>,
    pub untraced: Vec<Untraced>,
    /// Probes the row cap cut, by source.
    pub cut: Vec<(SourceId, String)>,
}

#[derive(Debug, Clone)]
pub struct GenOptions {
    /// At most this many rows per source.
    pub max_rows: usize,
    /// Timestamp columns that can hold only a date (a file column whose pattern has no time):
    /// generated as dates.
    pub date_only: Vec<(SourceId, String)>,
    /// A column's type as the source database declares it, over what the IR guessed (EKOS RFC
    /// 0282: a translation planned without the database's catalog types a `bigint` money column
    /// as a decimal, and a generated `1.5` is then refused by the table).
    pub types: Vec<(SourceId, String, KType)>,
    /// Columns the job's own schema declares not nullable (EKOS RFC 0284: oVirt's
    /// `storage_domain_type`, a Java `Short`): no null is generated for them. The source cannot
    /// hold one, and the job dies unboxing it, so the trap would test nothing the translation does.
    pub not_null: Vec<(SourceId, String)>,
}

impl Default for GenOptions {
    fn default() -> Self {
        GenOptions {
            max_rows: 500,
            date_only: Vec::new(),
            types: Vec::new(),
            not_null: Vec::new(),
        }
    }
}

/// A column of a source.
type ColRef = (SourceId, String);

/// The values one probe sets in one source's row: `(column, value)`.
type Changes = Vec<(String, Option<String>)>;

/// A join's keys `(left, right)` and the lookup table they read, when it is one.
type JoinKeys = (Vec<(String, String)>, Option<SourceId>);

/// One probe: the changes to make, per source (each source gets one row), and its purpose.
struct Probe {
    changes: Vec<(SourceId, Changes)>,
    purpose: String,
    /// A row that must be there twice (a second lookup row with the same key): never merged with
    /// an identical row.
    repeat: bool,
}

/// Rows for every source the IRs read.
pub fn generate(irs: &[Ir], options: &GenOptions) -> Dataset {
    let mut columns: BTreeMap<SourceId, Vec<Field>> = BTreeMap::new();
    let mut order: Vec<SourceId> = Vec::new();
    let mut untraced = Vec::new();
    for ir in irs {
        for n in &ir.nodes {
            match source_of(n) {
                Ok(Some((sid, fields))) => match columns.entry(sid.clone()) {
                    std::collections::btree_map::Entry::Vacant(e) => {
                        order.push(sid);
                        e.insert(fields);
                    }
                    // A table read by several queries (EKOS RFC 0282: SICONV reads its ODS table
                    // with a different select list in each transformation): every column any of
                    // them reads.
                    std::collections::btree_map::Entry::Occupied(mut e) => {
                        for f in fields {
                            if !e.get().iter().any(|x| x.name == f.name) {
                                e.get_mut().push(f);
                            }
                        }
                    }
                },
                Ok(None) => {}
                Err(why) => untraced.push(Untraced {
                    transformation: ir.transformation.clone(),
                    step: n.step.clone(),
                    fact: "source".into(),
                    why,
                }),
            }
            if let Op::Lookup {
                table: Some(t),
                keys,
                values,
                ..
            } = &n.op
            {
                let sid = table_id(t);
                if let std::collections::btree_map::Entry::Vacant(e) = columns.entry(sid.clone()) {
                    let mut fs: Vec<Field> = keys
                        .iter()
                        .map(|(_, r)| Field::new(r, KType::Unknown))
                        .collect();
                    fs.extend(values.iter().map(|v| Field::new(&v.name, v.ty)));
                    order.push(sid);
                    e.insert(fs);
                }
            }
        }
    }
    for (sid, col, ty) in &options.types {
        for f in columns.get_mut(sid).into_iter().flatten() {
            if f.name.eq_ignore_ascii_case(col) {
                f.ty = *ty;
            }
        }
    }
    for (sid, col) in &options.date_only {
        for f in columns.get_mut(sid).into_iter().flatten() {
            if f.name == *col && f.ty == KType::Timestamp {
                f.ty = KType::Date;
            }
        }
    }
    let mut probes: Vec<Probe> = Vec::new();
    for ir in irs {
        facts(ir, &columns, &mut probes, &mut untraced);
    }
    for sid in &order {
        for f in &columns[sid] {
            let not_null = options
                .not_null
                .iter()
                .any(|(s, c)| s == sid && c.eq_ignore_ascii_case(&f.name));
            for (value, why) in traps(f) {
                if value.is_none() && not_null {
                    continue;
                }
                probes.push(Probe {
                    changes: vec![(sid.clone(), vec![(f.name.clone(), value)])],
                    purpose: format!("{sid}.{}: {why}", f.name),
                    repeat: false,
                });
            }
        }
    }
    let mut out = Dataset {
        untraced,
        ..Default::default()
    };
    for sid in order {
        let cols = columns.remove(&sid).unwrap_or_default();
        let base: Row = cols.iter().map(base_value).collect();
        let mut rows = vec![base.clone()];
        let mut purposes = vec!["base row".to_string()];
        // An identical row is one row with every purpose it serves.
        let mut index: BTreeMap<Row, usize> = BTreeMap::from([(base.clone(), 0)]);
        for p in &probes {
            for (s, changes) in &p.changes {
                if *s != sid {
                    continue;
                }
                let mut r = base.clone();
                for (c, v) in changes {
                    if let Some(i) = cols.iter().position(|f| f.name == *c) {
                        r[i] = v.clone();
                    }
                }
                if !p.repeat
                    && let Some(i) = index.get(&r)
                {
                    purposes[*i].push_str("; ");
                    purposes[*i].push_str(&p.purpose);
                    continue;
                }
                if rows.len() >= options.max_rows {
                    out.cut.push((sid.clone(), p.purpose.clone()));
                    continue;
                }
                index.entry(r.clone()).or_insert(rows.len());
                rows.push(r);
                purposes.push(p.purpose.clone());
            }
        }
        out.sources.push(GenSource {
            source: sid,
            columns: cols,
            rows,
            purposes,
        });
    }
    out
}

fn table_id(t: &TableRef) -> SourceId {
    SourceId {
        schema: t.schema.clone(),
        table: t.table.clone(),
    }
}

/// The source a node reads and its columns; `Err` when it reads a source whose columns cannot be
/// told from the query.
fn source_of(
    n: &ekos_lakehouse_etl_rel::RelNode,
) -> Result<Option<(SourceId, Vec<Field>)>, String> {
    let Op::Source { query } = &n.op else {
        return Ok(None);
    };
    match query {
        SourceQuery::File(f) => Ok(Some((
            SourceId {
                schema: Some("file".into()),
                table: f.name.clone(),
            },
            n.schema.clone(),
        ))),
        SourceQuery::Sql { text, tables, .. } => {
            let [t] = tables.as_slice() else {
                return Err(format!("reads {} tables", tables.len()));
            };
            // A Talend file is landed under `files` and its node's schema is the file's columns.
            if t.schema.as_deref() == Some("files") || plain_select(text, &n.schema) {
                Ok(Some((table_id(t), n.schema.clone())))
            } else {
                Err("its query's select list is not the plain columns of one table".into())
            }
        }
    }
}

/// Whether `sql` is `SELECT c1, c2, … FROM t [WHERE …]` naming exactly the node's fields, in order
/// (the `WHERE` is not turned into probes).
fn plain_select(sql: &str, fields: &[Field]) -> bool {
    let Ok(stmts) = Parser::parse_sql(&GenericDialect {}, sql) else {
        return false;
    };
    let [Statement::Query(q)] = stmts.as_slice() else {
        return false;
    };
    let SetExpr::Select(s) = q.body.as_ref() else {
        return false;
    };
    if s.from.len() != 1 || !s.from[0].joins.is_empty() {
        return false;
    }
    s.projection.len() == fields.len()
        && s.projection.iter().zip(fields).all(|(p, f)| match p {
            SelectItem::UnnamedExpr(e) => {
                let name = e.to_string();
                let last = name.rsplit('.').next().unwrap_or(&name).trim_matches('"');
                last.eq_ignore_ascii_case(&f.name)
            }
            _ => false,
        })
}

/// The source columns a node's field comes from unchanged (renamed or not).
fn trace(
    ir: &Ir,
    id: NodeId,
    field: &str,
    columns: &BTreeMap<SourceId, Vec<Field>>,
) -> Vec<ColRef> {
    let n = ir.node(id);
    let input = |k: usize| n.inputs.get(k).copied();
    let in_schema = |k: usize| input(k).is_some_and(|i| ir.node(i).field(field).is_some());
    match &n.op {
        Op::Source { .. } => match source_of(n) {
            Ok(Some((sid, _)))
                if columns
                    .get(&sid)
                    .is_some_and(|c| c.iter().any(|f| f.name == field)) =>
            {
                vec![(sid, field.to_string())]
            }
            _ => vec![],
        },
        Op::Project { items } => match items.iter().find(|(name, _)| name == field) {
            Some((_, Expr::Col { name })) => input(0)
                .map(|i| trace(ir, i, name, columns))
                .unwrap_or_default(),
            _ => vec![],
        },
        Op::Filter { .. }
        | Op::Sort { .. }
        | Op::Distinct { .. }
        | Op::Window { .. }
        | Op::Sink { .. } => input(0)
            .map(|i| trace(ir, i, field, columns))
            .unwrap_or_default(),
        Op::Aggregate { group_by, .. } if group_by.iter().any(|g| g == field) => input(0)
            .map(|i| trace(ir, i, field, columns))
            .unwrap_or_default(),
        Op::Join { .. } => {
            let k = if in_schema(0) { 0 } else { 1 };
            input(k)
                .map(|i| trace(ir, i, field, columns))
                .unwrap_or_default()
        }
        Op::Lookup { table, values, .. } => {
            if in_schema(0) {
                return input(0)
                    .map(|i| trace(ir, i, field, columns))
                    .unwrap_or_default();
            }
            let Some(v) = values.iter().find(|v| v.rename == field || v.name == field) else {
                return vec![];
            };
            match table {
                Some(t) => vec![(table_id(t), v.name.clone())],
                None => input(1)
                    .map(|i| trace(ir, i, &v.name, columns))
                    .unwrap_or_default(),
            }
        }
        Op::Union => n
            .inputs
            .iter()
            .flat_map(|i| trace(ir, *i, field, columns))
            .collect(),
        _ => vec![],
    }
}

/// Probes for every filter, join, lookup and key of one IR.
fn facts(
    ir: &Ir,
    columns: &BTreeMap<SourceId, Vec<Field>>,
    probes: &mut Vec<Probe>,
    untraced: &mut Vec<Untraced>,
) {
    let mut miss = |step: &str, fact: String, why: &str| {
        untraced.push(Untraced {
            transformation: ir.transformation.clone(),
            step: step.into(),
            fact,
            why: why.into(),
        })
    };
    for n in &ir.nodes {
        let field_ty = |c: &ColRef| {
            columns
                .get(&c.0)
                .and_then(|fs| fs.iter().find(|f| f.name == c.1))
                .cloned()
                .unwrap_or_else(|| Field::new(&c.1, KType::Unknown))
        };
        let predicate = match &n.op {
            Op::Filter { predicate } => Some(predicate),
            Op::Statement { predicate, .. } => predicate.as_ref(),
            _ => None,
        };
        if let Some(p) = predicate {
            let input = n.inputs.first().copied();
            let mut atoms = Vec::new();
            atoms_of(p, &mut atoms);
            for a in atoms {
                let text = a.render();
                let Some(col) = a.column() else {
                    miss(
                        &n.step,
                        format!("predicate {text}"),
                        "it does not compare one field with literals",
                    );
                    continue;
                };
                let targets = match (&n.op, input) {
                    (
                        Op::Statement {
                            target: Some(t), ..
                        },
                        _,
                    ) => vec![(table_id(t), col.to_string())],
                    (_, Some(i)) => trace(ir, i, col, columns),
                    _ => vec![],
                };
                if targets.is_empty() {
                    miss(
                        &n.step,
                        format!("predicate {text}"),
                        "the field is computed, not a source column",
                    );
                    continue;
                }
                for t in targets {
                    let f = field_ty(&t);
                    for (v, why) in a.values(&f) {
                        probes.push(Probe {
                            changes: vec![(t.0.clone(), vec![(t.1.clone(), v)])],
                            purpose: format!("filter {text} at step {}: {why}", n.step),
                            repeat: false,
                        });
                    }
                }
            }
        }
        let join_keys: Option<JoinKeys> = match &n.op {
            Op::Join { keys, .. } => Some((keys.clone(), None)),
            Op::Lookup { keys, table, .. } => Some((keys.clone(), table.as_ref().map(table_id))),
            _ => None,
        };
        if let Some((keys, table)) = join_keys {
            for (k, (l, r)) in keys.iter().enumerate() {
                let left = n
                    .inputs
                    .first()
                    .map(|i| trace(ir, *i, l, columns))
                    .unwrap_or_default();
                let right = match &table {
                    Some(sid) => vec![(sid.clone(), r.clone())],
                    None => n
                        .inputs
                        .get(1)
                        .map(|i| trace(ir, *i, r, columns))
                        .unwrap_or_default(),
                };
                let (Some(lc), Some(rc)) = (left.first(), right.first()) else {
                    miss(
                        &n.step,
                        format!("key {l} = {r}"),
                        "a side of the key is computed, not a source column",
                    );
                    continue;
                };
                let f = field_ty(lc);
                let [hit, left_only, right_only] = key_values(&f, k);
                let fact = format!("key {l} = {r} at step {}", n.step);
                probes.push(Probe {
                    changes: vec![
                        (lc.0.clone(), vec![(lc.1.clone(), Some(hit.clone()))]),
                        (rc.0.clone(), vec![(rc.1.clone(), Some(hit.clone()))]),
                    ],
                    purpose: format!("{fact}: on both sides"),
                    repeat: false,
                });
                probes.push(Probe {
                    changes: vec![(lc.0.clone(), vec![(lc.1.clone(), Some(left_only))])],
                    purpose: format!("{fact}: on the main side only"),
                    repeat: false,
                });
                probes.push(Probe {
                    changes: vec![(rc.0.clone(), vec![(rc.1.clone(), Some(right_only))])],
                    purpose: format!("{fact}: on the lookup side only"),
                    repeat: false,
                });
                if matches!(n.op, Op::Lookup { .. }) {
                    probes.push(Probe {
                        changes: vec![(rc.0.clone(), vec![(rc.1.clone(), Some(hit))])],
                        purpose: format!("{fact}: a second lookup row with the same key"),
                        repeat: true,
                    });
                }
            }
        }
        let group: Vec<String> = match &n.op {
            Op::Aggregate { group_by, .. } => group_by.clone(),
            Op::Distinct { keys, .. } => keys.clone(),
            Op::Sink { sink } => sink.keys.iter().map(|(_, s)| s.clone()).collect(),
            _ => vec![],
        };
        if !group.is_empty() {
            duplicate_key(ir, n, &group, columns, probes, &mut miss);
        }
    }
}

/// Two rows with the same key values and a different other value.
fn duplicate_key(
    ir: &Ir,
    n: &ekos_lakehouse_etl_rel::RelNode,
    group: &[String],
    columns: &BTreeMap<SourceId, Vec<Field>>,
    probes: &mut Vec<Probe>,
    miss: &mut impl FnMut(&str, String, &str),
) {
    let Some(input) = n.inputs.first().copied() else {
        return;
    };
    let traced: Vec<Vec<ColRef>> = group.iter().map(|g| trace(ir, input, g, columns)).collect();
    let Some(sid) = traced.first().and_then(|t| t.first()).map(|c| c.0.clone()) else {
        miss(
            &n.step,
            format!("key {}", group.join(", ")),
            "the key is computed, not a source column",
        );
        return;
    };
    if traced.iter().any(|t| !t.iter().any(|c| c.0 == sid)) {
        miss(
            &n.step,
            format!("key {}", group.join(", ")),
            "the key's columns come from more than one source",
        );
        return;
    }
    let keys: Vec<&str> = traced
        .iter()
        .filter_map(|t| t.iter().find(|c| c.0 == sid).map(|c| c.1.as_str()))
        .collect();
    let Some(other) = columns.get(&sid).and_then(|fs| {
        fs.iter().find(|f| {
            !keys.contains(&f.name.as_str()) && f.name != ekos_lakehouse_etl_rel::LANDED_FILE
        })
    }) else {
        miss(
            &n.step,
            format!("key {}", group.join(", ")),
            "the source has no column besides the key",
        );
        return;
    };
    let fact = format!("key {} at step {}", group.join(", "), n.step);
    probes.push(Probe {
        changes: vec![(
            sid.clone(),
            vec![(other.name.clone(), Some(alt_value(other)))],
        )],
        purpose: format!("{fact}: a second row with the base row's key"),
        repeat: false,
    });
}

/// One comparison of a field with literals, from a predicate.
enum Atom<'a> {
    Cmp {
        col: &'a str,
        op: BinOp,
        lit: &'a Lit,
        flipped: bool,
    },
    In {
        col: &'a str,
        list: Vec<&'a Lit>,
    },
    IsNull {
        col: &'a str,
    },
    Like {
        col: &'a str,
        pattern: &'a str,
    },
    Other(&'a Expr),
}

fn atoms_of<'a>(e: &'a Expr, out: &mut Vec<Atom<'a>>) {
    match e {
        Expr::Binary {
            op: BinOp::And | BinOp::Or,
            left,
            right,
        } => {
            atoms_of(left, out);
            atoms_of(right, out);
        }
        Expr::Unary { arg, .. } => atoms_of(arg, out),
        Expr::Binary { op, left, right } if op.is_comparison() => {
            match (left.as_ref(), right.as_ref()) {
                (Expr::Col { name }, Expr::Lit { value }) => out.push(Atom::Cmp {
                    col: name,
                    op: *op,
                    lit: value,
                    flipped: false,
                }),
                (Expr::Lit { value }, Expr::Col { name }) => out.push(Atom::Cmp {
                    col: name,
                    op: *op,
                    lit: value,
                    flipped: true,
                }),
                _ => out.push(Atom::Other(e)),
            }
        }
        Expr::InList { arg, list, .. } => match (
            arg.as_ref(),
            list.iter()
                .map(|l| match l {
                    Expr::Lit { value } => Some(value),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>(),
        ) {
            (Expr::Col { name }, Some(lits)) => out.push(Atom::In {
                col: name,
                list: lits,
            }),
            _ => out.push(Atom::Other(e)),
        },
        Expr::IsNull { arg, .. } => match arg.as_ref() {
            Expr::Col { name } => out.push(Atom::IsNull { col: name }),
            _ => out.push(Atom::Other(e)),
        },
        Expr::Like { arg, pattern } => match (arg.as_ref(), pattern.as_ref()) {
            (Expr::Col { name }, Expr::Lit { value: Lit::Str(p) }) => out.push(Atom::Like {
                col: name,
                pattern: p,
            }),
            _ => out.push(Atom::Other(e)),
        },
        _ => out.push(Atom::Other(e)),
    }
}

impl Atom<'_> {
    fn column(&self) -> Option<&str> {
        match self {
            Atom::Cmp { col, .. }
            | Atom::In { col, .. }
            | Atom::IsNull { col }
            | Atom::Like { col, .. } => Some(col),
            Atom::Other(_) => None,
        }
    }

    fn render(&self) -> String {
        match self {
            Atom::Cmp {
                col,
                op,
                lit,
                flipped,
            } => {
                let (l, r) = (
                    col.to_string(),
                    lit_text(lit).unwrap_or_else(|| "null".into()),
                );
                let (l, r) = if *flipped { (r, l) } else { (l, r) };
                format!("{l} {} {r}", op_text(*op))
            }
            Atom::In { col, list } => format!(
                "{col} IN ({})",
                list.iter()
                    .filter_map(|l| lit_text(l))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Atom::IsNull { col } => format!("{col} IS NULL"),
            Atom::Like { col, pattern } => format!("{col} LIKE '{pattern}'"),
            Atom::Other(e) => e.sql(),
        }
    }

    /// The values to try for this comparison, each with why.
    fn values(&self, f: &Field) -> Vec<(Option<String>, String)> {
        match self {
            Atom::Cmp { lit, .. } => {
                let Some(v) = lit_text(lit) else {
                    return vec![(None, "null".into())];
                };
                let ty = if f.ty == KType::Unknown {
                    lit_type(lit)
                } else {
                    f.ty
                };
                let mut out = vec![(Some(canonical(&v, ty)), "the literal itself".into())];
                if let Some(b) = below(&v, ty, f) {
                    out.push((Some(b), "just below".into()));
                }
                if let Some(a) = above(&v, ty, f) {
                    out.push((Some(a), "just above".into()));
                }
                if ty == KType::String && v.to_lowercase() != v.to_uppercase() {
                    let other = if v == v.to_uppercase() {
                        v.to_lowercase()
                    } else {
                        v.to_uppercase()
                    };
                    out.push((Some(other), "the literal in the other case".into()));
                }
                out.push((None, "null".into()));
                out
            }
            Atom::In { list, .. } => {
                let mut out: Vec<(Option<String>, String)> = list
                    .iter()
                    .filter_map(|l| lit_text(l))
                    .map(|v| (Some(canonical(&v, f.ty)), format!("in the list: {v}")))
                    .collect();
                let first = list.first().and_then(|l| lit_text(l)).unwrap_or_default();
                if let Some(a) = above(
                    &first,
                    if f.ty == KType::Unknown {
                        KType::String
                    } else {
                        f.ty
                    },
                    f,
                ) {
                    out.push((Some(a), "not in the list".into()));
                }
                out.push((None, "null".into()));
                out
            }
            Atom::IsNull { .. } => vec![(None, "null".into())],
            Atom::Like { pattern, .. } => vec![
                (
                    Some(pattern.replace('%', "x").replace('_', "y")),
                    "matches the pattern".into(),
                ),
                (
                    Some(format!("~{}", pattern.replace(['%', '_'], ""))),
                    "does not match the pattern".into(),
                ),
            ],
            Atom::Other(_) => vec![],
        }
    }
}

fn op_text(op: BinOp) -> &'static str {
    match op {
        BinOp::Eq => "=",
        BinOp::NotEq => "<>",
        BinOp::Lt => "<",
        BinOp::LtEq => "<=",
        BinOp::Gt => ">",
        BinOp::GtEq => ">=",
        BinOp::NotDistinct => "IS NOT DISTINCT FROM",
        BinOp::Distinct => "IS DISTINCT FROM",
        _ => "?",
    }
}

fn lit_text(l: &Lit) -> Option<String> {
    match l {
        Lit::Null => None,
        Lit::Str(s) => Some(s.clone()),
        Lit::Int(i) => Some(i.to_string()),
        Lit::Num(n) => Some(n.clone()),
        Lit::Bool(b) => Some(b.to_string()),
    }
}

fn lit_type(l: &Lit) -> KType {
    match l {
        Lit::Int(_) => KType::Integer,
        Lit::Num(_) => KType::BigNumber,
        Lit::Bool(_) => KType::Boolean,
        _ => KType::String,
    }
}

/// A value in the form every writer takes: dates as `yyyy-MM-dd HH:mm:ss`.
fn canonical(v: &str, ty: KType) -> String {
    match ty {
        KType::Date | KType::Timestamp if v.len() == 10 => format!("{v} 00:00:00"),
        _ => v.to_string(),
    }
}

fn scale(v: &str, f: &Field) -> usize {
    let lit = v.split_once('.').map(|(_, d)| d.len()).unwrap_or(0);
    lit.max(f.precision.max(0) as usize)
}

fn step_decimal(v: &str, f: &Field, up: bool) -> Option<String> {
    let x: f64 = v.parse().ok()?;
    let s = scale(v, f);
    let unit = 10f64.powi(-(s as i32));
    Some(format!("{:.*}", s, if up { x + unit } else { x - unit }))
}

fn below(v: &str, ty: KType, f: &Field) -> Option<String> {
    match ty {
        KType::Integer => v.parse::<i64>().ok().map(|i| (i - 1).to_string()),
        KType::Number | KType::BigNumber => step_decimal(v, f, false),
        KType::Date | KType::Timestamp => shift_day(v, -1),
        KType::String => {
            let mut cs: Vec<char> = v.chars().collect();
            let last = cs.pop()?;
            let prev = char::from_u32(last as u32 - 1).filter(|c| !c.is_control())?;
            cs.push(prev);
            Some(cs.into_iter().collect())
        }
        _ => None,
    }
}

fn above(v: &str, ty: KType, f: &Field) -> Option<String> {
    match ty {
        KType::Integer => v.parse::<i64>().ok().map(|i| (i + 1).to_string()),
        KType::Number | KType::BigNumber => step_decimal(v, f, true),
        KType::Date | KType::Timestamp => shift_day(v, 1),
        KType::String => Some(format!("{v}a")),
        KType::Boolean => Some(if v == "true" { "false" } else { "true" }.into()),
        _ => None,
    }
}

/// `yyyy-MM-dd[ HH:mm:ss]` moved by `days`, as `yyyy-MM-dd HH:mm:ss`.
fn shift_day(v: &str, days: i64) -> Option<String> {
    let y: i64 = v.get(0..4)?.parse().ok()?;
    let m: i64 = v.get(5..7)?.parse().ok()?;
    let d: i64 = v.get(8..10)?.parse().ok()?;
    let time = v.get(11..19).unwrap_or("00:00:00");
    Some(format!("{} {time}", civil(days_from_civil(y, m, d) + days)))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil(z: i64) -> String {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

fn fit(v: &str, f: &Field) -> String {
    if f.ty == KType::String && f.length > 0 {
        v.chars().take(f.length as usize).collect()
    } else {
        v.to_string()
    }
}

/// The base row's value: the same per type in every source, so base rows join.
fn base_value(f: &Field) -> Option<String> {
    if f.name == ekos_lakehouse_etl_rel::LANDED_FILE {
        return None;
    }
    Some(match f.ty {
        KType::Integer => "1".into(),
        KType::Number => "1.5".into(),
        KType::BigNumber => {
            let s = f.precision.max(0) as usize;
            if s == 0 {
                "10".into()
            } else {
                format!("10.{}", "2".repeat(s))
            }
        }
        KType::Date => "2024-01-15 00:00:00".into(),
        KType::Timestamp => "2024-01-15 10:30:00".into(),
        KType::Boolean => "true".into(),
        _ => fit("A1", f),
    })
}

/// A value different from the base value.
fn alt_value(f: &Field) -> String {
    match f.ty {
        KType::Integer => "2".into(),
        KType::Number => "2.5".into(),
        KType::BigNumber => "20".into(),
        KType::Date => "2024-01-16 00:00:00".into(),
        KType::Timestamp => "2024-01-16 10:30:00".into(),
        KType::Boolean => "false".into(),
        _ => fit("B2", f),
    }
}

/// Key values for the `k`-th key of a join: on both sides, main side only, lookup side only.
fn key_values(f: &Field, k: usize) -> [String; 3] {
    let n = 100 + 10 * k as i64;
    match f.ty {
        KType::Integer | KType::Number | KType::BigNumber => {
            [n.to_string(), (n + 1).to_string(), (n + 2).to_string()]
        }
        KType::Date | KType::Timestamp => [
            format!("2024-0{}-10 00:00:00", 4 + k % 5),
            format!("2024-0{}-11 00:00:00", 4 + k % 5),
            format!("2024-0{}-12 00:00:00", 4 + k % 5),
        ],
        _ => [
            fit(&format!("K{n}"), f),
            fit(&format!("L{n}"), f),
            fit(&format!("M{n}"), f),
        ],
    }
}

/// The longest declared length the generator writes a value at; past it a length means "no limit".
const MAX_DECLARED_LENGTH: i32 = 65_535;

/// The known traps of a column's type, each with why.
fn traps(f: &Field) -> Vec<(Option<String>, String)> {
    if f.name == ekos_lakehouse_etl_rel::LANDED_FILE {
        return vec![];
    }
    let mut out: Vec<(Option<String>, String)> = vec![(None, "null".into())];
    match f.ty {
        KType::String | KType::Unknown => {
            out.push((
                Some(String::new()),
                "empty string (Kettle reads it as null, Talend does not)".into(),
            ));
            out.push((Some(" A1 ".into()), "leading and trailing space".into()));
            out.push((Some(fit("Ünïcødé ✓", f)), "non-ASCII text".into()));
            // Talend writes `Integer.MAX_VALUE` (2147483647) for "no limit" (EKOS RFC 0284: oVirt):
            // a length past any real column's is no length.
            if f.length > 0 && f.length <= MAX_DECLARED_LENGTH {
                out.push((
                    Some("x".repeat(f.length as usize)),
                    "at the declared length".into(),
                ));
            }
        }
        KType::Integer => {
            out.push((Some("0".into()), "zero".into()));
            out.push((Some("-1".into()), "negative".into()));
            out.push((Some("7".into()), "not whole when divided by 2 or 3".into()));
        }
        KType::Number => {
            out.push((Some("0".into()), "zero".into()));
            out.push((Some("-1.5".into()), "negative".into()));
            out.push((
                Some("0.1".into()),
                "not exact in binary floating point".into(),
            ));
        }
        KType::BigNumber => {
            out.push((Some("0".into()), "zero".into()));
            let s = f.precision.max(0) as usize;
            let v = if s == 0 {
                "-7".to_string()
            } else {
                format!("-7.{}5", "0".repeat(s.saturating_sub(1)))
            };
            out.push((Some(v), "negative, at the declared scale".into()));
        }
        KType::Date => {
            out.push((Some("2024-02-29 00:00:00".into()), "a leap day".into()));
            out.push((
                Some("2023-12-31 00:00:00".into()),
                "the last day of a year".into(),
            ));
            out.push((
                Some("2024-01-01 00:00:00".into()),
                "the first day of a year".into(),
            ));
        }
        KType::Timestamp => {
            out.push((
                Some("2024-03-31 02:30:00".into()),
                "a time a European DST change skips".into(),
            ));
            out.push((
                Some("2024-02-29 23:59:59".into()),
                "the last second of a leap day".into(),
            ));
        }
        KType::Boolean => out.push((Some("false".into()), "false".into())),
        KType::Binary => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_meaning_no_limit_gets_no_value_at_the_length() {
        let longest = |length: i32| {
            let mut f = Field::new("c", KType::String);
            f.length = length;
            traps(&f)
                .into_iter()
                .filter_map(|(v, _)| v.map(|v| v.len()))
                .max()
                .unwrap_or(0)
        };
        assert_eq!(longest(4000), 4000);
        // Talend's "no limit" (EKOS RFC 0284: oVirt's schemas) once made a 2 GB value.
        assert!(longest(i32::MAX) < 100);
    }

    #[test]
    fn day_arithmetic_crosses_months_and_leap_days() {
        assert_eq!(shift_day("2024-03-01", -1).unwrap(), "2024-02-29 00:00:00");
        assert_eq!(
            shift_day("2023-12-31 10:00:00", 1).unwrap(),
            "2024-01-01 10:00:00"
        );
    }
}
