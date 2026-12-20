//! A Trino query rewritten for the native engine (EKOS RFC 0308 §5), by a whitelist: a construct passes
//! because a rule here says what it means on DataFusion, and anything else stops with its name. Where
//! DataFusion means something else, the engine's own `ekos_*` function is written in its place; those see
//! the types, which the text does not show.
//!
//! Jinja expressions (`{{ source(…) }}`) pass through untouched. A Jinja block (`{% if … %}`) is refused:
//! the runner renders a model before its SQL comes here.

mod jinja;
pub mod project;
mod walk;

use sqlparser::dialect::Dialect;
use sqlparser::parser::Parser;

/// What the parser needs to know of Trino's grammar.
#[derive(Debug)]
pub(crate) struct Trino;

impl Dialect for Trino {
    fn is_delimited_identifier_start(&self, c: char) -> bool {
        c == '"'
    }
    fn is_identifier_start(&self, c: char) -> bool {
        c.is_alphabetic() || c == '_'
    }
    fn is_identifier_part(&self, c: char) -> bool {
        c.is_alphanumeric() || c == '_' || c == '$'
    }
    fn supports_filter_during_aggregation(&self) -> bool {
        true
    }
}

/// What has no rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("not one query: {0}")]
    Unreadable(String),
    #[error("{0} has no rule for the native engine")]
    NoRule(String),
}

pub(crate) fn no<T>(what: impl Into<String>) -> Result<T, Refused> {
    Err(Refused::NoRule(what.into()))
}

/// One query (`SELECT`, `WITH`, `VALUES`) for the native engine.
pub fn query(trino: &str) -> Result<String, Refused> {
    let (text, held) = rewritten(trino)?;
    Ok(held.put_back(&text))
}

pub(crate) fn rewritten(trino: &str) -> Result<(String, jinja::Held), Refused> {
    let (sql, held) = jinja::hold(trino)?;
    // Trino folds quoted names too; DataFusion does not.
    let sql = jinja::fold(&sql)?;
    let mut q = Parser::parse_sql(&Trino, sql.trim().trim_end_matches(';'))
        .map_err(|e| Refused::Unreadable(e.to_string()))?;
    let [sqlparser::ast::Statement::Query(q)] = q.as_mut_slice() else {
        return Err(Refused::Unreadable(
            "a statement that is not a query".into(),
        ));
    };
    walk::query(q)?;
    Ok((q.to_string(), held))
}

/// One expression.
pub fn expression(trino: &str) -> Result<String, Refused> {
    let q = query(&format!("SELECT {trino}"))?;
    Ok(q.trim_start_matches("SELECT ").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(s: &str) -> String {
        expression(s).unwrap_or_else(|e| panic!("{s}: {e}"))
    }
    fn refused(s: &str) -> String {
        match expression(s) {
            Err(Refused::NoRule(w)) => w,
            o => panic!("{s}: {o:?}"),
        }
    }

    #[test]
    fn arithmetic_is_the_engines() {
        assert_eq!(e("a + b * c"), "ekos_add(a, ekos_mul(b, c))");
        assert_eq!(e("a / 2"), "ekos_div(a, CAST(2 AS INT))");
        assert_eq!(e("at + INTERVAL '1' MONTH"), "at + INTERVAL '1' MONTH");
        assert_eq!(e("-a % 3"), "ekos_mod(-a, CAST(3 AS INT))");
    }

    #[test]
    fn a_long_chain_is_taken_and_an_endless_one_refused() {
        let sum = |n: usize| vec!["a"; n].join(" + ");
        assert_eq!(e(&sum(100)).matches("ekos_add").count(), 99);
        assert!(refused(&sum(5_000)).contains("chain"));
        let all = vec!["a = 1"; 5_000].join(" OR ");
        assert!(refused(&all).contains("chain"));
    }

    #[test]
    fn literals_have_trinos_types() {
        assert_eq!(e("1"), "CAST(1 AS INT)");
        assert_eq!(e("-5"), "-CAST(5 AS INT)");
        assert_eq!(e("2147483648"), "CAST(2147483648 AS BIGINT)");
        assert_eq!(e("1.50"), "CAST('1.50' AS DECIMAL(3,2))");
        assert_eq!(e("0.05"), "CAST('0.05' AS DECIMAL(2,2))");
        assert_eq!(e("1e3"), "CAST('1e3' AS DOUBLE)");
        // Beside a column in a comparison the type changes nothing.
        assert_eq!(e("a = 1 AND b IN (1, 2)"), "a = 1 AND b IN (1, 2)");
    }

    #[test]
    fn casts_round_and_print_as_trino_does() {
        assert_eq!(e("CAST(a AS bigint)"), "ekos_to_bigint(a)");
        assert_eq!(e("TRY_CAST(a AS integer)"), "ekos_try_to_integer(a)");
        assert_eq!(e("CAST(a AS varchar)"), "ekos_text(a)");
        assert_eq!(e("CAST(a AS varchar(3))"), "ekos_text_of(a, 3)");
        assert_eq!(e("CAST(NULL AS varchar)"), "CAST(NULL AS VARCHAR)");
        assert_eq!(
            e("CAST(a AS decimal(5,2))"),
            "CAST(ekos_exact(a) AS DECIMAL(5,2))"
        );
        assert_eq!(
            e("CAST(current_timestamp AS timestamp(6) with time zone)"),
            "CAST(current_timestamp AS TIMESTAMP(6) WITH TIME ZONE)"
        );
        assert!(refused("CAST(a AS timestamp(3))").contains("timestamp(3)"));
        assert!(refused("CAST(a AS json)").contains("JSON"));
        assert!(refused("TRY_CAST(a AS date)").contains("DATE"));
    }

    #[test]
    fn names_are_folded_and_jinja_is_not() {
        assert_eq!(
            query("SELECT \"C_ID\" FROM {{ source('Bronze', 'T') }} WHERE x = '{{ var(\"K\") }}'")
                .unwrap(),
            "SELECT \"c_id\" FROM {{ source('Bronze', 'T') }} WHERE x = '{{ var(\"K\") }}'"
        );
        assert!(query("{% if a %}SELECT 1{% endif %}").is_err());
    }

    #[test]
    fn order_says_where_nulls_go() {
        assert_eq!(
            query("SELECT a FROM t ORDER BY 1 DESC, b LIMIT 3").unwrap(),
            "SELECT a FROM t ORDER BY 1 DESC NULLS LAST, b NULLS LAST LIMIT 3"
        );
        assert_eq!(
            e("row_number() OVER (PARTITION BY a ORDER BY b DESC)"),
            "CAST(row_number() OVER (PARTITION BY a ORDER BY b DESC NULLS LAST) AS BIGINT)"
        );
    }

    #[test]
    fn functions_pass_by_name() {
        assert_eq!(e("concat(a, 'x') || b"), "ekos_concat(a, 'x') || b");
        assert_eq!(e("sum(a)"), "ekos_sum(a)");
        assert_eq!(e("count(DISTINCT a)"), "count(DISTINCT a)");
        assert_eq!(e("if(a > 1, 'x')"), "CASE WHEN a > 1 THEN 'x' END");
        assert_eq!(e("rpad(a, 2, ' ')"), "rpad(a, 2, ' ')");
        assert_eq!(e("date_diff('day', a, b)"), "ekos_date_diff('day', a, b)");
        assert_eq!(e("length(a)"), "CAST(character_length(a) AS BIGINT)");
        assert_eq!(
            e("greatest(a, b)"),
            "CASE WHEN a IS NULL OR b IS NULL THEN NULL ELSE greatest(a, b) END"
        );
        for (sql, what) in [
            ("parse_datetime(a, 'yyyy')", "parse_datetime"),
            ("array_agg(a)", "array_agg"),
            ("try(1 / 0)", "try"),
            ("my_function(1)", "my_function"),
            ("sum(DISTINCT a)", "DISTINCT"),
        ] {
            assert!(refused(sql).contains(what), "{sql}: {}", refused(sql));
        }
    }

    #[test]
    fn a_backslash_in_like_is_a_character() {
        assert_eq!(e(r"a LIKE 'x\y%'"), r"a LIKE 'x\\y%'");
        assert_eq!(e(r"a LIKE b"), r"a LIKE replace(b, '\', '\\')");
        assert_eq!(e(r"a LIKE 'x\_' ESCAPE '\'"), r"a LIKE 'x\_' ESCAPE '\'");
        assert!(refused("a LIKE 'x!_' ESCAPE '!'").contains("ESCAPE"));
    }

    #[test]
    fn regular_expressions_mean_javas_or_are_refused() {
        assert_eq!(
            e(r"regexp_replace(a, '(\d+)[\w]', '<$1>')"),
            r"regexp_replace(a, '([0-9]+)[0-9A-Za-z_]', '<${1}>', 'g')"
        );
        assert_eq!(
            e("regexp_replace(a, 'x')"),
            "regexp_replace(a, 'x', '', 'g')"
        );
        for p in [r"'\bx'", "'(?=x)'", "b", r"'[^\D]'"] {
            assert!(refused(&format!("regexp_replace(a, {p}, '')")).contains("regular expression"));
        }
    }

    #[test]
    fn what_a_select_can_hold_is_listed() {
        for sql in [
            "SELECT a FROM t QUALIFY row_number() OVER (ORDER BY a) = 1",
            "SELECT a FROM t CROSS JOIN UNNEST(b) AS u (c)",
            "SELECT sum(a) OVER w FROM t WINDOW w AS (ORDER BY b)",
            "SELECT a AT TIME ZONE 'UTC' FROM t",
            "SELECT a[1] FROM t",
            "SELECT a FROM t FOR UPDATE",
        ] {
            assert!(
                matches!(query(sql), Err(Refused::NoRule(_))),
                "{sql}: {:?}",
                query(sql)
            );
        }
        assert!(query("DELETE FROM t").is_err());
        assert!(query("SELECT 1; SELECT 2").is_err());
    }
}
