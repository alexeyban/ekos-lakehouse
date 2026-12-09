//! A source query rewritten for Trino (RFC 0204; every engine since EKOS RFC 0280) by a whitelist
//! walker: only the constructs whose meaning is the same in the source engine and in Trino pass;
//! a few are rewritten (PostgreSQL `::` casts and `ILIKE`; MySQL `IFNULL`, backticks; SQL Server
//! `TOP`, `ISNULL`, brackets; Oracle `NVL`, `DECODE`, `FROM DUAL`); anything else stops with its
//! name. Tables become `{{ ref('…') }}`.

use ekos_lakehouse_etl_expr::var::typed_var_call as var_call;
use ekos_lakehouse_etl_expr::{Gap, KType, RunValue};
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
    /// The run-time values the SQL reads through `ekos_var` (EKOS RFC 0285), in order.
    pub vars: Vec<String>,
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

/// A walker-written function call (`ekos_fn_<name>`) over plain arguments.
fn produced_call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Function(Function {
        name: ObjectName(vec![Ident::new(produced(name))]),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::List(FunctionArgumentList {
            duplicate_treatment: None,
            args: args
                .into_iter()
                .map(|a| FunctionArg::Unnamed(FunctionArgExpr::Expr(a)))
                .collect(),
            clauses: vec![],
        }),
        filter: None,
        null_treatment: None,
        over: None,
        within_group: vec![],
    })
}

/// MySQL's text of a value inside CONCAT (EKOS RFC 0286, found running both engines): a number
/// printed as text, NULL kept — `if(x IS NULL, NULL, format('%s', x))`. Trino's `concat` refuses a
/// number, and its CAST prints a double in scientific notation. A string literal is itself.
fn as_text(e: Expr) -> Expr {
    if matches!(e, Expr::Value(Value::SingleQuotedString(_))) {
        return e;
    }
    produced_call(
        "if",
        vec![
            Expr::IsNull(Box::new(e.clone())),
            Expr::Value(Value::Null),
            produced_call(
                "format",
                vec![Expr::Value(Value::SingleQuotedString("%s".into())), e],
            ),
        ],
    )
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
    /// MySQL `group_concat([DISTINCT] a [, b …] [ORDER BY …] [SEPARATOR s])` (EKOS RFC 0286):
    /// `CASE WHEN count(x) = 0 THEN NULL ELSE array_join(array_agg([DISTINCT] x [ORDER BY …]), s) END`,
    /// where `x` is the arguments concatenated. MySQL skips a NULL value (so does `array_join`) and
    /// returns NULL for a group with none (the CASE); it cuts the result at `group_concat_max_len` (1 024 bytes by
    /// default), which Trino does not.
    fn group_concat(&mut self, e: &mut Expr) -> ControlFlow<()> {
        use sqlparser::ast::{DuplicateTreatment, FunctionArgumentClause, Value as V};
        let Expr::Function(f) = e else {
            return ControlFlow::Continue(());
        };
        if f.over.is_some() || f.filter.is_some() {
            return self.stop("group_concat(…) as a window or with FILTER");
        }
        let FunctionArguments::List(list) = &f.args else {
            return self.stop("group_concat without arguments");
        };
        let distinct = matches!(list.duplicate_treatment, Some(DuplicateTreatment::Distinct));
        let mut args = Vec::new();
        for a in &list.args {
            match a {
                FunctionArg::Unnamed(FunctionArgExpr::Expr(x)) => args.push(x.clone()),
                _ => return self.stop("group_concat(…) with a named or wildcard argument"),
            }
        }
        let mut order = Vec::new();
        let mut separator = ",".to_string();
        for c in &list.clauses {
            match c {
                FunctionArgumentClause::OrderBy(o) => order = o.clone(),
                FunctionArgumentClause::Separator(V::SingleQuotedString(v))
                | FunctionArgumentClause::Separator(V::DoubleQuotedString(v)) => {
                    separator = v.clone()
                }
                other => return self.stop(format!("group_concat(…) with `{other}`")),
            }
        }
        let value = match args.len() {
            0 => return self.stop("group_concat() without an argument"),
            1 => args.remove(0),
            _ => produced_call("concat", args.into_iter().map(as_text).collect()),
        };
        let agg = |distinct: bool, order: Vec<sqlparser::ast::OrderByExpr>| {
            Expr::Function(Function {
                name: ObjectName(vec![Ident::new(produced("array_agg"))]),
                uses_odbc_syntax: false,
                parameters: FunctionArguments::None,
                args: FunctionArguments::List(FunctionArgumentList {
                    duplicate_treatment: distinct.then_some(DuplicateTreatment::Distinct),
                    args: vec![FunctionArg::Unnamed(FunctionArgExpr::Expr(value.clone()))],
                    clauses: if order.is_empty() {
                        vec![]
                    } else {
                        vec![FunctionArgumentClause::OrderBy(order)]
                    },
                }),
                filter: None,
                null_treatment: None,
                over: None,
                within_group: vec![],
            })
        };
        // DISTINCT: Trino orders a DISTINCT aggregate only by its argument, so the distinct values
        // are sorted as an array — by the value itself (MySQL's numeric order stays numeric).
        let array = if distinct {
            match order.as_slice() {
                [] => agg(true, vec![]),
                [o] if o.expr == value => {
                    let sorted = produced_call("array_sort", vec![agg(true, vec![])]);
                    if o.asc == Some(false) {
                        produced_call("reverse", vec![sorted])
                    } else {
                        sorted
                    }
                }
                _ => {
                    return self.stop(
                        "group_concat(DISTINCT …) ordered by another expression (Trino refuses it)",
                    );
                }
            }
        } else {
            agg(false, order.clone())
        };
        let joined = produced_call(
            "array_join",
            vec![array, Expr::Value(V::SingleQuotedString(separator))],
        );
        // No value but NULLs: MySQL's NULL (array_join omits NULL elements and would give '').
        let count = produced_call("count", vec![value]);
        *e = Expr::Case {
            operand: None,
            conditions: vec![Expr::BinaryOp {
                left: Box::new(count),
                op: BinaryOperator::Eq,
                right: Box::new(Expr::Value(V::Number("0".into(), false))),
            }],
            results: vec![Expr::Value(V::Null)],
            else_result: Some(Box::new(joined)),
        };
        self.note("group_concat(…) written as array_join(array_agg(…)); MySQL cuts the result at group_concat_max_len (1 024 bytes by default), Trino does not");
        if order.is_empty() {
            self.note("group_concat(…) without ORDER BY: the order of the values is arbitrary in both engines");
        }
        ControlFlow::Continue(())
    }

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
                    (SqlEngine::MySql, "group_concat") => Some(self.group_concat(e)),
                    (SqlEngine::MySql, "concat") => {
                        let Some(args) = plain_args(f) else {
                            return Some(self.stop("concat(…) with named arguments"));
                        };
                        self.note("MySQL CONCAT prints numbers as text: each argument through format('%s', …)");
                        *e = produced_call("concat", args.into_iter().map(as_text).collect());
                        Some(ControlFlow::Continue(()))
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
                // A function this walker wrote (`ekos_fn_…`, group_concat's FILTER) is its own.
                if (f.filter.is_some() || !f.within_group.is_empty()) && !name.starts_with(PRODUCED)
                {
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
    to_trino_with(engine, sql, resolve, &[])
}

/// A hole's marker in the text the parser sees.
const HOLE: &str = "ekos_hole_";
/// A run-time value's placeholder once it is placed: an identifier the printed SQL holds until
/// the `ekos_var` call replaces it.
const PLACED: &str = "ekos_var_ph_";

/// Turns the holes of a query (`{{<source>}}`) whose source is one of `vars` into markers the
/// parser reads as identifiers or inside string literals; any other hole stops (EKOS RFC 0285).
fn mark_holes(sql: &str, vars: &[RunValue]) -> Result<(String, Vec<RunValue>), Gap> {
    let mut out = String::new();
    let mut used: Vec<RunValue> = Vec::new();
    let mut rest = sql;
    while let Some(at) = rest.find("{{").or_else(|| rest.find("{%")) {
        let hole_text = &rest[at..];
        // The hole of a known source (`{{${X}}}` holds braces of its own), else up to `}}`.
        let Some(v) = vars
            .iter()
            .find(|v| hole_text.starts_with(&format!("{{{{{}}}}}", v.source)))
        else {
            let inner = hole_text
                .strip_prefix("{{")
                .and_then(|h| h.find("}}").map(|e| &h[..e]))
                .unwrap_or(hole_text);
            let hole: String = inner.chars().take(46).collect();
            // No braces in the reason: a model disabled for it quotes it in a comment, and dbt
            // renders Jinja in comments.
            let hole = hole.replace(['{', '}'], "");
            return Err(Gap::new(format!(
                "a value known only at run time (`{hole}`) (RFC 0285)"
            )));
        };
        let i = match used.iter().position(|u| u.source == v.source) {
            Some(i) => i,
            None => {
                used.push(v.clone());
                used.len() - 1
            }
        };
        out.push_str(&rest[..at]);
        out.push_str(&format!("{HOLE}{i}_"));
        rest = &rest[at + v.source.len() + 4..];
    }
    out.push_str(rest);
    Ok((out, used))
}

/// Places the marked holes: a string literal holding markers becomes the concatenation of its
/// text and the values (as text: the job pasted the value's text between the quotes); a bare
/// marker becomes the value when it is a number. Anything else is left, and found after printing.
struct Holes<'a> {
    vars: &'a [RunValue],
    /// Placed values' Jinja, by placeholder index.
    placed: Vec<String>,
    used: Vec<String>,
    gap: Option<Gap>,
}

impl Holes<'_> {
    fn index(marker: &str) -> Option<usize> {
        marker.strip_prefix(HOLE)?.strip_suffix('_')?.parse().ok()
    }

    fn place(&mut self, jinja: String, name: &str) -> Expr {
        self.placed.push(jinja);
        if !self.used.iter().any(|u| u == name) {
            self.used.push(name.to_string());
        }
        Expr::Identifier(Ident::new(format!("{PLACED}{}_", self.placed.len() - 1)))
    }

    /// `'a{m}b'` → `('a' || <value> || 'b')`, with each value as text.
    fn literal(&mut self, text: &str) -> Option<Expr> {
        let mut parts: Vec<String> = Vec::new();
        let mut names = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find(HOLE) {
            let after = &rest[at..];
            let end = after[HOLE.len()..].find('_')? + HOLE.len() + 1;
            let v = self.vars.get(Self::index(&after[..end])?)?;
            if at > 0 {
                parts.push(ekos_lakehouse_etl_expr::quote_str(&rest[..at]));
            }
            parts.push(var_call(&v.name, KType::String, v.default.as_deref()));
            names.push(v.name.clone());
            rest = &after[end..];
        }
        if !rest.is_empty() {
            parts.push(ekos_lakehouse_etl_expr::quote_str(rest));
        }
        let jinja = if parts.len() == 1 {
            parts.remove(0)
        } else {
            format!("({})", parts.join(" || "))
        };
        let first = names.first()?.clone();
        let e = self.place(jinja, &first);
        for n in names.iter().skip(1) {
            if !self.used.contains(n) {
                self.used.push(n.clone());
            }
        }
        Some(e)
    }
}

impl VisitorMut for Holes<'_> {
    type Break = ();

    fn pre_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
        match e {
            Expr::Value(Value::SingleQuotedString(s)) if s.contains(HOLE) => {
                let text = s.clone();
                match self.literal(&text) {
                    Some(placed) => *e = placed,
                    None => {
                        self.gap = Some(Gap::new(
                            "a run-time value inside a literal the walker cannot split",
                        ));
                        return ControlFlow::Break(());
                    }
                }
            }
            Expr::Identifier(i) if i.quote_style.is_none() => {
                if let Some(v) = Self::index(&i.value)
                    .and_then(|k| self.vars.get(k))
                    .cloned()
                {
                    // A value of unknown type (a Kettle variable is text the job pastes) is a
                    // number where it stands bare: `ekos_var` refuses anything else.
                    let ty = if v.ty == KType::Unknown {
                        KType::Number
                    } else {
                        v.ty
                    };
                    if !matches!(ty, KType::Integer | KType::Number | KType::BigNumber) {
                        self.gap = Some(Gap::new(format!(
                            "`{}` is pasted into the SQL text unquoted: it builds SQL text (RFC 0285)",
                            v.source
                        )));
                        return ControlFlow::Break(());
                    }
                    let jinja = var_call(&v.name, ty, v.default.as_deref());
                    *e = self.place(jinja, &v.name);
                }
            }
            _ => {}
        }
        ControlFlow::Continue(())
    }
}

/// [`to_trino`] for a query whose text holds run-time values as holes `{{<source>}}` (EKOS
/// RFC 0285): each hole whose source is one of `vars` is read by `ekos_var` — the whole of a
/// string literal or part of one (as text), or a bare number; a hole that names a table, builds
/// SQL text, or is not in `vars` stops.
pub fn to_trino_with(
    engine: &SqlEngine,
    sql: &str,
    resolve: &dyn Fn(&ObjectName) -> Result<String, Gap>,
    vars: &[RunValue],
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
    // would read it as an expression. A run-time value the caller names is a marker.
    let (marked, hole_vars) = mark_holes(sql, vars)?;
    let sql = marked.as_str();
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
    let mut holes = Holes {
        vars: &hole_vars,
        placed: Vec::new(),
        used: Vec::new(),
        gap: None,
    };
    if !hole_vars.is_empty() {
        let _ = stmt.visit(&mut holes);
        if let Some(g) = holes.gap {
            return Err(g);
        }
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
    // A placed value is `ekos_var_ph_<i>_` (the trailing `_` keeps 1 from matching 10), quoted
    // or not, in either case (Oracle names fold to upper case).
    for (i, jinja) in holes.placed.iter().enumerate() {
        let ph = format!("{PLACED}{i}_");
        for form in [
            format!("\"{ph}\""),
            format!("\"{}\"", ph.to_ascii_uppercase()),
            ph.clone(),
            ph.to_ascii_uppercase(),
        ] {
            out = out.replace(&form, jinja);
        }
    }
    if let Some(at) = out.to_ascii_lowercase().find(HOLE) {
        let i = Holes::index(
            &out[at..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
                .to_ascii_lowercase(),
        );
        let what = i
            .and_then(|i| hole_vars.get(i))
            .map_or("a run-time value".to_string(), |v| {
                format!("`{}`", v.source)
            });
        return Err(Gap::new(format!(
            "{what} names a table or builds SQL text (RFC 0285)"
        )));
    }
    if !holes.used.is_empty() {
        w.notes.push(format!(
            "reads run-time values through dbt vars: {}",
            holes.used.join(", ")
        ));
    }
    Ok(Rewritten {
        sql: out,
        notes: w.notes,
        vars: holes.used,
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

    fn run_values() -> Vec<RunValue> {
        vec![
            RunValue {
                name: "context__day".into(),
                source: "context.day".into(),
                ty: KType::String,
                default: Some("2026-01-01".into()),
            },
            RunValue {
                name: "context__n".into(),
                source: "context.n".into(),
                ty: KType::Integer,
                default: Some("5".into()),
            },
        ]
    }

    #[test]
    fn run_time_values_become_typed_vars_where_they_are_values() {
        let vars = run_values();
        let r = to_trino_with(
            &SqlEngine::Postgres,
            "SELECT id FROM t WHERE d > '{{context.day}}' AND n < {{context.n}} AND c LIKE '%{{context.day}}%'",
            &resolve,
            &vars,
        )
        .unwrap();
        assert_eq!(
            r.sql,
            "SELECT id FROM {{ ref('public__t') }} AS t WHERE d > {{ ekos_var('context__day', 'text', '2026-01-01') }} \
             AND n < {{ ekos_var('context__n', 'integer', '5') }} AND c LIKE ('%' || {{ ekos_var('context__day', 'text', '2026-01-01') }} || '%')"
        );
        assert_eq!(r.vars, vec!["context__day", "context__n"]);
        // The gate's view: defaults in place, and it parses as Trino.
        let engine = crate::orchestration::substitute(&r.sql, &Default::default()).unwrap();
        assert!(engine.contains("d > '2026-01-01' AND n < 5"), "{engine}");
    }

    #[test]
    fn kettle_variables_keep_their_own_braces() {
        let v = |n: &str| RunValue {
            name: format!("kettle__{n}"),
            source: format!("${{{n}}}"),
            ty: KType::Unknown,
            default: None,
        };
        let r = to_trino_with(
            &SqlEngine::Postgres,
            "SELECT id FROM t WHERE y BETWEEN {{${START_YEAR}}} AND {{${END_YEAR}}} AND s = '{{${S}}}'",
            &resolve,
            &[v("START_YEAR"), v("END_YEAR"), v("S")],
        )
        .unwrap();
        // No default: a typed NULL unless a run passes a value.
        assert!(r.sql.contains("BETWEEN CAST({{ ekos_var('kettle__START_YEAR', 'number', none) }} AS double) AND CAST({{ ekos_var('kettle__END_YEAR', 'number', none) }} AS double)"), "{}", r.sql);
        assert!(
            r.sql
                .contains("s = CAST({{ ekos_var('kettle__S', 'text', none) }} AS varchar)"),
            "{}",
            r.sql
        );
        let g = to_trino_with(
            &SqlEngine::Postgres,
            "SELECT id FROM t WHERE y = {{${OTHER}}}",
            &resolve,
            &[],
        )
        .unwrap_err();
        assert!(!g.reason.contains('{'), "{g}");
    }

    #[test]
    fn mysql_group_concat_is_array_join_over_array_agg() {
        let sql = ok(
            SqlEngine::MySql,
            "SELECT id, GROUP_CONCAT(DISTINCT name ORDER BY name SEPARATOR '; ') AS n FROM t GROUP BY id",
        )
        .sql;
        assert_eq!(
            sql,
            "SELECT id, CASE WHEN count(name) = 0 THEN NULL ELSE array_join(array_sort(array_agg(DISTINCT name)), '; ') END AS n FROM {{ ref('public__t') }} AS t GROUP BY id"
        );
        let r = ok(SqlEngine::MySql, "SELECT group_concat(a, '-', b) FROM t");
        assert!(r.sql.contains("CASE WHEN count(concat(if(a IS NULL, NULL, format('%s', a)), '-', if(b IS NULL, NULL, format('%s', b)))) = 0 THEN NULL ELSE array_join(array_agg(concat(if(a IS NULL, NULL, format('%s', a)), '-', if(b IS NULL, NULL, format('%s', b)))), ',') END"), "{}", r.sql);
        assert!(r.notes.iter().any(|n| n.contains("arbitrary")));
        assert!(r.notes.iter().any(|n| n.contains("group_concat_max_len")));
        let g = refused(
            SqlEngine::MySql,
            "SELECT group_concat(DISTINCT a ORDER BY b) FROM t",
        );
        assert!(g.contains("ordered by another expression"), "{g}");
        crate::parses_as_trino(&crate::sources_as_tables(
            &sql.replace("{{ ref('public__t') }}", "s.t"),
        ))
        .unwrap();
    }

    #[test]
    fn a_run_time_value_that_builds_sql_or_is_unknown_stops() {
        let vars = run_values();
        for (sql, why) in [
            (
                "SELECT id FROM t_{{context.n}}",
                "names a table or builds SQL text",
            ),
            (
                "SELECT id FROM t WHERE {{context.day}} = 1",
                "builds SQL text",
            ),
            (
                "SELECT id FROM t WHERE d > '{{context.other}}'",
                "a value known only at run time",
            ),
            (
                "SELECT id FROM t WHERE d > DATE '{{context.day}}'",
                "names a table or builds SQL text",
            ),
        ] {
            let g = to_trino_with(&SqlEngine::Postgres, sql, &resolve, &vars).unwrap_err();
            assert!(g.reason.contains(why), "{sql}: {g}");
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
