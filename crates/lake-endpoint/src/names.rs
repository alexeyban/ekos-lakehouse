//! Result columns named as PostgreSQL names them (`sum`, `?column?`), and literals DataFusion does not
//! read. DataFusion's names are its expressions, with the table's full name in them.

use datafusion::sql::sqlparser::ast::{
    BinaryOperator, CastKind, DataType, Expr, Function, FunctionArg, FunctionArgExpr,
    FunctionArgumentList, FunctionArguments, Ident, ObjectName, Query, SelectItem, SetExpr,
    Statement, Value, VisitMut, VisitorMut,
};
use std::collections::BTreeSet;
use std::ops::ControlFlow;

/// Between a name and a number, where a query has the name twice: DataFusion wants them different. No
/// client sees it.
pub const APART: char = '\u{1}';

fn last(n: &ObjectName) -> Option<String> {
    let i = n.0.last()?.as_ident()?;
    Some(i.value.to_lowercase())
}

/// A type's name in a column's, for a cast of something that has none.
fn type_name(t: &DataType) -> &'static str {
    match t {
        DataType::Text => "text",
        DataType::Varchar(_) | DataType::CharacterVarying(_) => "varchar",
        DataType::Int(_) | DataType::Integer(_) | DataType::Int4(_) => "int4",
        DataType::BigInt(_) | DataType::Int8(_) => "int8",
        DataType::SmallInt(_) | DataType::Int2(_) => "int2",
        DataType::Numeric(_) | DataType::Decimal(_) => "numeric",
        DataType::DoublePrecision | DataType::Float8 | DataType::Float(_) => "float8",
        DataType::Real | DataType::Float4 => "float4",
        DataType::Boolean | DataType::Bool => "bool",
        DataType::Date => "date",
        DataType::Timestamp(_, z) => match z.to_string().as_str() {
            "" | " WITHOUT TIME ZONE" => "timestamp",
            _ => "timestamptz",
        },
        _ => "?column?",
    }
}

/// The name, and whether it is one of its own: a type's name, or `case`, gives way to what is around it.
fn name(e: &Expr) -> Option<(String, bool)> {
    let own = |s: &str| Some((s.to_string(), true));
    match e {
        Expr::Identifier(i) => own(&i.value),
        Expr::CompoundIdentifier(p) => own(&p.last()?.value),
        Expr::CompoundFieldAccess { root, .. } => name(root),
        Expr::Nested(e) | Expr::Collate { expr: e, .. } => name(e),
        Expr::Function(f) => own(&last(&f.name)?),
        Expr::Cast {
            expr, data_type, ..
        } => match name(expr) {
            Some((n, true)) => Some((n, true)),
            _ => Some((type_name(data_type).into(), false)),
        },
        Expr::TypedString(t) => Some((type_name(&t.data_type).into(), false)),
        Expr::Interval(_) => Some(("interval".into(), false)),
        Expr::Case { else_result, .. } => match else_result.as_deref().and_then(name) {
            Some((n, true)) => Some((n, true)),
            _ => Some(("case".into(), false)),
        },
        Expr::Extract { .. } => own("extract"),
        Expr::Substring { .. } => own("substring"),
        Expr::Position { .. } => own("position"),
        Expr::Trim { .. } => own("btrim"),
        Expr::Ceil { .. } => own("ceil"),
        Expr::Floor { .. } => own("floor"),
        Expr::AtTimeZone { .. } => own("timezone"),
        Expr::Exists { .. } => own("exists"),
        Expr::Array(_) => own("array"),
        Expr::Value(v) if matches!(v.value, Value::Boolean(_)) => Some(("bool".into(), false)),
        Expr::Subquery(q) => match q.body.as_ref() {
            SetExpr::Select(s) => match s.projection.first()? {
                SelectItem::UnnamedExpr(e) => name(e),
                SelectItem::ExprWithAlias { alias, .. } => own(&alias.value),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// A moment in the forms PostgreSQL reads and DataFusion does not.
fn moment(s: &str) -> Option<String> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("epoch") {
        return Some("1970-01-01 00:00:00".into());
    }
    let shape: String = t
        .chars()
        .map(|c| if c.is_ascii_digit() { '9' } else { c })
        .collect();
    matches!(shape.as_str(), "9999-99-99 99:99" | "9999-99-99T99:99").then(|| format!("{t}:00"))
}

fn taken(e: &mut Expr) -> Expr {
    std::mem::replace(e, Expr::Value(Value::Null.into()))
}

/// What DataFusion has under another form.
fn respell(e: &mut Expr) {
    match e {
        // The lakehouse's order is that of the bytes, which is this collation.
        Expr::Collate { expr, collation } => {
            if matches!(
                last(collation).as_deref(),
                Some("c" | "posix" | "ucs_basic")
            ) {
                *e = taken(expr);
                respell(e);
            }
        }
        Expr::Like {
            pattern,
            escape_char,
            ..
        }
        | Expr::ILike {
            pattern,
            escape_char,
            ..
        } => {
            let Some(Value::SingleQuotedString(own)) = escape_char.as_ref().map(|v| &v.value)
            else {
                return;
            };
            let Some(own) = own.chars().next().filter(|c| *c != '\\') else {
                return;
            };
            let mut new = pattern.clone();
            if escape(&mut new, own) {
                *pattern = new;
                *escape_char = None;
            }
        }
        Expr::AtTimeZone {
            timestamp,
            time_zone,
        } => {
            let args = [taken(timestamp), taken(time_zone)];
            *e = call("ekos_at_zone", args);
        }
        Expr::Function(f) if last(&f.name).as_deref() == Some("mod") => {
            let FunctionArguments::List(l) = &mut f.args else {
                return;
            };
            if let [
                FunctionArg::Unnamed(FunctionArgExpr::Expr(a)),
                FunctionArg::Unnamed(FunctionArgExpr::Expr(b)),
            ] = l.args.as_mut_slice()
            {
                let nested = |e| Box::new(Expr::Nested(Box::new(e)));
                *e = Expr::Nested(Box::new(Expr::BinaryOp {
                    left: nested(taken(a)),
                    op: BinaryOperator::Modulo,
                    right: nested(taken(b)),
                }));
            }
        }
        _ => {}
    }
}

/// Every part of a pattern, when all of them are written out.
fn escape(e: &mut Expr, own: char) -> bool {
    match e {
        Expr::Nested(e) => escape(e, own),
        Expr::BinaryOp {
            left,
            op: BinaryOperator::StringConcat,
            right,
        } => escape(left, own) && escape(right, own),
        Expr::Value(v) => match &mut v.value {
            Value::SingleQuotedString(s) => {
                *s = escaped(s, own);
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// A pattern with its own escape character, with the backslash in its place.
fn escaped(p: &str, own: char) -> String {
    let mut out = String::new();
    let mut rest = p.chars();
    while let Some(c) = rest.next() {
        if c == own {
            out.push('\\');
            out.extend(rest.next());
        } else if c == '\\' {
            out.push_str("\\\\");
        } else {
            out.push(c);
        }
    }
    out
}

pub fn call<const N: usize>(name: &str, args: [Expr; N]) -> Expr {
    Expr::Function(Function {
        name: ObjectName::from(vec![Ident::new(name)]),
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

struct Names;

impl Names {
    fn select(body: &mut SetExpr) {
        match body {
            SetExpr::SetOperation { left, right, .. } => {
                Names::select(left);
                Names::select(right);
            }
            SetExpr::Select(s) => {
                let mut used = BTreeSet::new();
                for item in &s.projection {
                    match item {
                        SelectItem::ExprWithAlias { alias, .. } => {
                            used.insert(alias.value.clone());
                        }
                        SelectItem::UnnamedExpr(
                            e @ (Expr::Identifier(_) | Expr::CompoundIdentifier(_)),
                        ) => {
                            used.extend(name(e).map(|n| n.0));
                        }
                        _ => {}
                    }
                }
                for item in &mut s.projection {
                    let SelectItem::UnnamedExpr(e) = item else {
                        continue;
                    };
                    if matches!(e, Expr::Identifier(_) | Expr::CompoundIdentifier(_)) {
                        continue;
                    }
                    let plain = name(e).map_or_else(|| "?column?".into(), |n| n.0);
                    let mut own = plain.clone();
                    let mut n = 1;
                    while !used.insert(own.clone()) {
                        n += 1;
                        own = format!("{plain}{APART}{n}");
                    }
                    *item = SelectItem::ExprWithAlias {
                        expr: e.clone(),
                        alias: Ident::with_quote('"', own),
                    };
                }
            }
            _ => {}
        }
    }
}

impl VisitorMut for Names {
    type Break = ();
    fn pre_visit_query(&mut self, q: &mut Query) -> ControlFlow<()> {
        Names::select(&mut q.body);
        ControlFlow::Continue(())
    }
    fn pre_visit_expr(&mut self, e: &mut Expr) -> ControlFlow<()> {
        respell(e);
        let value = match e {
            Expr::TypedString(t) if matches!(t.data_type, DataType::Timestamp(..)) => {
                &mut t.value.value
            }
            Expr::Cast {
                kind: CastKind::Cast | CastKind::DoubleColon,
                expr,
                data_type: DataType::Timestamp(..),
                ..
            } => match expr.as_mut() {
                Expr::Value(v) => &mut v.value,
                _ => return ControlFlow::Continue(()),
            },
            _ => return ControlFlow::Continue(()),
        };
        if let Value::SingleQuotedString(s) = value
            && let Some(m) = moment(s)
        {
            *s = m;
        }
        ControlFlow::Continue(())
    }
}

pub fn give(s: &mut Statement) {
    ekos_lakehouse_engine::parse::as_written(s);
    let _ = s.visit(&mut Names);
}

#[cfg(test)]
mod tests {
    use super::*;
    use datafusion::sql::sqlparser::{dialect::PostgreSqlDialect, parser::Parser};

    #[test]
    fn a_column_has_the_name_postgresql_gives_it() {
        let named = |sql: &str| {
            let mut s = Parser::parse_sql(&PostgreSqlDialect {}, sql)
                .unwrap()
                .remove(0);
            give(&mut s);
            s.to_string().replace(APART, "#")
        };
        assert_eq!(
            named("SELECT a, t.b, sum(x), sum(y), 1, 'x'::text, a::int, count(*) AS n FROM t"),
            "SELECT a, t.b, sum(x) AS \"sum\", sum(y) AS \"sum#2\", 1 AS \"?column?\", \
             'x'::TEXT AS \"text\", a::INT AS \"a#2\", count(*) AS n FROM t"
        );
        assert_eq!(
            named("SELECT timestamp 'epoch', '2024-01-31 10:20'::timestamp AS b"),
            "SELECT TIMESTAMP '1970-01-01 00:00:00' AS \"timestamp\", '2024-01-31 10:20:00'::TIMESTAMP AS b"
        );
    }
}
