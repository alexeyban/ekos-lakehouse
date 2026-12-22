//! Builds a dbt project on the native engine (EKOS RFC 0310): the subset of dbt that EKOS generates, read
//! from the project on disk. What is outside it stops the run and is named; nothing is skipped in silence.
//! What dbt itself does with the same project is the reference: `tests/` holds its answers.

mod build;
mod materialize;
mod results;
mod tests_sql;

pub use build::{Options, Outcome, Report, Status, build};
pub use lake_project::{Kind, Node, PROFILE, Project, Severity, Test, TestKind};
pub(crate) use lake_project::{jinja, project};
pub use results::{nodes, write};
