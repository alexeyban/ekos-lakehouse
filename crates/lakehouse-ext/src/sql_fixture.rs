//! EKOS RFC 0288 Part B: rows for the tables a source query reads when the IR's generator cannot
//! trace it (a join, an expression in the select list). Read from the SQL text alone:
//! - a column an equality join compares with another table's takes values from one small shared
//!   domain, so the join finds partners;
//! - a column compared with literals (`=`, `<>`, `IN`, `BETWEEN`, `LIKE 'x%'`) takes those
//!   literals and one value that matches none of them, so every filter has rows on both sides;
//! - any other column takes a value derived from its name and the row;
//! - an unqualified column of a join goes to the first table of the FROM (it must be in exactly
//!   one of them, and nothing in the text says which).
//!
//! Deterministic: no randomness, everything sorted. The rows are what a run needs to exercise the
//! query, not a model of the real data; `purposes` says why each column holds what it holds.

use sqlparser::ast::{BinaryOperator, Expr, SelectItem, SetExpr, Statement, TableFactor, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How many values the shared join domain has, and how many rows each table gets.
pub const KEY_DOMAIN: usize = 4;
pub const ROWS: usize = 12;

#[derive(Debug, Default, Clone)]
pub struct ColumnUse {
    /// Joined by equality with a column of another table.
    pub join_key: bool,
    /// The (table, column) pairs it is joined with.
    pub partners: BTreeSet<(String, String)>,
    /// Literals the column is compared with.
    pub literals: BTreeSet<String>,
    /// A number range (`BETWEEN a AND b`, `>=`, `<=`), as numbers.
    pub numeric: bool,
    /// A value the column must hold whatever the queries say (a dimension's validity dates and
    /// version), or `None`.
    pub fixed: Option<Fixed>,
}

/// What a step says a column holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fixed {
    /// The row's number, from 1 (a dimension's technical key).
    RowNumber,
    /// One value in every row, with why.
    Value(String, String),
}

/// Per lowercase table, per lowercase column: how the queries use it.
pub type Uses = BTreeMap<String, BTreeMap<String, ColumnUse>>;

/// A table's generated rows: its columns, the rows, and why each column holds what it holds.
pub type Rows = (
    Vec<String>,
    Vec<Vec<Option<String>>>,
    BTreeMap<String, String>,
);

/// Folds one query into `uses`. Returns false when the SQL does not parse.
pub fn read_query(sql: &str, dialect: &dyn sqlparser::dialect::Dialect, uses: &mut Uses) -> bool {
    let Ok(stmts) = sqlparser::parser::Parser::parse_sql(dialect, sql) else {
        return false;
    };
    for st in &stmts {
        if let Statement::Query(q) = st {
            walk_set(&q.body, uses);
        }
    }
    true
}

fn walk_set(body: &SetExpr, uses: &mut Uses) {
    match body {
        SetExpr::Select(sel) => {
            // alias → table, and the tables in order (an unqualified column is the only table's).
            let mut alias: BTreeMap<String, String> = BTreeMap::new();
            let mut tables: Vec<String> = Vec::new();
            for twj in &sel.from {
                let mut add = |f: &TableFactor| {
                    if let TableFactor::Table { name, alias: a, .. } = f {
                        let t = name
                            .0
                            .last()
                            .map(|i| i.value.to_lowercase())
                            .unwrap_or_default();
                        tables.push(t.clone());
                        alias.insert(t.clone(), t.clone());
                        if let Some(a) = a {
                            alias.insert(a.name.value.to_lowercase(), t);
                        }
                    }
                    if let TableFactor::Derived { subquery, .. } = f {
                        walk_set(&subquery.body, uses);
                    }
                };
                add(&twj.relation);
                for j in &twj.joins {
                    add(&j.relation);
                }
            }
            for t in &tables {
                uses.entry(t.clone()).or_default();
            }
            let ctx = Ctx {
                alias: &alias,
                tables: &tables,
            };
            for item in &sel.projection {
                if let SelectItem::UnnamedExpr(e) | SelectItem::ExprWithAlias { expr: e, .. } = item
                {
                    ctx.columns(e, uses);
                }
            }
            for twj in &sel.from {
                for j in &twj.joins {
                    if let Some(on) = join_on(&j.join_operator) {
                        ctx.predicate(on, uses);
                    }
                }
            }
            if let Some(w) = &sel.selection {
                ctx.predicate(w, uses);
            }
            if let sqlparser::ast::GroupByExpr::Expressions(es, _) = &sel.group_by {
                for e in es {
                    ctx.columns(e, uses);
                }
            }
        }
        SetExpr::SetOperation { left, right, .. } => {
            walk_set(left, uses);
            walk_set(right, uses);
        }
        SetExpr::Query(q) => walk_set(&q.body, uses),
        _ => {}
    }
}

fn join_on(op: &sqlparser::ast::JoinOperator) -> Option<&Expr> {
    use sqlparser::ast::{JoinConstraint, JoinOperator::*};
    let c = match op {
        Inner(c) | LeftOuter(c) | RightOuter(c) | FullOuter(c) => c,
        _ => return None,
    };
    match c {
        JoinConstraint::On(e) => Some(e),
        _ => None,
    }
}

struct Ctx<'a> {
    alias: &'a BTreeMap<String, String>,
    tables: &'a [String],
}

impl Ctx<'_> {
    /// The (table, column) an identifier names, when it can be placed.
    fn place(&self, e: &Expr) -> Option<(String, String)> {
        match e {
            Expr::CompoundIdentifier(parts) if parts.len() >= 2 => {
                let q = parts[parts.len() - 2].value.to_lowercase();
                let c = parts[parts.len() - 1].value.to_lowercase();
                self.alias.get(&q).map(|t| (t.clone(), c))
            }
            // An unqualified column of a join is in exactly one of its tables (the engine refuses
            // it otherwise): the first one of the FROM is given it.
            Expr::Identifier(i) if !self.tables.is_empty() => {
                Some((self.tables[0].clone(), i.value.to_lowercase()))
            }
            Expr::Nested(inner) | Expr::Cast { expr: inner, .. } => self.place(inner),
            _ => None,
        }
    }

    fn column<'u>(&self, uses: &'u mut Uses, t: &str, c: &str) -> &'u mut ColumnUse {
        uses.entry(t.to_string())
            .or_default()
            .entry(c.to_string())
            .or_default()
    }

    /// Every placeable column an expression reads.
    fn columns(&self, e: &Expr, uses: &mut Uses) {
        use sqlparser::ast::{Visit, Visitor};
        use std::ops::ControlFlow;
        struct V<'a, 'b> {
            ctx: &'a Ctx<'b>,
            found: Vec<(String, String)>,
        }
        impl Visitor for V<'_, '_> {
            type Break = ();
            fn pre_visit_expr(&mut self, e: &Expr) -> ControlFlow<()> {
                if matches!(e, Expr::Identifier(_) | Expr::CompoundIdentifier(_))
                    && let Some(p) = self.ctx.place(e)
                {
                    self.found.push(p);
                }
                ControlFlow::Continue(())
            }
        }
        let mut v = V {
            ctx: self,
            found: Vec::new(),
        };
        let _ = e.visit(&mut v);
        for (t, c) in v.found {
            self.column(uses, &t, &c);
        }
    }

    fn predicate(&self, e: &Expr, uses: &mut Uses) {
        match e {
            Expr::BinaryOp { left, op, right } => match op {
                BinaryOperator::And | BinaryOperator::Or => {
                    self.predicate(left, uses);
                    self.predicate(right, uses);
                }
                BinaryOperator::Eq
                | BinaryOperator::NotEq
                | BinaryOperator::Lt
                | BinaryOperator::LtEq
                | BinaryOperator::Gt
                | BinaryOperator::GtEq => {
                    match (
                        self.place(left),
                        self.place(right),
                        literal(left),
                        literal(right),
                    ) {
                        (Some(a), Some(b), _, _) if a.0 != b.0 && *op == BinaryOperator::Eq => {
                            let ua = self.column(uses, &a.0, &a.1);
                            ua.join_key = true;
                            ua.partners.insert(b.clone());
                            let ub = self.column(uses, &b.0, &b.1);
                            ub.join_key = true;
                            ub.partners.insert(a);
                        }
                        (Some(a), _, _, Some(l)) | (_, Some(a), Some(l), _) => {
                            let u = self.column(uses, &a.0, &a.1);
                            u.numeric |= l.parse::<f64>().is_ok() && *op != BinaryOperator::Eq;
                            u.literals.insert(l);
                        }
                        _ => self.columns(e, uses),
                    }
                }
                _ => self.columns(e, uses),
            },
            Expr::InList { expr, list, .. } => match self.place(expr) {
                Some(a) => {
                    let lits: Vec<String> = list.iter().filter_map(literal).collect();
                    self.column(uses, &a.0, &a.1).literals.extend(lits);
                }
                None => self.columns(e, uses),
            },
            Expr::Between {
                expr, low, high, ..
            } => match (self.place(expr), literal(low), literal(high)) {
                (Some(a), lo, hi) => {
                    let u = self.column(uses, &a.0, &a.1);
                    u.numeric = true;
                    u.literals.extend(lo.into_iter().chain(hi));
                }
                _ => self.columns(e, uses),
            },
            Expr::Like { expr, pattern, .. } => match (self.place(expr), literal(pattern)) {
                (Some(a), Some(p)) => {
                    let plain: String = p.replace('%', "x").replace('_', "y");
                    self.column(uses, &a.0, &a.1).literals.insert(plain);
                }
                _ => self.columns(e, uses),
            },
            Expr::Nested(inner) | Expr::UnaryOp { expr: inner, .. } => self.predicate(inner, uses),
            Expr::IsNull(inner)
            | Expr::IsNotNull(inner)
            | Expr::IsTrue(inner)
            | Expr::IsFalse(inner) => self.columns(inner, uses),
            other => self.columns(other, uses),
        }
    }
}

fn literal(e: &Expr) -> Option<String> {
    match e {
        Expr::Value(Value::SingleQuotedString(s)) | Expr::Value(Value::DoubleQuotedString(s)) => {
            Some(s.clone())
        }
        Expr::Value(Value::Number(n, _)) => Some(n.clone()),
        Expr::Value(Value::Boolean(b)) => Some(if *b { "1".into() } else { "0".into() }),
        Expr::UnaryOp {
            op: sqlparser::ast::UnaryOperator::Minus,
            expr,
        } => literal(expr).map(|v| format!("-{v}")),
        Expr::Nested(inner) => literal(inner),
        _ => None,
    }
}

/// One value that equals none of `lits`: past the largest number, or a text no literal is.
fn other_than(lits: &BTreeSet<String>) -> String {
    let nums: Vec<f64> = lits.iter().filter_map(|l| l.parse::<f64>().ok()).collect();
    if !nums.is_empty() && nums.len() == lits.len() {
        let max = nums.iter().cloned().fold(f64::MIN, f64::max);
        let v = max + 1.0;
        return if v.fract() == 0.0 {
            format!("{}", v as i64)
        } else {
            v.to_string()
        };
    }
    let mut v = "ekos_other".to_string();
    while lits.contains(&v) {
        v.push('_');
    }
    v
}

/// The value domain of every joined column: the columns joined with each other (transitively)
/// share one — every literal any of them is compared with plus one that matches none, or
/// `1..KEY_DOMAIN` when none is filtered — so a join finds partners and a filter on a joined
/// column still has rows on both sides.
pub fn join_domains(uses: &Uses) -> BTreeMap<(String, String), (Vec<String>, String)> {
    let mut parent: BTreeMap<(String, String), (String, String)> = BTreeMap::new();
    fn find(
        p: &mut BTreeMap<(String, String), (String, String)>,
        k: &(String, String),
    ) -> (String, String) {
        let up = p.get(k).cloned().unwrap_or_else(|| k.clone());
        if &up == k {
            return up;
        }
        let root = find(p, &up);
        p.insert(k.clone(), root.clone());
        root
    }
    for (t, cols) in uses {
        for (c, u) in cols {
            let me = (t.clone(), c.clone());
            for other in &u.partners {
                let (a, b) = (find(&mut parent, &me), find(&mut parent, other));
                if a != b {
                    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                    parent.insert(hi, lo);
                }
            }
        }
    }
    let mut members: BTreeMap<(String, String), Vec<(String, String)>> = BTreeMap::new();
    for (t, cols) in uses {
        for (c, u) in cols {
            if u.join_key {
                let k = (t.clone(), c.clone());
                members.entry(find(&mut parent, &k)).or_default().push(k);
            }
        }
    }
    let mut out = BTreeMap::new();
    for (_, group) in members {
        let lits: BTreeSet<String> = group
            .iter()
            .filter_map(|(t, c)| uses.get(t)?.get(c))
            .flat_map(|u| u.literals.iter().cloned())
            .collect();
        let numeric = group.iter().any(|(t, c)| {
            uses.get(t)
                .and_then(|m| m.get(c))
                .is_some_and(|u| u.numeric)
        });
        let (pool, why) = if lits.is_empty() {
            (
                (1..=KEY_DOMAIN).map(|i| i.to_string()).collect::<Vec<_>>(),
                format!("a join key: values 1..{KEY_DOMAIN} shared with the columns it joins"),
            )
        } else {
            (
                filtered_pool(&lits, numeric),
                format!(
                    "a join key compared with {lits:?}: those, and one value that matches none, shared with the columns it joins"
                ),
            )
        };
        for k in group {
            out.insert(k, (pool.clone(), why.clone()));
        }
    }
    out
}

fn filtered_pool(lits: &BTreeSet<String>, numeric: bool) -> Vec<String> {
    let mut pool: Vec<String> = lits.iter().cloned().collect();
    if numeric {
        // Inside the range as well as its bounds: the midpoint of the two extremes.
        let nums: Vec<f64> = pool.iter().filter_map(|l| l.parse::<f64>().ok()).collect();
        if nums.len() >= 2 {
            let mid = (nums.iter().cloned().fold(f64::MAX, f64::min)
                + nums.iter().cloned().fold(f64::MIN, f64::max))
                / 2.0;
            pool.push(if mid.fract() == 0.0 {
                format!("{}", mid as i64)
            } else {
                mid.to_string()
            });
        }
    }
    pool.push(other_than(lits));
    pool
}

/// The type a created column takes from how the queries use it: a number when every value it is
/// given is one (its literals, its join domain, a row number), so an engine that does not cast
/// text to numbers (Trino) reads it as the legacy engine did.
pub fn column_type(
    table: &str,
    name: &str,
    u: &ColumnUse,
    domains: &BTreeMap<(String, String), (Vec<String>, String)>,
) -> ekos_lakehouse_etl_expr::KType {
    use ekos_lakehouse_etl_expr::KType;
    let of = |vals: &[String]| {
        if !vals.is_empty() && vals.iter().all(|v| v.parse::<i64>().is_ok()) {
            KType::Integer
        } else if !vals.is_empty() && vals.iter().all(|v| v.parse::<f64>().is_ok()) {
            KType::Number
        } else {
            KType::String
        }
    };
    match &u.fixed {
        Some(Fixed::RowNumber) => return KType::Integer,
        Some(Fixed::Value(v, _)) => return of(std::slice::from_ref(v)),
        None => {}
    }
    if let Some((pool, _)) = domains.get(&(table.to_string(), name.to_string())) {
        return of(pool);
    }
    if u.join_key {
        return KType::Integer;
    }
    if !u.literals.is_empty() {
        return of(&filtered_pool(&u.literals, u.numeric));
    }
    KType::String
}

/// The rows of one table: (columns, rows, purpose per column).
pub fn rows_for(cols: &BTreeMap<String, ColumnUse>) -> Rows {
    rows_for_in("", cols, &BTreeMap::new())
}

/// [`rows_for`] with the join domains of the whole query set (`table` names the table).
#[allow(clippy::type_complexity)]
pub fn rows_for_in(
    table: &str,
    cols: &BTreeMap<String, ColumnUse>,
    domains: &BTreeMap<(String, String), (Vec<String>, String)>,
) -> Rows {
    let names: Vec<String> = cols.keys().cloned().collect();
    let mut purposes = BTreeMap::new();
    let mut columns: Vec<Vec<String>> = Vec::new();
    for (name, u) in cols {
        let values: Vec<String> = if let Some(f) = &u.fixed {
            match f {
                Fixed::RowNumber => {
                    purposes.insert(
                        name.clone(),
                        "a dimension's technical key: the row's number".into(),
                    );
                    (0..ROWS).map(|i| (i + 1).to_string()).collect()
                }
                Fixed::Value(v, why) => {
                    purposes.insert(name.clone(), why.clone());
                    vec![v.clone(); ROWS]
                }
            }
        } else if let Some((pool, why)) = domains.get(&(table.to_string(), name.clone())) {
            purposes.insert(name.clone(), why.clone());
            (0..ROWS).map(|i| pool[i % pool.len()].clone()).collect()
        } else if u.join_key {
            purposes.insert(
                name.clone(),
                format!("a join key: values 1..{KEY_DOMAIN} shared with the tables it joins"),
            );
            (0..ROWS)
                .map(|i| ((i % KEY_DOMAIN) + 1).to_string())
                .collect()
        } else if !u.literals.is_empty() {
            let pool = filtered_pool(&u.literals, u.numeric);
            purposes.insert(
                name.clone(),
                format!(
                    "compared with {:?}: each of them and one value that matches none",
                    u.literals
                ),
            );
            (0..ROWS).map(|i| pool[i % pool.len()].clone()).collect()
        } else if name == "id" || name.ends_with("_id") || name.starts_with("id_") {
            purposes.insert(name.clone(), "an identifier: the row's number".into());
            (0..ROWS).map(|i| (i + 1).to_string()).collect()
        } else {
            purposes.insert(
                name.clone(),
                "read, not filtered: a value from its name and the row".into(),
            );
            (0..ROWS).map(|i| format!("{name} {}", i + 1)).collect()
        };
        columns.push(values);
    }
    let rows = (0..ROWS)
        .map(|i| columns.iter().map(|c| Some(c[i].clone())).collect())
        .collect();
    (names, rows, purposes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlparser::dialect::MySqlDialect;

    #[test]
    fn a_join_shares_its_keys_and_a_filter_gets_both_sides() {
        let sql = "select a.id altmetric_id, ph.id phase_id, a.attention_score \
                   from report_synthesis_altmetrics a join phases ph on ph.id = a.id_phase \
                   where ph.name = 'AR' AND ph.year between 2017 and 2021 and a.kind in ('x', 'y')";
        let mut u = Uses::new();
        assert!(read_query(sql, &MySqlDialect {}, &mut u));
        assert!(
            u["phases"]["id"].join_key && u["report_synthesis_altmetrics"]["id_phase"].join_key
        );
        assert_eq!(
            u["phases"]["name"].literals.iter().collect::<Vec<_>>(),
            ["AR"]
        );
        assert!(u["phases"]["year"].numeric);
        let (names, rows, _) = rows_for(&u["phases"]);
        let year = names.iter().position(|n| n == "year").unwrap();
        let years: BTreeSet<&str> = rows.iter().map(|r| r[year].as_deref().unwrap()).collect();
        assert_eq!(
            years,
            ["2017", "2019", "2021", "2022"].into_iter().collect()
        );
        let name = names.iter().position(|n| n == "name").unwrap();
        let names_v: BTreeSet<&str> = rows.iter().map(|r| r[name].as_deref().unwrap()).collect();
        assert_eq!(names_v, ["AR", "ekos_other"].into_iter().collect());
        // Join keys of both tables come from the same small domain.
        let (n2, r2, _) = rows_for(&u["report_synthesis_altmetrics"]);
        let k = n2.iter().position(|n| n == "id_phase").unwrap();
        assert!(
            r2.iter()
                .all(|r| r[k].as_deref().unwrap().parse::<usize>().unwrap() <= KEY_DOMAIN)
        );
    }

    #[test]
    fn a_filtered_join_key_shares_the_filter_literals() {
        let mut u = Uses::new();
        read_query(
            "select a.x from a join b on b.year = a.year where b.year between 2017 and 2021",
            &MySqlDialect {},
            &mut u,
        );
        let d = join_domains(&u);
        let pa = &d[&("a".to_string(), "year".to_string())].0;
        assert_eq!(pa, &d[&("b".to_string(), "year".to_string())].0);
        assert_eq!(pa, &["2017", "2021", "2019", "2022"]);
        let (n, r, _) = rows_for_in("a", &u["a"], &d);
        let k = n.iter().position(|x| x == "year").unwrap();
        assert_eq!(r[0][k].as_deref(), Some("2017"));
    }

    #[test]
    fn a_single_table_query_places_bare_columns() {
        let mut u = Uses::new();
        assert!(read_query(
            "SELECT id, name FROM srf_idos WHERE is_active = 1",
            &MySqlDialect {},
            &mut u
        ));
        assert!(u["srf_idos"].contains_key("name"));
        assert_eq!(
            u["srf_idos"]["is_active"]
                .literals
                .iter()
                .collect::<Vec<_>>(),
            ["1"]
        );
    }

    #[test]
    fn a_column_compared_with_numbers_is_a_number() {
        let mut u = Uses::new();
        read_query(
            "SELECT id, name FROM src WHERE id > 1 AND name = 'x'",
            &MySqlDialect {},
            &mut u,
        );
        let d = join_domains(&u);
        use ekos_lakehouse_etl_expr::KType;
        assert_eq!(
            column_type("src", "id", &u["src"]["id"], &d),
            KType::Integer
        );
        assert_eq!(
            column_type("src", "name", &u["src"]["name"], &d),
            KType::String
        );
    }

    #[test]
    fn rows_are_deterministic() {
        let mut u = Uses::new();
        read_query(
            "select t.a from t join s on s.b = t.c where t.d = 'k'",
            &MySqlDialect {},
            &mut u,
        );
        assert_eq!(rows_for(&u["t"]), rows_for(&u["t"]));
    }
}
