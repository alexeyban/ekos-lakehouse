//! What a statement is, from its text: the first of two checks. The second is on the plan
//! ([`ekos_lakehouse_engine::session::queries_only`]); neither relies on the other.

use crate::errors::error;
use crate::{names, nothing};
use datafusion::sql::sqlparser::ast::{
    Expr, ObjectName, Query, Set, Statement as Ast, TableFactor, Value, Visit, Visitor,
};
use datafusion::sql::sqlparser::dialect::PostgreSqlDialect;
use datafusion::sql::sqlparser::parser::Parser;
use datafusion_pg_catalog::sql::PostgresCompatibilityParser;
use pgwire::error::{PgWireError, PgWireResult};
use std::collections::BTreeSet;
use std::ops::ControlFlow;

/// Kept well under the threads' stack: parsing recurses with a statement's depth.
const DEPTH: usize = 150;

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// A query, or `EXPLAIN` of one.
    /// Beside it, what answers a question about the catalog that cannot be planned.
    Query(Box<Ast>, Option<Box<Ast>>),
    Set {
        name: String,
        value: Option<String>,
    },
    Show(String),
    Begin,
    Commit,
    Rollback,
    /// Accepted with nothing to do: there is no transaction to mark a place in.
    Nothing(&'static str),
    /// Forget a prepared statement.
    Deallocate(String),
    /// `DISCARD ALL`, `RESET ALL`.
    Reset(&'static str),
}

/// What a query reads: the catalog, rows a function makes, or anything else.
#[derive(Default)]
struct Relations {
    system: bool,
    made: bool,
    other: bool,
    /// Names given by `WITH`. What is behind one is visited on its own.
    given: BTreeSet<String>,
}

impl Relations {
    fn named(&mut self, n: &ObjectName) {
        let parts: Vec<String> =
            n.0.iter()
                .filter_map(|p| p.as_ident())
                .map(|i| i.value.to_lowercase())
                .collect();
        let schema = parts.len().checked_sub(2).map(|i| parts[i].as_str());
        let name = parts.last().map_or("", String::as_str);
        match schema {
            Some("pg_catalog" | "information_schema") => self.system = true,
            None if self.given.contains(name) => {}
            None if name.starts_with("pg_") => self.system = true,
            _ => self.other = true,
        }
    }
}

impl Visitor for Relations {
    type Break = ();
    fn pre_visit_query(&mut self, q: &Query) -> ControlFlow<()> {
        let with = q.with.iter().flat_map(|w| &w.cte_tables);
        self.given
            .extend(with.map(|c| c.alias.name.value.to_lowercase()));
        ControlFlow::Continue(())
    }
    fn pre_visit_table_factor(&mut self, t: &TableFactor) -> ControlFlow<()> {
        match t {
            TableFactor::Table {
                name, args: None, ..
            } => self.named(name),
            TableFactor::Table { name, .. } if name.to_string().starts_with("pg_") => {
                self.system = true;
            }
            TableFactor::Derived { .. } | TableFactor::NestedJoin { .. } => {}
            _ => self.made = true,
        }
        ControlFlow::Continue(())
    }
}

fn refuse(what: &str) -> PgWireError {
    error(
        "25006",
        format!("cannot execute {what}: the lakehouse is read-only here"),
    )
}

/// The statement's first words, for its refusal. Never its values.
fn kind(s: &Ast) -> String {
    let text = s.to_string();
    let words: Vec<&str> = text
        .split_whitespace()
        .take_while(|w| w.chars().all(|c| c.is_ascii_uppercase()))
        .take(2)
        .collect();
    if words.is_empty() {
        "this statement".into()
    } else {
        words.join(" ")
    }
}

fn literal(e: &Expr) -> Option<String> {
    Some(match e {
        Expr::Identifier(i) => i.value.clone(),
        Expr::Value(v) => match &v.value {
            Value::SingleQuotedString(s) => s.clone(),
            v => v.to_string(),
        },
        Expr::UnaryOp { .. } => e.to_string(),
        _ => return None,
    })
}

pub struct Reader(PostgresCompatibilityParser);

impl Reader {
    pub fn new() -> Reader {
        Reader(PostgresCompatibilityParser::new())
    }

    pub fn read(&self, sql: &str) -> PgWireResult<Vec<Statement>> {
        let syntax = |e: datafusion::sql::sqlparser::parser::ParserError| {
            error("42601", e.to_string().replace("sql parser error: ", ""))
        };
        let all = Parser::new(&PostgreSqlDialect {})
            .with_recursion_limit(DEPTH)
            .try_with_sql(sql)
            .and_then(|mut p| p.parse_statements())
            .map_err(syntax)?;
        let alone = all.len() == 1;
        all.into_iter()
            .map(|s| self.one(s, alone.then_some(sql)))
            .collect()
    }

    fn query(&self, mut s: Ast, text: Option<&str>) -> PgWireResult<Statement> {
        let mut r = Relations::default();
        let _ = s.visit(&mut r);
        if r.other || (r.made && !r.system) {
            return Ok(Statement::Query(Box::new(s), None));
        }
        // A client's question about the catalog. The library's rewrites make these run, at the price of
        // answers no one may take for data's: a subquery on the outer row becomes NULL.
        let text = text.filter(|_| !nothing::function_names(&mut s));
        let text = text.map_or_else(|| s.to_string(), str::to_string);
        let mut s = match self.0.parse(&text) {
            Ok(mut v) if v.len() == 1 && matches!(v[0], Ast::Query(_) | Ast::Explain { .. }) => {
                v.remove(0)
            }
            _ => s,
        };
        if r.system {
            nothing::absent(&mut s);
        }
        names::give(&mut s);
        let instead = nothing::instead(&s);
        Ok(Statement::Query(Box::new(s), instead))
    }

    fn named(&self, s: Ast, text: Option<&str>) -> PgWireResult<Statement> {
        let mut s = self.query(s, text)?;
        if let Statement::Query(q, None) = &mut s {
            names::give(q);
        }
        Ok(s)
    }

    fn one(&self, s: Ast, text: Option<&str>) -> PgWireResult<Statement> {
        match s {
            Ast::Query(_) => self.named(s, text),
            Ast::Explain { ref statement, .. } if matches!(**statement, Ast::Query(_)) => {
                self.named(s, text)
            }
            Ast::Set(set) => setting(set),
            Ast::ShowVariable { variable } => {
                let name: Vec<String> = variable.iter().map(|i| i.value.to_lowercase()).collect();
                Ok(Statement::Show(name.join(" ")))
            }
            Ast::StartTransaction { statements, .. } if statements.is_empty() => {
                Ok(Statement::Begin)
            }
            Ast::Commit { .. } => Ok(Statement::Commit),
            Ast::Rollback {
                savepoint: None, ..
            } => Ok(Statement::Rollback),
            Ast::Rollback { .. } => Ok(Statement::Nothing("ROLLBACK")),
            Ast::Savepoint { .. } => Ok(Statement::Nothing("SAVEPOINT")),
            Ast::ReleaseSavepoint { .. } => Ok(Statement::Nothing("RELEASE")),
            Ast::Deallocate { name, .. } => Ok(Statement::Deallocate(name.value)),
            Ast::Discard { .. } => Ok(Statement::Reset("DISCARD ALL")),
            Ast::Reset(_) => Ok(Statement::Reset("RESET")),
            s => Err(refuse(&kind(&s))),
        }
    }
}

fn setting(set: Set) -> PgWireResult<Statement> {
    let unclear = || error("0A000", "this form of SET is not supported");
    let (name, value) = match set {
        Set::SingleAssignment {
            variable, values, ..
        } => {
            let v: Option<Vec<String>> = values.iter().map(literal).collect();
            (variable.to_string(), v.ok_or_else(unclear)?.join(", "))
        }
        Set::SetTimeZone { value, .. } => ("timezone".into(), literal(&value).ok_or_else(unclear)?),
        Set::SetNames { charset_name, .. } => ("client_encoding".into(), charset_name.value),
        Set::SetTransaction { modes, .. } => {
            let modes: Vec<String> = modes.iter().map(ToString::to_string).collect();
            if modes.iter().any(|m| m == "READ WRITE") {
                return Err(refuse("SET TRANSACTION READ WRITE"));
            }
            return Ok(Statement::Nothing("SET"));
        }
        _ => return Err(unclear()),
    };
    let name = name.to_lowercase().replace('"', "");
    let value = (!value.eq_ignore_ascii_case("default")).then_some(value);
    Ok(Statement::Set { name, value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(sql: &str) -> PgWireResult<Vec<Statement>> {
        Reader::new().read(sql)
    }

    /// Each is refused by its text alone, whatever the plan's check would say.
    #[test]
    fn a_statement_that_is_not_a_query_is_refused_by_name() {
        for sql in [
            "COPY (SELECT 1) TO '/tmp/x'",
            "COPY t TO '/tmp/x'",
            "COPY t FROM STDIN",
            "INSERT INTO s.t VALUES (1)",
            "UPDATE s.t SET a = 1",
            "DELETE FROM s.t",
            "CREATE TABLE s.t (a int)",
            "CREATE TABLE s.t AS SELECT 1",
            "CREATE VIEW s.v AS SELECT 1",
            "CREATE SCHEMA s",
            "DROP TABLE s.t",
            "TRUNCATE s.t",
            "ALTER TABLE s.t ADD COLUMN a int",
            "EXPLAIN ANALYZE INSERT INTO s.t VALUES (1)",
            "EXPLAIN DELETE FROM s.t",
            "PREPARE p AS SELECT 1",
            "EXECUTE p",
            "CALL f()",
            "GRANT SELECT ON s.t TO u",
            "SET TRANSACTION READ WRITE",
            "SELECT 1; DROP TABLE s.t",
        ] {
            let e = read(sql).expect_err(sql).to_string();
            assert!(!e.contains("/tmp"), "{e}");
        }
    }

    #[test]
    fn only_a_question_about_the_catalog_is_rewritten() {
        let text = |sql: &str| match &read(sql).unwrap()[0] {
            Statement::Query(q, _) => q.to_string(),
            o => panic!("{o:?}"),
        };
        let data =
            "SELECT (SELECT max(o.x) AS m FROM s.o AS o WHERE o.id = c.id) AS x FROM s.c AS c";
        assert_eq!(text(data), data);
        let both = "SELECT (SELECT n.nspname FROM pg_namespace AS n WHERE n.oid = c.id) AS x FROM s.c AS c";
        assert_eq!(text(both), both);
        let made = "SELECT (SELECT max(b.value) AS m FROM generate_series(1, 2) AS b WHERE b.value = a.value) AS x FROM generate_series(1, 2) AS a";
        assert_eq!(text(made), made);
        let with = "WITH t AS (SELECT * FROM s.o) SELECT (SELECT max(t.x) AS m FROM t WHERE t.x = p.oid) AS y FROM pg_class AS p";
        assert_eq!(text(with), with);
        assert!(
            text("WITH t AS (SELECT oid FROM pg_class) SELECT t.oid FROM t")
                .contains("pg_catalog.pg_class")
        );
        assert!(text("SELECT pg_catalog.version()").contains("SELECT version()"));
        assert!(text("SELECT relname FROM pg_class").contains("pg_catalog.pg_class"));
    }

    #[test]
    fn a_session_statement_is_read() {
        let one = |sql: &str| read(sql).unwrap().remove(0);
        let set = |n: &str, v: Option<&str>| Statement::Set {
            name: n.into(),
            value: v.map(Into::into),
        };
        assert_eq!(
            one("SET search_path = \"silver_x\""),
            set("search_path", Some("silver_x"))
        );
        assert_eq!(
            one("SET extra_float_digits = 3"),
            set("extra_float_digits", Some("3"))
        );
        assert_eq!(one("SET TIME ZONE 'UTC'"), set("timezone", Some("UTC")));
        assert_eq!(
            one("SET DateStyle = ISO, MDY"),
            set("datestyle", Some("ISO, MDY"))
        );
        assert_eq!(
            one("SET statement_timeout TO DEFAULT"),
            set("statement_timeout", None)
        );
        assert_eq!(one("BEGIN"), Statement::Begin);
        assert_eq!(one("ROLLBACK"), Statement::Rollback);
        assert_eq!(
            one("SHOW TRANSACTION ISOLATION LEVEL"),
            Statement::Show("transaction isolation level".into())
        );
    }
}
