//! The database engine behind a connection (EKOS RFC 0280 §1): one type for both tools, which
//! name engines differently (Kettle `MSSQLNATIVE`, Talend `mssql`).

use sqlparser::dialect::{
    Dialect, GenericDialect, MsSqlDialect, MySqlDialect, PostgreSqlDialect, SnowflakeDialect,
};

/// A source database engine.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SqlEngine {
    Postgres,
    MySql,
    SqlServer,
    Oracle,
    Snowflake,
    H2,
    /// Any other engine, by its lower-cased name as the tool wrote it (`redshift`, `access`).
    Other(String),
}

impl SqlEngine {
    /// The engine a Kettle database type or a Talend engine name stands for, case ignored.
    pub fn named(name: &str) -> Self {
        let n = name.trim().to_ascii_lowercase();
        match n.as_str() {
            "postgresql" | "postgres" | "greenplum" => Self::Postgres,
            "mysql" | "mariadb" => Self::MySql,
            "mssql" | "mssqlnative" | "sqlserver" => Self::SqlServer,
            "oracle" | "oraclerdb" => Self::Oracle,
            "snowflake" => Self::Snowflake,
            "h2" => Self::H2,
            _ => Self::Other(n),
        }
    }

    /// The sqlparser dialect its SQL is parsed in. sqlparser 0.53 has no Oracle dialect.
    pub fn parser(&self) -> Box<dyn Dialect> {
        match self {
            Self::Postgres => Box::new(PostgreSqlDialect {}),
            Self::MySql => Box::new(MySqlDialect {}),
            Self::SqlServer => Box::new(MsSqlDialect {}),
            Self::Snowflake => Box::new(SnowflakeDialect {}),
            Self::Other(n) if is_pg_family(n) => Box::new(PostgreSqlDialect {}),
            Self::Other(n) if n == "sybase" => Box::new(MsSqlDialect {}),
            _ => Box::new(GenericDialect {}),
        }
    }

    /// The lakehouse source engine (bronze's `SourceEngine` name) this engine is, if any.
    pub fn lakehouse(&self) -> Option<&'static str> {
        match self {
            Self::Postgres => Some("postgres"),
            Self::MySql => Some("mysql"),
            Self::SqlServer => Some("sqlserver"),
            Self::Oracle => Some("oracle"),
            _ => None,
        }
    }

    /// Whether `/` on two integers truncates, as Trino's does.
    pub fn integer_division_truncates(&self) -> bool {
        match self {
            Self::Postgres | Self::SqlServer => true,
            Self::Other(n) => is_pg_family(n) || n == "sybase",
            _ => false,
        }
    }

    /// Whether unquoted identifiers fold to lower case (the PostgreSQL family).
    pub fn folds_lower(&self) -> bool {
        match self {
            Self::Postgres => true,
            Self::Other(n) => is_pg_family(n),
            _ => false,
        }
    }

    /// Whether the engine's default collation compares text without regard to case.
    pub fn compares_text_without_case(&self) -> bool {
        matches!(self, Self::MySql | Self::SqlServer)
    }

    /// The engine's name for people.
    pub fn label(&self) -> String {
        match self {
            Self::Postgres => "PostgreSQL".into(),
            Self::MySql => "MySQL".into(),
            Self::SqlServer => "SQL Server".into(),
            Self::Oracle => "Oracle".into(),
            Self::Snowflake => "Snowflake".into(),
            Self::H2 => "H2".into(),
            Self::Other(n) => n.clone(),
        }
    }
}

fn is_pg_family(n: &str) -> bool {
    matches!(n, "redshift" | "vertica" | "vertica5")
}

impl crate::Connection {
    /// The engine this connection reaches.
    pub fn engine(&self) -> SqlEngine {
        SqlEngine::named(&self.db_type)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_tools_names_map_to_one_engine() {
        for (name, e) in [
            ("POSTGRESQL", SqlEngine::Postgres),
            ("GREENPLUM", SqlEngine::Postgres),
            ("postgresql", SqlEngine::Postgres),
            ("MYSQL", SqlEngine::MySql),
            ("MARIADB", SqlEngine::MySql),
            ("mysql", SqlEngine::MySql),
            ("MSSQL", SqlEngine::SqlServer),
            ("MSSQLNATIVE", SqlEngine::SqlServer),
            ("mssql", SqlEngine::SqlServer),
            ("ORACLE", SqlEngine::Oracle),
            ("oracle", SqlEngine::Oracle),
            ("SNOWFLAKE", SqlEngine::Snowflake),
            ("H2", SqlEngine::H2),
            ("REDSHIFT", SqlEngine::Other("redshift".into())),
            ("access", SqlEngine::Other("access".into())),
        ] {
            assert_eq!(SqlEngine::named(name), e, "{name}");
        }
    }

    #[test]
    fn only_landed_engines_are_lakehouse_sources() {
        assert_eq!(SqlEngine::Postgres.lakehouse(), Some("postgres"));
        assert_eq!(SqlEngine::Oracle.lakehouse(), Some("oracle"));
        assert_eq!(SqlEngine::MySql.lakehouse(), Some("mysql"));
        assert_eq!(SqlEngine::SqlServer.lakehouse(), Some("sqlserver"));
        assert_eq!(SqlEngine::named("REDSHIFT").lakehouse(), None);
        assert_eq!(SqlEngine::Snowflake.lakehouse(), None);
    }

    #[test]
    fn the_old_per_tool_rules_hold() {
        assert!(SqlEngine::named("vertica").folds_lower());
        assert!(!SqlEngine::MySql.folds_lower());
        assert!(SqlEngine::named("sybase").integer_division_truncates());
        assert!(SqlEngine::SqlServer.integer_division_truncates());
        assert!(!SqlEngine::MySql.integer_division_truncates());
        assert!(!SqlEngine::Oracle.integer_division_truncates());
        assert!(!SqlEngine::Other("unknown".into()).integer_division_truncates());
    }
}
