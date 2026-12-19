//! The rules. Every `match` ends in an arm that refuses by name.

use crate::{Refused, Trino, no};
use sqlparser::ast::{
    BinaryOperator as B, CastKind, CeilFloorKind, DataType, DateTimeField, Distinct,
    DuplicateTreatment, ExactNumberInfo, Expr, Function, FunctionArg, FunctionArgExpr,
    FunctionArgumentList, FunctionArguments, GroupByExpr, JoinConstraint, JoinOperator, ObjectName,
    OrderByExpr, Query, Select, SelectItem, SetExpr, TableFactor, TableWithJoins, TimezoneInfo,
    TrimWhereField, UnaryOperator, Value, WindowType,
};
use sqlparser::parser::Parser;

type Done = Result<(), Refused>;

/// An expression from its text: every replacement is built this way, so it is always well formed.
fn parse(sql: &str) -> Result<Expr, Refused> {
    Parser::new(&Trino)
        .try_with_sql(sql)
        .and_then(|mut p| p.parse_expr())
        .map_err(|e| Refused::Unreadable(format!("internal: {sql}: {e}")))
}

/// Built as a tree: through text, a sum of sixty terms is nested past the parser's limit.
fn call(name: &str, args: &[&Expr]) -> Result<Expr, Refused> {
    let args = args
        .iter()
        .map(|a| FunctionArg::Unnamed(FunctionArgExpr::Expr((*a).clone())));
    Ok(Expr::Function(Function {
        name: ObjectName(vec![name.into()]),
        uses_odbc_syntax: false,
        parameters: FunctionArguments::None,
        args: FunctionArguments::List(FunctionArgumentList {
            duplicate_treatment: None,
            args: args.collect(),
            clauses: vec![],
        }),
        filter: None,
        null_treatment: None,
        over: None,
        within_group: vec![],
    }))
}

/// Terms in one chain of operators. Each nests a call and the engine plans them one inside the other: 140
/// overflow a 2 MB stack in a debug build, 100 do not.
const CHAIN: usize = 100;

fn chain(e: &Expr) -> usize {
    let (mut e, mut n) = (e, 1);
    while let Expr::BinaryOp { left, .. } = e {
        n += 1;
        e = left;
    }
    n
}

// ─────────────────────────────── queries ───────────────────────────────

pub fn query(q: &mut Query) -> Done {
    if let Some(w) = &mut q.with {
        if w.recursive {
            return no("WITH RECURSIVE");
        }
        for c in &mut w.cte_tables {
            query(&mut c.query)?;
        }
    }
    if q.fetch.is_some()
        || !q.locks.is_empty()
        || q.for_clause.is_some()
        || !q.limit_by.is_empty()
        || q.settings.is_some()
        || q.format_clause.is_some()
    {
        return no("FETCH, FOR UPDATE or another clause after the query");
    }
    body(&mut q.body)?;
    if let Some(o) = &mut q.order_by {
        if o.interpolate.is_some() {
            return no("INTERPOLATE");
        }
        o.exprs.iter_mut().try_for_each(order)?;
    }
    Ok(())
}

fn body(b: &mut SetExpr) -> Done {
    match b {
        SetExpr::Select(s) => select(s),
        SetExpr::Query(q) => query(q),
        SetExpr::SetOperation { left, right, .. } => {
            body(left)?;
            body(right)
        }
        SetExpr::Values(v) => v.rows.iter_mut().flatten().try_for_each(expr),
        o => no(format!("the query form `{o}`")),
    }
}

fn select(s: &mut Select) -> Done {
    let more = [
        (s.top.is_some(), "TOP"),
        (s.into.is_some(), "INTO"),
        (!s.lateral_views.is_empty(), "LATERAL VIEW"),
        (s.prewhere.is_some(), "PREWHERE"),
        (!s.cluster_by.is_empty(), "CLUSTER BY"),
        (!s.distribute_by.is_empty(), "DISTRIBUTE BY"),
        (!s.sort_by.is_empty(), "SORT BY"),
        (!s.named_window.is_empty(), "a named WINDOW"),
        (s.qualify.is_some(), "QUALIFY"),
        (s.value_table_mode.is_some(), "SELECT AS STRUCT"),
        (s.connect_by.is_some(), "CONNECT BY"),
        (matches!(s.distinct, Some(Distinct::On(_))), "DISTINCT ON"),
    ];
    if let Some((_, what)) = more.iter().find(|m| m.0) {
        return no(*what);
    }
    for i in &mut s.projection {
        match i {
            SelectItem::UnnamedExpr(e) | SelectItem::ExprWithAlias { expr: e, .. } => expr(e)?,
            SelectItem::Wildcard(o) | SelectItem::QualifiedWildcard(_, o) => {
                if o.to_string() != "" {
                    return no(format!("`* {o}`"));
                }
            }
        }
    }
    s.from.iter_mut().try_for_each(from)?;
    if let Some(w) = &mut s.selection {
        expr(w)?;
    }
    match &mut s.group_by {
        GroupByExpr::Expressions(e, m) if m.is_empty() => {
            for e in e.iter_mut().filter(|e| !ordinal(e)) {
                expr(e)?;
            }
        }
        o => return no(format!("`{o}`")),
    }
    if let Some(h) = &mut s.having {
        expr(h)?;
    }
    Ok(())
}

/// `1` in `GROUP BY 1` and `ORDER BY 1` is a position, not a number.
fn ordinal(e: &Expr) -> bool {
    matches!(e, Expr::Value(Value::Number(..)))
}

fn order(o: &mut OrderByExpr) -> Done {
    if o.with_fill.is_some() {
        return no("WITH FILL");
    }
    // Trino puts NULLs last in both directions.
    o.nulls_first.get_or_insert(false);
    if ordinal(&o.expr) {
        return Ok(());
    }
    expr(&mut o.expr)
}

fn from(t: &mut TableWithJoins) -> Done {
    table(&mut t.relation)?;
    for j in &mut t.joins {
        if j.global {
            return no("GLOBAL JOIN");
        }
        table(&mut j.relation)?;
        match &mut j.join_operator {
            JoinOperator::CrossJoin => {}
            JoinOperator::Inner(c)
            | JoinOperator::LeftOuter(c)
            | JoinOperator::RightOuter(c)
            | JoinOperator::FullOuter(c) => match c {
                JoinConstraint::On(e) => expr(e)?,
                JoinConstraint::Using(_) | JoinConstraint::None => {}
                JoinConstraint::Natural => return no("NATURAL JOIN"),
            },
            _ => return no("this kind of join"),
        }
    }
    Ok(())
}

fn table(t: &mut TableFactor) -> Done {
    match t {
        TableFactor::Table {
            name,
            args: None,
            with_hints,
            version: None,
            with_ordinality: false,
            partitions,
            json_path: None,
            ..
        } if with_hints.is_empty() && partitions.is_empty() => {
            let last = name.0.last().map_or("", |i| i.value.as_str());
            if last.contains('$') {
                return no(format!("the metadata table `{name}`"));
            }
            Ok(())
        }
        TableFactor::Derived { subquery, .. } => query(subquery),
        TableFactor::NestedJoin {
            table_with_joins, ..
        } => from(table_with_joins),
        TableFactor::UNNEST { .. } => no("UNNEST"),
        o => no(format!("`{o}` in FROM")),
    }
}

// ────────────────────────────── expressions ─────────────────────────────

/// An operand whose literal's type changes nothing: a side of a comparison, an index, a length.
fn operand(e: &mut Expr) -> Done {
    match e {
        Expr::Value(Value::Number(n, _)) if n.bytes().all(|b| b.is_ascii_digit()) => Ok(()),
        Expr::UnaryOp {
            op: UnaryOperator::Minus,
            expr,
        } => operand(expr),
        e => expr(e),
    }
}

fn each<'a>(es: impl IntoIterator<Item = &'a mut Expr>) -> Done {
    es.into_iter().try_for_each(expr)
}

fn is_interval(e: &Expr) -> bool {
    match e {
        Expr::Interval(_) => true,
        Expr::Nested(e) => is_interval(e),
        _ => false,
    }
}

pub fn expr(e: &mut Expr) -> Done {
    if chain(e) > CHAIN {
        return no(format!("a chain of more than {CHAIN} operators"));
    }
    match e {
        Expr::Identifier(i) => match i.value.to_lowercase().as_str() {
            "current_user" | "localtime" | "localtimestamp" | "current_time"
                if i.quote_style.is_none() =>
            {
                no(format!("`{i}`"))
            }
            _ => Ok(()),
        },
        Expr::CompoundIdentifier(_) => Ok(()),
        Expr::IsNull(x)
        | Expr::IsNotNull(x)
        | Expr::IsTrue(x)
        | Expr::IsNotTrue(x)
        | Expr::IsFalse(x)
        | Expr::IsNotFalse(x)
        | Expr::Nested(x) => expr(x),
        Expr::IsDistinctFrom(a, b) | Expr::IsNotDistinctFrom(a, b) => {
            operand(a)?;
            operand(b)
        }
        Expr::InList { expr: x, list, .. } => {
            operand(x)?;
            list.iter_mut().try_for_each(operand)
        }
        Expr::InSubquery {
            expr: x, subquery, ..
        } => {
            operand(x)?;
            query(subquery)
        }
        Expr::Between {
            expr: x, low, high, ..
        } => {
            operand(x)?;
            operand(low)?;
            operand(high)
        }
        Expr::Exists { subquery, .. } | Expr::Subquery(subquery) => query(subquery),
        Expr::BinaryOp { left, op, right } => {
            let name = match op {
                B::Plus => "ekos_add",
                B::Minus => "ekos_sub",
                B::Multiply => "ekos_mul",
                B::Divide => "ekos_div",
                B::Modulo => "ekos_mod",
                B::And | B::Or | B::StringConcat => {
                    expr(left)?;
                    return expr(right);
                }
                B::Eq | B::NotEq | B::Lt | B::LtEq | B::Gt | B::GtEq => {
                    operand(left)?;
                    return operand(right);
                }
                o => return no(format!("the operator `{o}`")),
            };
            expr(left)?;
            expr(right)?;
            // A date and an interval: the same on both engines.
            if is_interval(left) || is_interval(right) {
                return Ok(());
            }
            *e = call(name, &[left, right])?;
            Ok(())
        }
        Expr::UnaryOp { op, expr: x } => match op {
            UnaryOperator::Minus | UnaryOperator::Plus | UnaryOperator::Not => expr(x),
            o => no(format!("the operator `{o}`")),
        },
        Expr::Like {
            any: false,
            expr: x,
            pattern,
            escape_char,
            ..
        } => {
            expr(x)?;
            like(pattern, escape_char.as_deref())
        }
        Expr::Value(v) => {
            if let Some(typed) = literal(v)? {
                *e = parse(&typed)?;
            }
            Ok(())
        }
        Expr::TypedString { data_type, .. } => match data_type {
            DataType::Date | DataType::Timestamp(..) => Ok(()),
            t => no(format!("a literal of type {t}")),
        },
        Expr::Interval(i) => {
            let units = [
                DateTimeField::Year,
                DateTimeField::Month,
                DateTimeField::Day,
                DateTimeField::Hour,
                DateTimeField::Minute,
                DateTimeField::Second,
            ];
            let simple = matches!(*i.value, Expr::Value(Value::SingleQuotedString(_)))
                && i.last_field.is_none()
                && i.leading_field.as_ref().is_some_and(|f| units.contains(f));
            if simple { Ok(()) } else { no(format!("`{i}`")) }
        }
        Expr::Case {
            operand: o,
            conditions,
            results,
            else_result,
        } => {
            match o {
                // `CASE x WHEN 1`: each condition is compared with x.
                Some(o) => {
                    operand(o)?;
                    conditions.iter_mut().try_for_each(operand)?;
                }
                None => each(conditions)?,
            }
            each(results)?;
            else_result.as_deref_mut().map_or(Ok(()), expr)
        }
        Expr::Cast {
            kind,
            expr: x,
            data_type,
            format: None,
        } => {
            let lenient = match kind {
                CastKind::Cast => false,
                CastKind::TryCast => true,
                _ => return no("this spelling of a cast"),
            };
            if matches!(**x, Expr::Value(Value::Null)) {
                storable(data_type)?;
                return Ok(());
            }
            expr(x)?;
            if let Some(new) = cast(x, data_type, lenient)? {
                *e = new;
            }
            Ok(())
        }
        Expr::Extract { field, expr: x, .. } => {
            expr(x)?;
            *e = part(&field.to_string(), x)?;
            Ok(())
        }
        Expr::Ceil {
            expr: x,
            field: CeilFloorKind::DateTimeField(DateTimeField::NoDateTime),
        } => {
            expr(x)?;
            *e = call("ekos_ceil", &[x])?;
            Ok(())
        }
        Expr::Floor {
            expr: x,
            field: CeilFloorKind::DateTimeField(DateTimeField::NoDateTime),
        } => {
            expr(x)?;
            *e = call("ekos_floor", &[x])?;
            Ok(())
        }
        Expr::Trim {
            expr: x,
            trim_where,
            trim_what: None,
            trim_characters: None,
        } => {
            expr(x)?;
            let name = match trim_where {
                None | Some(TrimWhereField::Both) => "ekos_trim",
                Some(TrimWhereField::Leading) => "ekos_ltrim",
                Some(TrimWhereField::Trailing) => "ekos_rtrim",
            };
            *e = call(name, &[x])?;
            Ok(())
        }
        Expr::Substring {
            expr: x,
            substring_from: Some(a),
            substring_for,
            ..
        } => {
            expr(x)?;
            operand(a)?;
            let mut args: Vec<&Expr> = vec![x, a];
            if let Some(n) = substring_for {
                operand(n)?;
                args.push(n);
            }
            *e = call("ekos_substr", &args)?;
            Ok(())
        }
        Expr::Function(_) => {
            let Expr::Function(f) = e else { return Ok(()) };
            if let Some(new) = function(f)? {
                *e = new;
            }
            Ok(())
        }
        o => no(format!("`{o}`")),
    }
}

/// A number as Trino types it: `1` is an integer, `1.50` a `decimal(3, 2)`, `1e3` a double. DataFusion
/// reads them as a bigint and a double.
fn literal(v: &Value) -> Result<Option<String>, Refused> {
    let n = match v {
        Value::Number(n, _) => n,
        Value::SingleQuotedString(_) | Value::Boolean(_) | Value::Null => return Ok(None),
        o => return no(format!("the literal `{o}`")),
    };
    if n.contains(['e', 'E']) {
        return Ok(Some(format!("CAST('{n}' AS DOUBLE)")));
    }
    let Some((whole, part)) = n.split_once('.') else {
        return match n.parse::<i64>() {
            Ok(i) if i <= i64::from(i32::MAX) => Ok(Some(format!("CAST({n} AS INT)"))),
            Ok(_) => Ok(Some(format!("CAST({n} AS BIGINT)"))),
            Err(_) => no(format!("the number {n}")),
        };
    };
    let digits = (whole.trim_start_matches('0').len() + part.len()).max(1);
    if digits > 38 {
        return no(format!("the number {n}"));
    }
    Ok(Some(format!(
        "CAST('{n}' AS DECIMAL({digits}, {}))",
        part.len()
    )))
}

/// Types an Iceberg column has here.
fn storable(t: &DataType) -> Done {
    match t {
        DataType::Boolean
        | DataType::Int(None)
        | DataType::Integer(None)
        | DataType::BigInt(None)
        | DataType::Double
        | DataType::DoublePrecision
        | DataType::Real
        | DataType::Date
        | DataType::Varchar(None)
        | DataType::Timestamp(Some(6), TimezoneInfo::None | TimezoneInfo::WithTimeZone)
        | DataType::Decimal(ExactNumberInfo::PrecisionAndScale(..)) => Ok(()),
        DataType::Timestamp(p, _) => {
            let p = p.unwrap_or(3);
            no(format!("the type timestamp({p}): only timestamp(6)"))
        }
        o => no(format!("the type {o}")),
    }
}

fn cast(x: &Expr, t: &DataType, lenient: bool) -> Result<Option<Expr>, Refused> {
    let name = match t {
        DataType::BigInt(None) => "bigint",
        DataType::Int(None) | DataType::Integer(None) => "integer",
        _ if lenient => {
            // Which texts are a date or a number differs, and a TRY_CAST would turn it into a NULL.
            return no(format!("TRY_CAST to {t}"));
        }
        DataType::Varchar(None) => return Ok(Some(call("ekos_text", &[x])?)),
        DataType::Varchar(Some(n)) => {
            return Ok(Some(parse(&format!("ekos_text_of({x}, {n})"))?));
        }
        DataType::Decimal(ExactNumberInfo::PrecisionAndScale(..)) => {
            return Ok(Some(parse(&format!("CAST(ekos_exact({x}) AS {t})"))?));
        }
        t => {
            storable(t)?;
            return Ok(None);
        }
    };
    let lenient = if lenient { "try_" } else { "" };
    Ok(Some(call(&format!("ekos_{lenient}to_{name}"), &[x])?))
}

fn part(field: &str, x: &Expr) -> Result<Expr, Refused> {
    let field = field.to_lowercase();
    match field.as_str() {
        "year" | "quarter" | "month" | "week" | "day" | "hour" | "minute" => {
            parse(&format!("CAST(date_part('{field}', {x}) AS BIGINT)"))
        }
        // A whole number; DataFusion's `second` is too, for a timestamp.
        "second" => parse(&format!("CAST(date_part('second', {x}) AS BIGINT)")),
        f => no(format!("EXTRACT({f})")),
    }
}

/// Without ESCAPE a backslash is a character to Trino and an escape to DataFusion.
fn like(pattern: &mut Expr, escape: Option<&str>) -> Done {
    match escape {
        Some("\\") => return expr(pattern),
        Some(c) => return no(format!("LIKE … ESCAPE '{c}'")),
        None => {}
    }
    if let Expr::Value(Value::SingleQuotedString(s)) = pattern {
        *s = s.replace('\\', "\\\\");
        return Ok(());
    }
    expr(pattern)?;
    *pattern = parse(&format!("replace({pattern}, '\\', '\\\\')"))?;
    Ok(())
}

// ─────────────────────────────── functions ──────────────────────────────

/// The plain arguments of a call; anything else in the parentheses is refused.
fn arguments(f: &mut Function) -> Result<(Vec<&mut Expr>, bool), Refused> {
    let name = f.name.to_string();
    let FunctionArguments::List(l) = &mut f.args else {
        return no(format!("`{name}` without a list of arguments"));
    };
    if !l.clauses.is_empty() {
        return no(format!("a clause inside `{name}(…)`"));
    }
    let distinct = l.duplicate_treatment == Some(DuplicateTreatment::Distinct);
    let mut out = vec![];
    for a in &mut l.args {
        match a {
            FunctionArg::Unnamed(FunctionArgExpr::Expr(e)) => out.push(e),
            FunctionArg::Unnamed(FunctionArgExpr::Wildcard)
                if name.eq_ignore_ascii_case("count") => {}
            a => return no(format!("the argument `{a}` of `{name}`")),
        }
    }
    Ok((out, distinct))
}

fn text_of(e: &Expr) -> Option<&str> {
    match e {
        Expr::Value(Value::SingleQuotedString(s)) => Some(s),
        _ => None,
    }
}

const UNITS: [&str; 8] = [
    "second", "minute", "hour", "day", "week", "month", "quarter", "year",
];

fn function(f: &mut Function) -> Result<Option<Expr>, Refused> {
    let name = f.name.to_string().to_lowercase();
    let windowed = f.over.is_some();
    if matches!(f.args, FunctionArguments::None)
        && matches!(name.as_str(), "current_timestamp" | "current_date")
    {
        return Ok(None);
    }
    if f.null_treatment.is_some() || !f.within_group.is_empty() {
        return no(format!("IGNORE NULLS or WITHIN GROUP on `{name}`"));
    }
    if !matches!(f.parameters, FunctionArguments::None) || f.uses_odbc_syntax {
        return no(format!("this spelling of `{name}`"));
    }
    match &mut f.over {
        None => {}
        Some(WindowType::NamedWindow(_)) => return no("a named WINDOW"),
        Some(WindowType::WindowSpec(w)) => {
            if w.window_name.is_some() {
                return no("a named WINDOW");
            }
            each(&mut w.partition_by)?;
            w.order_by.iter_mut().try_for_each(order)?;
        }
    }
    if let Some(c) = &mut f.filter {
        expr(c)?;
    }

    // Aggregates and window functions stay calls, some under the engine's name.
    let renamed = match name.as_str() {
        "sum" => Some("ekos_sum"),
        "avg" => Some("ekos_avg"),
        _ => None,
    };
    match name.as_str() {
        "sum" | "avg" | "count" | "min" | "max" | "first_value" | "last_value" => {
            let (args, distinct) = arguments(f)?;
            if distinct && renamed.is_some() {
                return no(format!("{name}(DISTINCT …)"));
            }
            each(args)?;
            if let Some(n) = renamed {
                f.name = ObjectName(vec![n.into()]);
            }
            return Ok(None);
        }
        "lag" | "lead" => {
            let (args, _) = arguments(f)?;
            for (i, a) in args.into_iter().enumerate() {
                if i == 1 { operand(a)? } else { expr(a)? }
            }
            return Ok(None);
        }
        // An unsigned number on DataFusion, which no table column holds.
        "row_number" | "rank" | "dense_rank" if windowed => {
            return Ok(Some(parse(&format!("CAST({f} AS BIGINT)"))?));
        }
        _ if windowed => return no(format!("`{name}` as a window function")),
        _ if f.filter.is_some() => return no(format!("FILTER on `{name}`")),
        _ => {}
    }

    let (mut args, distinct) = arguments(f)?;
    if distinct {
        return no(format!("{name}(DISTINCT …)"));
    }
    // Where a number is a position or a length, its type changes nothing.
    let counts: &[usize] = match name.as_str() {
        "substr" | "substring" | "rpad" | "lpad" => &[1, 2],
        "round" => &[1],
        "date_add" => &[1],
        _ => &[],
    };
    for (i, a) in args.iter_mut().enumerate() {
        if counts.contains(&i) {
            operand(a)?
        } else {
            expr(a)?
        }
    }
    let args: Vec<&Expr> = args.into_iter().map(|a| &*a).collect();
    let unit = || match args.first().and_then(|a| text_of(a)) {
        Some(u) if UNITS.contains(&u) => Ok(()),
        _ => no(format!(
            "`{name}` with the unit {}",
            args.first().map_or(String::new(), |a| a.to_string())
        )),
    };
    let some = |e: Result<Expr, Refused>| e.map(Some);
    match (name.as_str(), args.as_slice()) {
        // The same on both engines.
        ("coalesce" | "nullif" | "to_utf8" | "to_hex" | "hmac_sha256" | "sha256", _)
        | ("abs" | "reverse" | "sqrt" | "exp" | "ln" | "chr", [_])
        | ("replace", [_, _, _])
        | ("starts_with", [_, _]) => Ok(None),
        ("rpad" | "lpad", [_, _, p]) if text_of(p) != Some("") => Ok(None),
        ("replace", [a, b]) => some(parse(&format!("replace({a}, {b}, '')"))),
        ("concat", [_, _, ..]) => some(call("ekos_concat", &args)),
        ("round", [_] | [_, _]) => some(call("ekos_round", &args)),
        ("ceil" | "ceiling", [x]) => some(call("ekos_ceil", &[x])),
        ("floor", [x]) => some(call("ekos_floor", &[x])),
        ("mod", [_, _]) => some(call("ekos_mod", &args)),
        ("trim" | "ltrim" | "rtrim" | "upper" | "lower", [x]) => {
            some(call(&format!("ekos_{name}"), &[x]))
        }
        ("substr" | "substring", [_, _] | [_, _, _]) => some(call("ekos_substr", &args)),
        ("length", [x]) => some(parse(&format!("CAST(character_length({x}) AS BIGINT)"))),
        ("strpos", [a, b]) => some(parse(&format!("CAST(strpos({a}, {b}) AS BIGINT)"))),
        ("if", [c, a]) => some(parse(&format!("CASE WHEN {c} THEN {a} END"))),
        ("if", [c, a, b]) => some(parse(&format!("CASE WHEN {c} THEN {a} ELSE {b} END"))),
        ("greatest" | "least", [_, _, ..]) => {
            let any: Vec<String> = args.iter().map(|a| format!("{a} IS NULL")).collect();
            let all = call(&name, &args)?;
            some(parse(&format!(
                "CASE WHEN {} THEN NULL ELSE {all} END",
                any.join(" OR ")
            )))
        }
        ("date_trunc", [_, _]) => {
            unit()?;
            some(call("ekos_date_trunc", &args))
        }
        ("date_diff" | "date_add", [_, _, _]) => {
            unit()?;
            some(call(&format!("ekos_{name}"), &args))
        }
        ("year" | "quarter" | "month" | "week" | "day" | "hour" | "minute" | "second", [x]) => {
            some(part(&name, x))
        }
        ("regexp_replace", [x, p]) => some(regexp(x, p, "")),
        ("regexp_replace", [x, p, r]) => match text_of(r) {
            Some(r) => some(regexp(x, p, r)),
            None => no("a replacement in a regular expression that is not a literal"),
        },
        _ => no(format!(
            "the function `{name}` with {} argument(s)",
            args.len()
        )),
    }
}

/// All matches, as Trino; the pattern is one that Java and Rust read alike.
fn regexp(x: &Expr, p: &Expr, with: &str) -> Result<Expr, Refused> {
    let Some(p) = text_of(p) else {
        return no("a regular expression that is not a literal");
    };
    let p = pattern(p)?;
    let mut to = String::new();
    let mut c = with.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '$' => match c.next() {
                Some(d @ '0'..='9') if !c.peek().is_some_and(char::is_ascii_digit) => {
                    to += &format!("${{{d}}}");
                }
                _ => return no(format!("the replacement '{with}' of a regular expression")),
            },
            '\\' => return no(format!("the replacement '{with}' of a regular expression")),
            x => to.push(x),
        }
    }
    let q = |s: &str| s.replace('\'', "''");
    parse(&format!(
        "regexp_replace({x}, '{}', '{}', 'g')",
        q(&p),
        q(&to)
    ))
}

/// `\d`, `\w` and `\s` are ASCII in Java and Unicode in Rust.
fn pattern(p: &str) -> Result<String, Refused> {
    let bad = || no(format!("the regular expression '{p}'"));
    let mut out = String::new();
    let mut inside = false;
    let mut c = p.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '\\' => {
                let set = match c.next() {
                    Some('d') => "0-9",
                    Some('w') => "0-9A-Za-z_",
                    Some('s') => " \\t\\n\\x0B\\f\\r",
                    Some(e) if !e.is_alphanumeric() => {
                        out.push('\\');
                        out.push(e);
                        continue;
                    }
                    Some(e @ ('t' | 'n' | 'r' | 'f')) => {
                        out.push('\\');
                        out.push(e);
                        continue;
                    }
                    _ => return bad(),
                };
                if inside {
                    out += set;
                } else {
                    out += &format!("[{set}]");
                }
            }
            // Java nests and intersects character classes.
            '[' if inside => return bad(),
            '&' if inside && c.peek() == Some(&'&') => return bad(),
            '[' | ']' => {
                inside = x == '[';
                out.push(x);
            }
            '(' if c.peek() == Some(&'?') => return bad(),
            // A possessive quantifier.
            '+' if matches!(out.chars().last(), Some('*' | '+' | '?' | '}')) && !inside => {
                return bad();
            }
            x => out.push(x),
        }
    }
    Ok(out)
}
