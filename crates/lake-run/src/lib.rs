//! Builds a dbt project on the native engine (EKOS RFC 0310): the subset of dbt that EKOS generates, read
//! from the project on disk. What is outside it stops the run and is named; nothing is skipped in silence.
//! What dbt itself does with the same project is the reference: `tests/` holds its answers.

mod build;
mod jinja;
mod materialize;
mod project;
mod results;
mod tests_sql;

pub use build::{Options, Outcome, Report, Status, build};
pub use project::{Kind, Node, Project, Severity, Test, TestKind};
pub use results::{nodes, write};

/// The `profile` of a project whose SQL is the engine's own. A project in Trino's SQL runs here without an
/// error and with other answers, so it is refused.
pub const PROFILE: &str = "ekos_lake";
