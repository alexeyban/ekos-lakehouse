//! A source query rewritten for Trino (RFC 0204; every engine since EKOS RFC 0280) by a whitelist
//! walker: only the constructs whose meaning is the same in the source engine and in Trino pass;
//! a few are rewritten (PostgreSQL `::` casts and `ILIKE`; MySQL `IFNULL`, backticks; SQL Server
//! `TOP`, `ISNULL`, brackets; Oracle `NVL`, `DECODE`, `FROM DUAL`); anything else stops with its
//! name. Tables become `{{ ref('…') }}`.

use ekos_lakehouse_etl_expr::Gap;
use ekos_lakehouse_etl_rel::SqlEngine;
use sqlparser::ast::{
    BinaryOperator, CastKind, DataType, DateTimeField, ExactNumberInfo, Expr, Function,
    FunctionArg, FunctionArgExpr, FunctionArgumentList, FunctionArguments, GroupByExpr, Ident,
    ObjectName, Query, SelectItem, SetExpr, Statement, TableAlias, TableFactor, TopQuantity,
    UnaryOperator, Value, VisitMut, VisitorMut,
};
use sqlparser::tokenizer::{Token, Tokenizer};
use std::ops::ControlFlow;

/// Functions whose meaning is the same in PostgreSQL and Trino (for the argument types a
/// Table input passes them).
const PG_FUNCTIONS: &[&str] = &[
    "coalesce",
    "nullif",
    "upper",
    "lower",
    "trim",
    "ltrim",
    "rtrim",
    "length",
    "replace",
    "substr",
    "abs",
    "round",
    "ceil",
    "ceiling",
    "floor",
    "sqrt",
    "power",
    "mod",
    "count",
    "sum",
    "avg",
    "min",
    "max",
    "concat",
    "date_trunc",
    "now",
    "lpad",
    "rpad",
    "strpos",
    "row_number",
    "rank",
    "dense_rank",
    "lag",
    "lead",
    "first_value",
    "last_value",
    "stddev_pop",
    "stddev_samp",
    "var_pop",
    "var_samp",
    "bool_and",
    "bool_or",
    "sign",
    "exp",
    "ln",
    "reverse",
];

/// Functions whose meaning is the same in every engine here and in Trino.
const COMMON_FUNCTIONS: &[&str] = &[
    "ltrim",
    "rtrim",
    "coalesce",
    "nullif",
    "upper",
    "lower",
    "replace",
    "abs",
    "ceil",
    "ceiling",
    "floor",
    "sqrt",
    "power",
    "mod",
    "count",
    "sum",
    "min",
    "max",
    "sign",
    "exp",
    "ln",
    "row_number",
    "rank",
    "dense_rank",
    "lag",
    "lead",
    "first_value",
    "last_value",
];

/// MySQL functions with the same meaning in Trino, besides the common ones. `length` is not one
/// (MySQL counts bytes); `concat` is (both return NULL on a NULL argument).
const MYSQL_FUNCTIONS: &[&str] = &[
    "substr",
    "substring",
    "round",
    "avg",
    "concat",
    "lpad",
    "rpad",
    "reverse",
    "if",
    "now",
    "year",
    "month",
    "day",
    "hour",
    "minute",
    "second",
    "stddev_pop",
    "stddev_samp",
    "var_pop",
    "var_samp",
];

/// SQL Server functions with the same meaning in Trino, besides the common ones. `avg` is not
/// one (SQL Server's average of integers is an integer).
const SQLSERVER_FUNCTIONS: &[&str] = &["round", "year", "month", "day", "reverse"];

/// Oracle functions with the same meaning in Trino, besides the common ones.
const ORACLE_FUNCTIONS: &[&str] = &["substr", "round", "avg", "lpad", "rpad"];

/// A function renamed for Trino, same arguments: (engine, source name, Trino name).
const RENAMES: &[(&str, &str, &str)] = &[
    ("mysql", "ifnull", "coalesce"),
    ("mysql", "char_length", "length"),
    ("mysql", "character_length", "length"),
    ("sqlserver", "isnull", "coalesce"),
    ("oracle", "nvl", "coalesce"),
    ("oracle", "instr", "strpos"),
];

/// A function with no arguments written as a Trino special value: (engine, name, Trino).
const NILADIC: &[(&str, &str, &str)] = &[
    ("mysql", "curdate", "current_date"),
    ("mysql", "current_date", "current_date"),
    ("sqlserver", "getdate", "localtimestamp"),
];

const OPERATORS: &[BinaryOperator] = &[
    BinaryOperator::Plus,
    BinaryOperator::Minus,
    BinaryOperator::Multiply,
    BinaryOperator::Divide,
    BinaryOperator::Modulo,
    BinaryOperator::Eq,
    BinaryOperator::NotEq,
    BinaryOperator::Lt,
    BinaryOperator::LtEq,
    BinaryOperator::Gt,
    BinaryOperator::GtEq,
    BinaryOperator::And,
    BinaryOperator::Or,
    BinaryOperator::StringConcat,
];

/// The result of a rewrite.
#[derive(Debug, Clone, PartialEq)]
pub struct Rewritten {
    /// Trino SQL with `{{ ref('model') }}` for each table.
    pub sql: String,
    /// Each rewrite applied, in words.
    pub notes: Vec<String>,
}

struct Walker<'a> {
    engine: &'a SqlEngine,
    resolve: &'a dyn Fn(&ObjectName) -> Result<String, Gap>,
    refs: Vec<String>,
    gap: Option<Gap>,
    notes: Vec<String>,
}

impl Walker<'_> {
    fn stop(&mut self, what: impl Into<String>) -> ControlFlow<()> {
        if self.gap.is_none() {
            self.gap = Some(Gap::new(what));
        }
        ControlFlow::Break(())
    }
    fn note(&mut self, n: &str) {
        if !self.notes.iter().any(|x| x == n) {
            self.notes.push(n.to_string());
        }
    }
}

fn call(name: &str, arg: Expr) -> Expr {
    Expr::Function(Function {
        name: ObjectName(vec![Ident::new(name)]),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::List(FunctionArgumentList {
            duplicate_treatment: None,
            args: vec![FunctionArg::Unnamed(FunctionArgExpr::Expr(arg))],
            clauses: vec![],
        }),
        filter: None,
        null_treatment: None,
        over: None,
        within_group: vec![],
    })
}

/// `ltrim(x, ' ')` / `rtrim(x, ' ')`: spaces only, as the source engines trim.
fn trim_spaces(name: &str, arg: Expr) -> Expr {
    Expr::Function(Function {
        name: ObjectName(vec![Ident::new(produced(name))]),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::List(FunctionArgumentList {
            duplicate_treatment: None,
            args: vec![
                FunctionArg::Unnamed(FunctionArgExpr::Expr(arg)),
                FunctionArg::Unnamed(FunctionArgExpr::Expr(Expr::Value(
                    Value::SingleQuotedString(" ".into()),
                ))),
            ],
            clauses: vec![],
        }),
        filter: None,
        null_treatment: None,
        over: None,
        within_group: vec![],
    })
}

/// A Trino special value written without parentheses (`current_date`).
fn niladic(name: &str) -> Expr {
    Expr::Function(Function {
        name: ObjectName(vec![Ident::new(name)]),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::None,
        filter: None,
        null_treatment: None,
        over: None,
        within_group: vec![],
    })
}

/// The plain arguments of a call, or `None` when one is named, a wildcard or has a clause.
fn plain_args(f: &Function) -> Option<Vec<Expr>> {
    match &f.args {
        FunctionArguments::None => Some(vec![]),
        FunctionArguments::List(l) if l.duplicate_treatment.is_none() && l.clauses.is_empty() => l
            .args
            .iter()
            .map(|a| match a {
                FunctionArg::Unnamed(FunctionArgExpr::Expr(e)) => Some(e.clone()),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

fn number_literal(e: &Expr) -> bool {
    match e {
        Expr::Value(Value::Number(..)) => true,
        Expr::Nested(i) => number_literal(i),
        Expr::UnaryOp { expr, .. } => number_literal(expr),
        _ => false,
    }
}

/// Marks a function this walker wrote, so the walk that follows accepts it; removed from the
/// printed SQL.
const PRODUCED: &str = "ekos_fn_";

fn produced(name: &str) -> String {
    format!("{PRODUCED}{name}")
}

fn integer_type(t: &DataType) -> bool {
    matches!(
        t,
        DataType::Int(_)
            | DataType::Integer(_)
            | DataType::BigInt(_)
            | DataType::SmallInt(_)
            | DataType::TinyInt(_)
            | DataType::Int2(_)
            | DataType::Int4(_)
            | DataType::Int8(_)
    )
}

/// The engine's key in [`RENAMES`] and [`NILADIC`].
fn key(engine: &SqlEngine) -> &'static str {
    engine.lakehouse().unwrap_or("")
}

fn trino_type(t: &DataType, notes: &mut Vec<String>) -> Result<DataType, Gap> {
    use DataType as D;
    Ok(match t {
        D::Text | D::String(_) | D::Varchar(_) | D::CharVarying(_) | D::CharacterVarying(_) => {
            D::Varchar(None)
        }
        D::Char(n) | D::Character(n) => D::Char(*n),
        D::Int(_) | D::Integer(_) | D::Int4(_) => D::Integer(None),
        D::BigInt(_) | D::Int8(_) => D::BigInt(None),
        D::SmallInt(_) | D::Int2(_) => D::SmallInt(None),
        D::Numeric(ExactNumberInfo::None) | D::Decimal(ExactNumberInfo::None) => {
            let n = "an unconstrained numeric is cast as decimal(38, 10)".to_string();
            if !notes.contains(&n) {
                notes.push(n);
            }
            D::Decimal(ExactNumberInfo::PrecisionAndScale(38, 10))
        }
        D::Numeric(i) | D::Decimal(i) => D::Decimal(*i),
        D::Real | D::Float4 => D::Real,
        D::Float(_) | D::Double | D::DoublePrecision | D::Float8 => D::Double,
        D::Boolean | D::Bool => D::Boolean,
        D::Date => D::Date,
        D::Timestamp(p, tz) => D::Timestamp(*p, *tz),
        D::Bytea => D::Varbinary(None),
        D::Uuid => D::Uuid,
        other => return Err(Gap::new(format!("cast to {other}"))),
    })
}

/// A plain column a MySQL `GROUP BY` query selects without grouping or aggregating it.
fn ungrouped_column(s: &sqlparser::ast::Select) -> Option<String> {
    let GroupByExpr::Expressions(groups, _) = &s.group_by else {
        return None;
    };
    if groups.is_empty() {
        return None;
    }
    let last = |e: &Expr| match e {
        Expr::Identifier(i) => Some(i.value.to_lowercase()),
        Expr::CompoundIdentifier(p) => p.last().map(|i| i.value.to_lowercase()),
        _ => None,
    };
    let grouped: Vec<String> = groups.iter().filter_map(last).collect();
    let grouped_text: Vec<String> = groups
        .iter()
        .map(|g| g.to_string().to_lowercase())
        .collect();
    s.projection.iter().find_map(|item| {
        let (e, alias) = match item {
            SelectItem::UnnamedExpr(e) => (e, None),
            SelectItem::ExprWithAlias { expr, alias } => (expr, Some(alias.value.to_lowercase())),
            _ => return None,
        };
        let col = last(e)?;
        let in_group = grouped.contains(&col)
            || grouped_text.contains(&e.to_string().to_lowercase())
            || alias.is_some_and(|a| grouped.contains(&a));
        (!in_group).then(|| e.to_string())
    })
}

/// Whether a function keeps its meaning from `engine` to Trino.
fn allowed(engine: &SqlEngine, name: &str) -> bool {
    if name.starts_with(PRODUCED) {
        return true;
    }
    let own: &[&str] = match engine {
        SqlEngine::Postgres => return PG_FUNCTIONS.contains(&name),
        SqlEngine::MySql => MYSQL_FUNCTIONS,
        SqlEngine::SqlServer => SQLSERVER_FUNCTIONS,
        SqlEngine::Oracle => ORACLE_FUNCTIONS,
        _ => &[],
    };
    COMMON_FUNCTIONS.contains(&name) || own.contains(&name)
}

impl Walker<'_> {
    /// Why `left op right` means something else in Trino, for this engine.
    fn operator_refusal(&self, op: &BinaryOperator, left: &Expr, right: &Expr) -> Option<String> {
        let label = self.engine.label();
        match (self.engine, op) {
            (SqlEngine::MySql, BinaryOperator::StringConcat) => {
                Some("operator `||` (a logical OR in MySQL)".into())
            }
            (SqlEngine::Oracle, BinaryOperator::StringConcat) => Some(
                "operator `||` (Oracle reads a NULL operand as '', Trino returns NULL)".into(),
            ),
            (_, BinaryOperator::Divide) if !self.engine.integer_division_truncates() => {
                Some(format!(
                    "operator `/` ({label} keeps a fraction at its own precision; Trino \
                     truncates integers and keeps the operands' scale)"
                ))
            }
            (SqlEngine::SqlServer, BinaryOperator::Plus)
                if !number_literal(left) && !number_literal(right) =>
            {
                Some(
                    "operator `+` on operands not known to be numbers (SQL Server joins text with it)"
                        .into(),
                )
            }
            _ => None,
        }
    }

    /// The engine's own rewrites and refusals of one expression; `None` when it has none.
    fn engine_expr(&mut self, e: &mut Expr) -> Option<ControlFlow<()>> {
        let engine = key(self.engine);
        match e {
            Expr::Value(Value::DoubleQuotedString(v)) if *self.engine == SqlEngine::MySql => {
                self.note("MySQL \"…\" strings written as '…'");
                *e = Expr::Value(Value::SingleQuotedString(std::mem::take(v)));
                Some(ControlFlow::Continue(()))
            }
            Expr::Value(Value::NationalStringLiteral(v))
                if *self.engine == SqlEngine::SqlServer =>
            {
                self.note("N'…' strings written as '…'");
                *e = Expr::Value(Value::SingleQuotedString(std::mem::take(v)));
                Some(ControlFlow::Continue(()))
            }
            Expr::Value(Value::SingleQuotedString(v))
                if *self.engine == SqlEngine::Oracle && v.is_empty() =>
            {
                Some(self.stop("the literal '' (NULL in Oracle)"))
            }
            Expr::Identifier(i) if *self.engine == SqlEngine::Oracle && i.quote_style.is_none() => {
                match i.value.to_ascii_lowercase().as_str() {
                    "sysdate" | "systimestamp" => {
                        self.note("SYSDATE written as localtimestamp (the Trino session's time)");
                        *e = niladic(&produced("localtimestamp"));
                        Some(ControlFlow::Continue(()))
                    }
                    "rownum" | "rowid" | "level" => {
                        Some(self.stop(format!("Oracle's {}", i.value)))
                    }
                    _ => None,
                }
            }
            Expr::BinaryOp {
                op: BinaryOperator::Spaceship,
                left,
                right,
            } if *self.engine == SqlEngine::MySql => {
                self.note("`<=>` written as IS NOT DISTINCT FROM");
                *e = Expr::IsNotDistinctFrom(left.clone(), right.clone());
                Some(ControlFlow::Continue(()))
            }
            Expr::Cast { data_type, .. }
            | Expr::Convert {
                data_type: Some(data_type),
                ..
            } if *self.engine == SqlEngine::SqlServer && integer_type(data_type) => {
                Some(self.stop(format!(
                    "a cast to {data_type} (SQL Server truncates a fraction, Trino rounds it)"
                )))
            }
            Expr::Convert {
                is_try,
                expr,
                data_type: Some(dt),
                charset: None,
                target_before_value: true,
                styles,
            } if styles.is_empty() => {
                let kind = if *is_try {
                    CastKind::TryCast
                } else {
                    CastKind::Cast
                };
                self.note("CONVERT written as CAST");
                match trino_type(dt, &mut self.notes) {
                    Ok(t) => {
                        *e = Expr::Cast {
                            kind,
                            expr: expr.clone(),
                            data_type: t,
                            format: None,
                        };
                        Some(ControlFlow::Continue(()))
                    }
                    Err(g) => Some(self.stop(g.reason)),
                }
            }
            Expr::Function(f) => {
                let name = f.name.to_string().to_ascii_lowercase();
                if let Some((_, _, to)) = NILADIC
                    .iter()
                    .find(|(en, from, _)| *en == engine && *from == name)
                {
                    if !matches!(plain_args(f).as_deref(), Some([])) {
                        return Some(self.stop(format!("{name}(…) with arguments")));
                    }
                    self.note(&format!("{name}() written as {to}"));
                    *e = niladic(&produced(to));
                    return Some(ControlFlow::Continue(()));
                }
                if let Some((_, _, to)) = RENAMES
                    .iter()
                    .find(|(en, from, _)| *en == engine && *from == name)
                {
                    self.note(&format!("{name}(…) written as {to}(…)"));
                    f.name = ObjectName(vec![Ident::new(produced(to))]);
                    return None;
                }
                match (self.engine, name.as_str()) {
                    (_, "ltrim" | "rtrim") if matches!(plain_args(f).as_deref(), Some([_])) => {
                        let arg = plain_args(f).and_then(|a| a.into_iter().next())?;
                        self.note(&format!(
                            "{name}(x) written as {name}(x, ' ') (Trino's one-argument form also strips tabs and line breaks)"
                        ));
                        *e = trim_spaces(&name, arg);
                        Some(ControlFlow::Continue(()))
                    }
                    (SqlEngine::Postgres, "greatest" | "least") => Some(self.stop(format!(
                        "function {name}(…) (PostgreSQL skips NULL arguments, Trino returns NULL)"
                    ))),
                    (SqlEngine::Postgres, "concat") => {
                        let Some(args) = plain_args(f) else {
                            return Some(self.stop("concat(…) with named arguments"));
                        };
                        self.note("concat(…) arguments wrapped in coalesce(…, '') (PostgreSQL skips NULL arguments)");
                        let args = args
                            .into_iter()
                            .map(|a| {
                                Expr::Function(Function {
                                    name: ObjectName(vec![Ident::new(produced("coalesce"))]),
                                    uses_odbc_syntax: false,
                                    parameters: FunctionArguments::None,
                                    args: FunctionArguments::List(FunctionArgumentList {
                                        duplicate_treatment: None,
                                        args: vec![
                                            FunctionArg::Unnamed(FunctionArgExpr::Expr(a)),
                                            FunctionArg::Unnamed(FunctionArgExpr::Expr(
                                                Expr::Value(Value::SingleQuotedString(String::new())),
                                            )),
                                        ],
                                        clauses: vec![],
                                    }),
                                    filter: None,
                                    null_treatment: None,
                                    over: None,
                                    within_group: vec![],
                                })
                            })
                            .map(|e| FunctionArg::Unnamed(FunctionArgExpr::Expr(e)))
                            .collect();
                        f.name = ObjectName(vec![Ident::new(produced("concat"))]);
                        f.args = FunctionArguments::List(FunctionArgumentList {
                            duplicate_treatment: None,
                            args,
                            clauses: vec![],
                        });
                        None
                    }
                    (SqlEngine::MySql, "instr" | "locate" | "position") => Some(self.stop(format!(
                        "function {name}(…) (MySQL searches text without regard to case under its default collation)"
                    ))),
                    (SqlEngine::SqlServer, "len") => {
                        let args = plain_args(f);
                        let Some([arg]) = args.as_deref() else {
                            return Some(self.stop("len(…) with other than one argument"));
                        };
                        let arg = arg.clone();
                        self.note("LEN(x) written as length(rtrim(x, ' ')) (LEN ignores trailing spaces)");
                        *e = call(&produced("length"), trim_spaces("rtrim", arg));
                        Some(ControlFlow::Continue(()))
                    }
                    (SqlEngine::Oracle, "decode") => {
                        let Some(args) = plain_args(f) else {
                            return Some(self.stop("decode(…) with named arguments"));
                        };
                        if args.len() < 3 {
                            return Some(self.stop("decode(…) with fewer than three arguments"));
                        }
                        self.note("DECODE written as CASE … IS NOT DISTINCT FROM (it matches NULL with NULL)");
                        let subject = args[0].clone();
                        let pairs = &args[1..];
                        let mut conditions = vec![];
                        let mut results = vec![];
                        for p in pairs.chunks(2) {
                            if let [k, v] = p {
                                conditions.push(Expr::IsNotDistinctFrom(
                                    Box::new(subject.clone()),
                                    Box::new(k.clone()),
                                ));
                                results.push(v.clone());
                            }
                        }
                        let else_result = (pairs.len() % 2 == 1)
                            .then(|| Box::new(pairs[pairs.len() - 1].clone()));
                        *e = Expr::Case {
                            operand: None,
                            conditions,
                            results,
                            else_result,
                        };
                        Some(ControlFlow::Continue(()))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

impl VisitorMut for Walker<'_> {
    type Break = ();

    fn pre_visit_query(&mut self, q: &mut Query) -> ControlFlow<()> {
        if !q.locks.is_empty() {
            return self.stop("FOR UPDATE / FOR SHARE");
        }
        if q.offset.is_some() {
            // Trino writes OFFSET before LIMIT; the printer writes it after.
            return self.stop("LIMIT with an offset");
        }
        let has_limit = q.limit.is_some();
        let mut limit = None;
        if let SetExpr::Select(s) = q.body.as_mut() {
            if matches!(s.distinct, Some(sqlparser::ast::Distinct::On(_))) {
                return self.stop("DISTINCT ON");
            }
            if let Some(top) = s.top.take() {
                match (top.quantity, top.percent, top.with_ties, has_limit) {
                    (Some(TopQuantity::Constant(n)), false, false, false) => {
                        self.note("`TOP n` written as LIMIT n");
                        limit = Some(Expr::Value(Value::Number(n.to_string(), false)));
                    }
                    _ => return self.stop("TOP with PERCENT, WITH TIES or an expression"),
                }
            }
            if *self.engine == SqlEngine::Oracle
                && s.from.len() == 1
                && s.from[0].joins.is_empty()
                && matches!(&s.from[0].relation, TableFactor::Table { name, .. }
                    if name.to_string().eq_ignore_ascii_case("dual"))
            {
                self.note("`FROM DUAL` dropped");
                s.from.clear();
            }
            if *self.engine == SqlEngine::MySql
                && let Some(c) = ungrouped_column(s)
            {
                return self.stop(format!(
                    "`{c}` is selected but not grouped (MySQL returns any row's value)"
                ));
            }
        }
        if limit.is_some() {
            q.limit = limit;
        }
        ControlFlow::Continue(())
    }

    fn pre_visit_table_factor(&mut self, f: &mut TableFactor) -> ControlFlow<()> {
        match f {
            TableFactor::Table {
                name,
                alias,
                args,
                with_hints,
                ..
            } => {
                if args.is_some() {
                    return self.stop(format!("table function {name}"));
                }
                if !with_hints.is_empty() {
                    return self.stop("table hints");
                }
                let model = match (self.resolve)(name) {
                    Ok(m) => m,
                    Err(g) => {
                        self.gap = Some(g);
                        return ControlFlow::Break(());
                    }
                };
                if alias.is_none() {
                    // Keep `orders.id` valid once `orders` is a ref.
                    let last = name.0.last().cloned().unwrap_or_else(|| Ident::new("t"));
                    *alias = Some(TableAlias {
                        name: last,
                        columns: vec![],
                    });
                }
                let placeholder = format!("ekos_ref_{}", self.refs.len());
                self.refs.push(model);
                *name = ObjectName(vec![Ident::new(placeholder)]);
                ControlFlow::Continue(())
            }
            TableFactor::Derived { lateral: true, .. } => self.stop("LATERAL"),
            TableFactor::Derived { .. } | TableFactor::NestedJoin { .. } => {
                ControlFlow::Continue(())
            }
            other => self.stop(format!("FROM item `{other}`")),
        }
    }

    fn pre_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
        // `schema.table.column`: the table is now a ref aliased by its own name, so the column
        // is `table.column` (Trino resolves a qualifier against the FROM item's alias only).
        if let Expr::CompoundIdentifier(parts) = e
            && parts.len() > 2
        {
            let keep = parts.split_off(parts.len() - 2);
            *parts = keep;
        }
        if let Some(flow) = self.engine_expr(e) {
            return flow;
        }
        match e {
            Expr::Identifier(_)
            | Expr::CompoundIdentifier(_)
            | Expr::Value(_)
            | Expr::Nested(_)
            | Expr::IsNull(_)
            | Expr::IsNotNull(_)
            | Expr::IsTrue(_)
            | Expr::IsFalse(_)
            | Expr::IsNotTrue(_)
            | Expr::IsNotFalse(_)
            | Expr::IsDistinctFrom(..)
            | Expr::IsNotDistinctFrom(..)
            | Expr::Between { .. }
            | Expr::InList { .. }
            | Expr::InSubquery { .. }
            | Expr::Case { .. }
            | Expr::Subquery(_)
            | Expr::Exists { .. }
            | Expr::Tuple(_)
            | Expr::TypedString { .. } => ControlFlow::Continue(()),
            Expr::Like {
                escape_char: None,
                any: false,
                ..
            } => ControlFlow::Continue(()),
            Expr::BinaryOp { op, left, right } => {
                if let Some(why) = self.operator_refusal(op, left, right) {
                    return self.stop(why);
                }
                if OPERATORS.contains(op) {
                    ControlFlow::Continue(())
                } else {
                    self.stop(format!("operator `{op}`"))
                }
            }
            Expr::UnaryOp { op, .. } => match op {
                UnaryOperator::Not | UnaryOperator::Minus | UnaryOperator::Plus => {
                    ControlFlow::Continue(())
                }
                other => self.stop(format!("operator `{other}`")),
            },
            Expr::ILike {
                negated,
                any: false,
                expr,
                pattern,
                escape_char: None,
            } => {
                self.note("ILIKE written as lower(…) LIKE lower(…)");
                let l = call("lower", (**expr).clone());
                let r = call("lower", (**pattern).clone());
                *e = Expr::Like {
                    negated: *negated,
                    any: false,
                    expr: Box::new(l),
                    pattern: Box::new(r),
                    escape_char: None,
                };
                ControlFlow::Continue(())
            }
            Expr::Cast {
                kind,
                data_type,
                format: None,
                ..
            } => {
                match kind {
                    CastKind::DoubleColon => {
                        self.note("`::` casts written as CAST");
                        *kind = CastKind::Cast;
                    }
                    CastKind::Cast | CastKind::TryCast => {}
                    CastKind::SafeCast => return self.stop("SAFE_CAST"),
                }
                match trino_type(data_type, &mut self.notes) {
                    Ok(t) => {
                        *data_type = t;
                        ControlFlow::Continue(())
                    }
                    Err(g) => self.stop(g.reason),
                }
            }
            Expr::Extract { field, .. } => match field {
                DateTimeField::Year
                | DateTimeField::Quarter
                | DateTimeField::Month
                | DateTimeField::Day
                | DateTimeField::Hour
                | DateTimeField::Minute
                | DateTimeField::Second => ControlFlow::Continue(()),
                other => self.stop(format!(
                    "EXTRACT({other}) (the engines number it differently)"
                )),
            },
            Expr::Substring { special, .. } => {
                *special = true;
                ControlFlow::Continue(())
            }
            Expr::Function(f) => {
                let name = f.name.to_string().to_ascii_lowercase();
                if f.filter.is_some() || !f.within_group.is_empty() {
                    return self.stop(format!("{name}(…) with FILTER / WITHIN GROUP"));
                }
                if allowed(self.engine, &name) {
                    ControlFlow::Continue(())
                } else {
                    self.stop(format!(
                        "function {name}(…) has no checked Trino equivalent"
                    ))
                }
            }
            other => {
                let text = other.to_string();
                let short: String = text.chars().take(60).collect();
                self.stop(format!("the expression `{short}`"))
            }
        }
    }
}

/// Rewrites `sql`, written for `engine`, for Trino. `resolve` turns each table into a dbt model
/// name.
pub fn to_trino(
    engine: &SqlEngine,
    sql: &str,
    resolve: &dyn Fn(&ObjectName) -> Result<String, Gap>,
) -> Result<Rewritten, Gap> {
    // Snowflake and H2 get the shared core only (no function of their own); an engine this
    // walker knows nothing of is refused.
    if matches!(engine, SqlEngine::Other(_)) {
        return Err(Gap::new(format!(
            "no SQL rewrite for {} yet (RFC 0280 scope)",
            engine.label()
        )));
    }
    // A value folded from code that is known only at run time (`{{globalMap.get(…)}}`): Jinja
    // would read it as an expression.
    if let Some(at) = sql.find("{{").or_else(|| sql.find("{%")) {
        let hole: String = sql[at..].chars().take(50).collect();
        return Err(Gap::new(format!(
            "a value known only at run time (`{hole}`) (RFC 0285)"
        )));
    }
    let dialect = engine.parser();
    let mut stmts = sqlparser::parser::Parser::parse_sql(dialect.as_ref(), sql)
        .map_err(|e| Gap::new(format!("the SQL does not parse as {}: {e}", engine.label())))?;
    if stmts.len() != 1 {
        return Err(Gap::new("more than one statement"));
    }
    let mut stmt = stmts.remove(0);
    if !matches!(stmt, Statement::Query(_)) {
        return Err(Gap::new("not a query"));
    }
    let mut w = Walker {
        engine,
        resolve,
        refs: Vec::new(),
        gap: None,
        notes: Vec::new(),
    };
    let _ = stmt.visit(&mut w);
    if let Some(g) = w.gap {
        return Err(g);
    }
    let mut out = requote(engine, &stmt.to_string())?.replace(PRODUCED, "");
    if engine.compares_text_without_case() {
        w.notes.push(format!(
            "{} compares text without regard to case under its default collation; Trino compares \
             it exactly",
            engine.label()
        ));
    }
    // Longest placeholder first, so ekos_ref_1 does not eat ekos_ref_10.
    for (i, model) in w.refs.iter().enumerate().rev() {
        out = out.replace(
            &format!("ekos_ref_{i}"),
            &format!("{{{{ ref('{model}') }}}}"),
        );
    }
    Ok(Rewritten {
        sql: out,
        notes: w.notes,
    })
}

/// MySQL's `` `name` `` and SQL Server's `[name]` written as Trino's `"name"`.
fn requote(engine: &SqlEngine, sql: &str) -> Result<String, Gap> {
    if !matches!(engine, SqlEngine::MySql | SqlEngine::SqlServer) {
        return Ok(sql.to_string());
    }
    let dialect = engine.parser();
    let tokens = Tokenizer::new(dialect.as_ref(), sql)
        .tokenize()
        .map_err(|e| Gap::new(format!("the rewritten SQL does not tokenize: {e}")))?;
    let mut out = String::with_capacity(sql.len());
    for t in tokens {
        match t {
            Token::Word(mut w) if matches!(w.quote_style, Some('`') | Some('[')) => {
                if w.value.contains('"') {
                    return Err(Gap::new(format!(
                        "the name `{}` holds a double quote",
                        w.value
                    )));
                }
                w.quote_style = Some('"');
                out.push_str(&Token::Word(w).to_string());
            }
            other => out.push_str(&other.to_string()),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(n: &ObjectName) -> Result<String, Gap> {
        let t = n.0.last().unwrap().value.to_lowercase();
        if t == "secret" {
            Err(Gap::new("`secret` is not in the plan"))
        } else {
            Ok(format!("public__{t}"))
        }
    }

    #[test]
    fn rewrites_tables_casts_and_ilike() {
        let r = to_trino(
            &SqlEngine::Postgres,
            "SELECT o.id, o.total::numeric AS t, orders.status FROM public.orders o JOIN customers ON customers.id = o.customer_id WHERE customers.name ILIKE 'a%' AND substring(o.code FROM 2 FOR 3) = 'x'",
            &resolve,
        )
        .unwrap();
        assert_eq!(
            r.sql,
            "SELECT o.id, CAST(o.total AS DECIMAL(38,10)) AS t, orders.status FROM {{ ref('public__orders') }} AS o JOIN {{ ref('public__customers') }} AS customers ON customers.id = o.customer_id WHERE lower(customers.name) LIKE lower('a%') AND SUBSTRING(o.code, 2, 3) = 'x'"
        );
        assert_eq!(r.notes.len(), 3, "{:?}", r.notes);
    }

    #[test]
    fn a_column_qualified_by_schema_and_table_is_qualified_by_the_table() {
        let r = to_trino(
            &SqlEngine::Postgres,
            "SELECT \"S\".\"T\".\"A\" FROM \"S\".\"T\" WHERE \"S\".\"T\".\"B\" = 1",
            &resolve,
        )
        .unwrap();
        assert_eq!(
            r.sql,
            "SELECT \"T\".\"A\" FROM {{ ref('public__t') }} AS \"T\" WHERE \"T\".\"B\" = 1"
        );
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        for (sql, why) in [
            ("select distinct on (a) a from t", "DISTINCT ON"),
            ("select to_char(d, 'YYYY') from t", "to_char"),
            ("select a from t where a ~ 'x'", "operator"),
            ("select extract(dow from d) from t", "EXTRACT"),
            ("select a from secret", "not in the plan"),
            ("select * from t for update", "FOR UPDATE"),
            ("select x::interval from t", "cast to"),
        ] {
            let g = to_trino(&SqlEngine::Postgres, sql, &resolve).unwrap_err();
            assert!(g.reason.contains(why), "{sql}: {g}");
        }
    }

    #[test]
    fn ten_or_more_tables_keep_their_refs_apart() {
        let sql = (0..11)
            .map(|i| format!("select a from t{i}"))
            .collect::<Vec<_>>()
            .join(" union all ");
        let r = to_trino(&SqlEngine::Postgres, &sql, &resolve).unwrap();
        assert!(
            r.sql.contains("ref('public__t10')") && r.sql.contains("ref('public__t1')"),
            "{}",
            r.sql
        );
    }

    fn ok(engine: SqlEngine, sql: &str) -> Rewritten {
        to_trino(&engine, sql, &resolve).unwrap_or_else(|g| panic!("{sql}: {g}"))
    }

    fn refused(engine: SqlEngine, sql: &str) -> String {
        to_trino(&engine, sql, &resolve)
            .map(|r| panic!("{sql} was rewritten: {}", r.sql))
            .unwrap_err()
            .reason
    }

    #[test]
    fn mysql_rewrites() {
        for (sql, want) in [
            (
                "SELECT `p`.`id`, IFNULL(p.name, \"none\") AS n FROM `marlo`.`projects` p",
                "SELECT \"p\".\"id\", coalesce(p.name, 'none') AS n FROM {{ ref('public__projects') }} AS p",
            ),
            (
                "SELECT IF(a > 1, 'x', 'y'), CHAR_LENGTH(b), CURDATE() FROM t",
                "SELECT IF(a > 1, 'x', 'y'), length(b), current_date FROM {{ ref('public__t') }} AS t",
            ),
            (
                "SELECT a FROM t WHERE a <=> b",
                "SELECT a FROM {{ ref('public__t') }} AS t WHERE a IS NOT DISTINCT FROM b",
            ),
            (
                "SELECT a, count(*) FROM t GROUP BY a",
                "SELECT a, count(*) FROM {{ ref('public__t') }} AS t GROUP BY a",
            ),
        ] {
            assert_eq!(ok(SqlEngine::MySql, sql).sql, want, "{sql}");
        }
        let r = ok(SqlEngine::MySql, "SELECT a FROM t");
        assert!(
            r.notes.iter().any(|n| n.contains("without regard to case")),
            "{:?}",
            r.notes
        );
    }

    #[test]
    fn mysql_refusals() {
        for (sql, why) in [
            ("SELECT a / b FROM t", "operator `/`"),
            ("SELECT a / 3.0 FROM t", "operator `/`"),
            ("SELECT instr(a, 'b') FROM t", "without regard to case"),
            ("SELECT a || b FROM t", "logical OR"),
            (
                "SELECT a, b, count(*) FROM t GROUP BY a",
                "`b` is selected but not grouped",
            ),
            ("SELECT length(a) FROM t", "length"),
            ("SELECT a DIV b FROM t", "DIV"),
            ("SELECT a FROM t LIMIT 5, 10", "offset"),
            ("SELECT date_format(d, '%Y') FROM t", "date_format"),
        ] {
            let g = refused(SqlEngine::MySql, sql);
            assert!(g.contains(why), "{sql}: {g}");
        }
    }

    #[test]
    fn sqlserver_rewrites() {
        for (sql, want) in [
            (
                "SELECT TOP 10 [o].[id], ISNULL(o.n, N'x') FROM [dbo].[orders] o",
                "SELECT \"o\".\"id\", coalesce(o.n, 'x') FROM {{ ref('public__orders') }} AS o LIMIT 10",
            ),
            (
                "SELECT LEN(a), GETDATE(), CONVERT(VARCHAR(10), b) FROM t",
                "SELECT length(rtrim(a, ' ')), localtimestamp, CAST(b AS VARCHAR) FROM {{ ref('public__t') }} AS t",
            ),
            (
                "SELECT a + 1, a / b FROM t",
                "SELECT a + 1, a / b FROM {{ ref('public__t') }} AS t",
            ),
        ] {
            assert_eq!(ok(SqlEngine::SqlServer, sql).sql, want, "{sql}");
        }
    }

    #[test]
    fn sqlserver_refusals() {
        for (sql, why) in [
            ("SELECT a + b FROM t", "operator `+`"),
            (
                "SELECT CONVERT(VARCHAR(10), d, 103) FROM t",
                "the expression",
            ),
            ("SELECT a FROM t WITH (NOLOCK)", "table hints"),
            ("SELECT TOP 10 PERCENT a FROM t", "PERCENT"),
            ("SELECT avg(a) FROM t", "avg"),
            ("SELECT CONVERT(INT, d) FROM t", "truncates"),
            ("SELECT CAST(d AS BIGINT) FROM t", "truncates"),
        ] {
            let g = refused(SqlEngine::SqlServer, sql);
            assert!(g.contains(why), "{sql}: {g}");
        }
    }

    #[test]
    fn oracle_rewrites_and_refusals() {
        for (sql, want) in [
            (
                "SELECT NVL(a, 0), DECODE(s, 'A', 1, 'B', 2, 0) FROM t",
                "SELECT coalesce(a, 0), CASE WHEN s IS NOT DISTINCT FROM 'A' THEN 1 WHEN s IS NOT DISTINCT FROM 'B' THEN 2 ELSE 0 END FROM {{ ref('public__t') }} AS t",
            ),
            ("SELECT SYSDATE FROM DUAL", "SELECT localtimestamp"),
        ] {
            assert_eq!(ok(SqlEngine::Oracle, sql).sql, want, "{sql}");
        }
        for (sql, why) in [
            ("SELECT a || b FROM t", "operator `||`"),
            ("SELECT a FROM t WHERE ROWNUM < 10", "ROWNUM"),
            ("SELECT a FROM t WHERE b = ''", "the literal ''"),
            ("SELECT a / b FROM t", "operator `/`"),
        ] {
            let g = refused(SqlEngine::Oracle, sql);
            assert!(g.contains(why), "{sql}: {g}");
        }
    }

    #[test]
    fn a_run_time_value_is_refused_before_jinja_sees_it() {
        for e in [SqlEngine::Postgres, SqlEngine::MySql] {
            let g = refused(
                e,
                "SELECT id FROM t WHERE d > '{{(String)globalMap.get(\"lastEtlTime\")}}'",
            );
            assert!(g.starts_with("a value known only at run time"), "{g}");
        }
    }

    #[test]
    fn snowflake_and_h2_get_the_core_and_unknown_engines_nothing() {
        for e in [SqlEngine::Snowflake, SqlEngine::H2] {
            assert_eq!(
                ok(e.clone(), "SELECT a, coalesce(b, 0) FROM t").sql,
                "SELECT a, coalesce(b, 0) FROM {{ ref('public__t') }} AS t"
            );
            assert!(refused(e.clone(), "SELECT a / b FROM t").contains("operator `/`"));
            assert!(refused(e, "SELECT to_varchar(a) FROM t").contains("to_varchar"));
        }
        assert_eq!(
            refused(SqlEngine::Other("access".into()), "SELECT a FROM t"),
            "no SQL rewrite for access yet (RFC 0280 scope)"
        );
    }

    #[test]
    fn postgres_keeps_its_rules_and_gains_no_collation_note() {
        let r = ok(SqlEngine::Postgres, "SELECT a FROM t");
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        assert!(refused(SqlEngine::Postgres, "SELECT ifnull(a, 1) FROM t").contains("ifnull"));
        assert!(
            refused(SqlEngine::Postgres, "SELECT greatest(a, b) FROM t").contains("skips NULL")
        );
        assert!(refused(SqlEngine::Postgres, "SELECT least(a, b) FROM t").contains("skips NULL"));
        assert_eq!(
            ok(SqlEngine::Postgres, "SELECT concat(a, 'x', b) FROM t").sql,
            "SELECT concat(coalesce(a, ''), coalesce('x', ''), coalesce(b, '')) FROM {{ ref('public__t') }} AS t"
        );
        assert!(
            refused(SqlEngine::Postgres, "SELECT a FROM t LIMIT 5 OFFSET 2").contains("offset")
        );
    }
}
