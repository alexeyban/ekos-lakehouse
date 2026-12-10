//! The mutation check (EKOS RFC 0281 §4): wrong versions of a model's SQL that the verification's data
//! must tell from the real one. Pure: building and comparing a mutant is the caller's function.

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlparser::ast::{
    BinaryOperator, Expr, FunctionArg, FunctionArgExpr, FunctionArguments, JoinConstraint,
    JoinOperator, Query, SetExpr, Statement, Value, VisitMut, VisitorMut,
};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;

use crate::compare::Outcome;

/// At most this many mutants per model.
pub const MAX_MUTANTS: usize = 5;

/// A kind of mutation, in the order they are tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operator {
    /// A comparison flipped: `<`↔`<=`, `>`↔`>=`, `=`→`<>`, `<>`→`=`.
    Cmp,
    /// One conjunct of a `WHERE`, `HAVING` or join `ON` removed.
    DropPred,
    /// `LEFT JOIN`→`JOIN`, `JOIN`→`LEFT JOIN`.
    Join,
    /// An integer +1, a decimal's last digit +1, a string with `~` appended.
    Const,
    /// `COALESCE(a, …)`→`a`; `IS NULL`↔`IS NOT NULL`.
    Null,
}

pub const OPERATORS: [Operator; 5] = [
    Operator::Cmp,
    Operator::DropPred,
    Operator::Join,
    Operator::Const,
    Operator::Null,
];

impl Operator {
    pub fn name(self) -> &'static str {
        match self {
            Operator::Cmp => "cmp",
            Operator::DropPred => "drop_pred",
            Operator::Join => "join",
            Operator::Const => "const",
            Operator::Null => "null",
        }
    }
}

/// One wrong version of a statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mutant {
    /// `<model>:<operator>:<site>:<hash of the mutated SQL>`: stable while the SQL is, apart from
    /// the run's own names (see [`check`]).
    pub id: String,
    pub operator: Operator,
    /// The fragment before and after the change.
    pub before: String,
    pub after: String,
    pub sql: String,
}

/// The statement re-printed unchanged (the printer control's SQL) and its mutants: one site of
/// each operator in turn, then second sites in the same order, until `max` or no sites remain.
/// A statement that is not exactly one query is refused.
pub fn mutants(model: &str, sql: &str, max: usize) -> Result<(String, Vec<Mutant>), String> {
    mutants_without(model, sql, max, &[])
}

/// [`mutants`], with each of `volatile` (text a run makes up, such as its own schema prefix)
/// removed from the hashed SQL and from the fragments, so a mutant's id is the same in every run.
pub fn mutants_without(
    model: &str,
    sql: &str,
    max: usize,
    volatile: &[&str],
) -> Result<(String, Vec<Mutant>), String> {
    let strip = |t: &str| {
        volatile
            .iter()
            .filter(|v| !v.is_empty())
            .fold(t.to_string(), |acc, v| acc.replace(v, ""))
    };
    let stmt = parse_one(sql)?;
    let reprinted = stmt.to_string();
    let sites: Vec<(Operator, usize)> = OPERATORS
        .iter()
        .map(|op| {
            let mut m = Mutator::new(*op, None);
            let mut s = stmt.clone();
            let _ = s.visit(&mut m);
            (*op, m.seen)
        })
        .collect();
    let mut out = Vec::new();
    let mut round = 0;
    while out.len() < max && sites.iter().any(|(_, n)| round < *n) {
        for (op, n) in &sites {
            if out.len() >= max {
                break;
            }
            if round >= *n {
                continue;
            }
            let mut m = Mutator::new(*op, Some(round));
            let mut s = stmt.clone();
            let _ = s.visit(&mut m);
            let Some((before, after)) = m.done else {
                continue;
            };
            let text = s.to_string();
            if text == reprinted {
                continue;
            }
            let hash = hex8(&strip(&text));
            out.push(Mutant {
                id: format!("{model}:{}:{round}:{hash}", op.name()),
                operator: *op,
                before: strip(&before),
                after: strip(&after),
                sql: text,
            });
        }
        round += 1;
    }
    Ok((reprinted, out))
}

fn parse_one(sql: &str) -> Result<Statement, String> {
    let mut stmts = Parser::parse_sql(&GenericDialect {}, sql).map_err(|e| e.to_string())?;
    match (stmts.len(), stmts.first()) {
        (1, Some(Statement::Query(_))) => Ok(stmts.remove(0)),
        _ => Err("not exactly one query".into()),
    }
}

fn hex8(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Counts the sites of one operator, or mutates the `target`-th.
struct Mutator {
    op: Operator,
    target: Option<usize>,
    seen: usize,
    done: Option<(String, String)>,
}

impl Mutator {
    fn new(op: Operator, target: Option<usize>) -> Mutator {
        Mutator {
            op,
            target,
            seen: 0,
            done: None,
        }
    }

    /// Whether this site is the one to change (and counts it).
    fn hit(&mut self) -> bool {
        let n = self.seen;
        self.seen += 1;
        self.target == Some(n)
    }

    fn record(&mut self, before: String, after: String) -> ControlFlow<()> {
        self.done = Some((before, after));
        ControlFlow::Break(())
    }
}

impl VisitorMut for Mutator {
    type Break = ();

    fn pre_visit_query(&mut self, q: &mut Query) -> ControlFlow<()> {
        if matches!(self.op, Operator::DropPred | Operator::Join) {
            return select_sites(&mut q.body, self);
        }
        ControlFlow::Continue(())
    }

    fn pre_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
        match self.op {
            Operator::Cmp => {
                if let Expr::BinaryOp { op, .. } = e
                    && let Some(flipped) = flip(op)
                    && self.hit()
                {
                    let before = e.to_string();
                    if let Expr::BinaryOp { op, .. } = e {
                        *op = flipped;
                    }
                    return self.record(before, e.to_string());
                }
            }
            Operator::Const => {
                let changed = match e {
                    Expr::Value(v) => bump(v),
                    _ => None,
                };
                if let Some(changed) = changed
                    && self.hit()
                {
                    let before = e.to_string();
                    *e = Expr::Value(changed);
                    return self.record(before, e.to_string());
                }
            }
            Operator::Null => {
                let replacement = match e {
                    Expr::IsNull(x) => Some(Expr::IsNotNull(x.clone())),
                    Expr::IsNotNull(x) => Some(Expr::IsNull(x.clone())),
                    Expr::Function(f) if f.name.to_string().eq_ignore_ascii_case("coalesce") => {
                        match &f.args {
                            FunctionArguments::List(l) => match l.args.first() {
                                Some(FunctionArg::Unnamed(FunctionArgExpr::Expr(a))) => {
                                    Some(a.clone())
                                }
                                _ => None,
                            },
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(r) = replacement
                    && self.hit()
                {
                    let before = e.to_string();
                    *e = r;
                    return self.record(before, e.to_string());
                }
            }
            Operator::DropPred | Operator::Join => {}
        }
        ControlFlow::Continue(())
    }
}

fn flip(op: &BinaryOperator) -> Option<BinaryOperator> {
    Some(match op {
        BinaryOperator::Lt => BinaryOperator::LtEq,
        BinaryOperator::LtEq => BinaryOperator::Lt,
        BinaryOperator::Gt => BinaryOperator::GtEq,
        BinaryOperator::GtEq => BinaryOperator::Gt,
        BinaryOperator::Eq => BinaryOperator::NotEq,
        BinaryOperator::NotEq => BinaryOperator::Eq,
        _ => return None,
    })
}

fn bump(v: &Value) -> Option<Value> {
    match v {
        Value::Number(n, long) => {
            let changed = match n.parse::<i64>() {
                Ok(i) => (i + 1).to_string(),
                Err(_) if n.contains('.') && n.ends_with(|c: char| c.is_ascii_digit()) => {
                    let last = n.chars().last()?.to_digit(10)?;
                    let mut s = n[..n.len() - 1].to_string();
                    s.push(char::from_digit(if last == 9 { 8 } else { last + 1 }, 10)?);
                    s
                }
                Err(_) => return None,
            };
            Some(Value::Number(changed, *long))
        }
        Value::SingleQuotedString(s) => Some(Value::SingleQuotedString(format!("{s}~"))),
        _ => None,
    }
}

/// `WHERE`, `HAVING` and join sites of every `SELECT` in a query body (the set operations' sides
/// included; subqueries are queries of their own and are visited as such).
fn select_sites(body: &mut SetExpr, m: &mut Mutator) -> ControlFlow<()> {
    match body {
        SetExpr::SetOperation { left, right, .. } => {
            select_sites(left, m)?;
            select_sites(right, m)
        }
        SetExpr::Select(s) => {
            if m.op == Operator::DropPred {
                drop_conjunct(&mut s.selection, m)?;
                drop_conjunct(&mut s.having, m)?;
                for t in &mut s.from {
                    for j in &mut t.joins {
                        let c = match &mut j.join_operator {
                            JoinOperator::Inner(c)
                            | JoinOperator::LeftOuter(c)
                            | JoinOperator::RightOuter(c)
                            | JoinOperator::FullOuter(c) => c,
                            _ => continue,
                        };
                        if let JoinConstraint::On(e) = c {
                            let mut slot = Some(e.clone());
                            if drop_conjunct(&mut slot, m).is_break() {
                                *e = slot.unwrap_or(Expr::Value(Value::Boolean(true)));
                                return ControlFlow::Break(());
                            }
                        }
                    }
                }
            } else {
                for t in &mut s.from {
                    for j in &mut t.joins {
                        let swapped = match &j.join_operator {
                            JoinOperator::Inner(c) => JoinOperator::LeftOuter(c.clone()),
                            JoinOperator::LeftOuter(c) => JoinOperator::Inner(c.clone()),
                            _ => continue,
                        };
                        if m.hit() {
                            let before = join_word(&j.join_operator);
                            j.join_operator = swapped;
                            let after = join_word(&j.join_operator);
                            return m.record(
                                format!("{before} {}", j.relation),
                                format!("{after} {}", j.relation),
                            );
                        }
                    }
                }
            }
            ControlFlow::Continue(())
        }
        SetExpr::Query(q) => select_sites(&mut q.body, m),
        _ => ControlFlow::Continue(()),
    }
}

fn join_word(op: &JoinOperator) -> &'static str {
    match op {
        JoinOperator::Inner(_) => "JOIN",
        JoinOperator::LeftOuter(_) => "LEFT JOIN",
        _ => "?",
    }
}

/// The top-level `AND` operands of an expression, in order.
fn conjuncts(e: &Expr) -> Vec<Expr> {
    match e {
        Expr::BinaryOp {
            left,
            op: BinaryOperator::And,
            right,
        } => {
            let mut v = conjuncts(left);
            v.extend(conjuncts(right));
            v
        }
        Expr::Nested(inner)
            if matches!(
                **inner,
                Expr::BinaryOp {
                    op: BinaryOperator::And,
                    ..
                }
            ) =>
        {
            conjuncts(inner)
        }
        other => vec![other.clone()],
    }
}

fn drop_conjunct(slot: &mut Option<Expr>, m: &mut Mutator) -> ControlFlow<()> {
    let Some(e) = slot.as_ref() else {
        return ControlFlow::Continue(());
    };
    let parts = conjuncts(e);
    for i in 0..parts.len() {
        if m.hit() {
            let before = parts[i].to_string();
            let rest: Vec<Expr> = parts
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != i)
                .map(|(_, p)| p.clone())
                .collect();
            *slot = rest.into_iter().reduce(|a, b| Expr::BinaryOp {
                left: Box::new(a),
                op: BinaryOperator::And,
                right: Box::new(b),
            });
            return m.record(before, "(removed)".into());
        }
    }
    ControlFlow::Continue(())
}

/// What happened to one mutant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum Status {
    /// The comparison found a difference: the data tells this mutant from the model.
    Killed,
    /// The comparison found none.
    Survived,
    /// It did not build, or could not be compared.
    NotRun { why: String },
}

/// One mutant's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutantResult {
    pub id: String,
    pub operator: Operator,
    pub before: String,
    pub after: String,
    #[serde(flatten)]
    pub status: Status,
    /// A person's reason for a surviving mutant (an equivalent one), from the reasons file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A model's mutation check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelMutation {
    /// Why no mutant was trusted (the SQL does not parse, or re-printed it is not equal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_run: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mutants: Vec<MutantResult>,
    pub killed: usize,
    /// Mutants that ran (killed or survived).
    pub scored: usize,
    /// Survivors without a person's reason.
    pub unexplained: usize,
}

impl ModelMutation {
    fn refused(why: String) -> ModelMutation {
        ModelMutation {
            not_run: Some(why),
            mutants: vec![],
            killed: 0,
            scored: 0,
            unexplained: 0,
        }
    }
}

/// The mutation check of one model. `run` builds a statement and compares it with the legacy
/// table; the re-printed statement must compare equal first (the printer control), or no mutant is
/// trusted. `volatile` is text the run made up (its schema prefix): left out of ids, see
/// [`mutants_without`]. `reasons` maps a mutant id to a person's reason it survives.
pub fn check(
    model: &str,
    sql: &str,
    max: usize,
    volatile: &[&str],
    reasons: &BTreeMap<String, String>,
    run: &mut dyn FnMut(&str) -> Result<Outcome, String>,
) -> ModelMutation {
    let (reprinted, ms) = match mutants_without(model, sql, max, volatile) {
        Ok(x) => x,
        Err(e) => return ModelMutation::refused(format!("the SQL does not parse: {e}")),
    };
    match run(&reprinted) {
        Ok(Outcome::Equal { .. }) => {}
        Ok(_) => {
            return ModelMutation::refused(
                "re-printed SQL is not equal: the printer changed its meaning".into(),
            );
        }
        Err(e) => return ModelMutation::refused(format!("re-printed SQL did not build: {e}")),
    }
    let mut out = ModelMutation {
        not_run: None,
        mutants: Vec::new(),
        killed: 0,
        scored: 0,
        unexplained: 0,
    };
    if ms.is_empty() {
        out.not_run = Some("no site for any mutation operator".into());
    }
    for m in ms {
        let status = match run(&m.sql) {
            // Equal up to arrival order (EKOS RFC 0289) did not catch the mutant either.
            Ok(Outcome::Equal { .. } | Outcome::OrderDependent { .. }) => Status::Survived,
            Ok(Outcome::Differs { .. }) => Status::Killed,
            Ok(Outcome::NotVerified { reason }) => Status::NotRun { why: reason },
            Err(e) => Status::NotRun { why: e },
        };
        let reason = reasons.get(&m.id).cloned();
        match &status {
            Status::Killed => {
                out.killed += 1;
                out.scored += 1;
            }
            Status::Survived => {
                out.scored += 1;
                out.unexplained += usize::from(reason.is_none());
            }
            Status::NotRun { .. } => {}
        }
        out.mutants.push(MutantResult {
            id: m.id,
            operator: m.operator,
            before: m.before,
            after: m.after,
            status,
            reason,
        });
    }
    out
}

/// A run's mutation score over its models.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Score {
    pub killed: usize,
    pub scored: usize,
    pub unexplained: usize,
    /// Models whose check ran / was not run.
    pub models: usize,
    pub models_not_run: usize,
}

impl Score {
    pub fn add(&mut self, m: &ModelMutation) {
        self.killed += m.killed;
        self.scored += m.scored;
        self.unexplained += m.unexplained;
        if m.not_run.is_some() && m.scored == 0 {
            self.models_not_run += 1;
        } else {
            self.models += 1;
        }
    }

    /// `K/N killed` with the survivors' state.
    pub fn summary(&self) -> String {
        let mut s = format!("mutants: {}/{} killed", self.killed, self.scored);
        if self.unexplained > 0 {
            s.push_str(&format!(
                ", {} surviving without a reason: the data is too weak there",
                self.unexplained
            ));
        }
        if self.models_not_run > 0 {
            s.push_str(&format!(", {} models not checked", self.models_not_run));
        }
        s
    }
}
