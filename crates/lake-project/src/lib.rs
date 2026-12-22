//! The dbt projects EKOS generates, as they are on disk: models, snapshots, sources, tests and the edges between
//! them, with dbt's names and ids. One reader for every consumer, so they cannot disagree on what a model reads:
//! the native runner builds from it (`lake-run`, EKOS RFC 0310) and the orchestrator derives its graph from it
//! (`flow-graph`, EKOS RFC 0312 §3).

pub mod jinja;
pub mod project;

pub use project::{Kind, Node, Project, Severity, Test, TestKind};

/// The `profile` of a project whose SQL is the engine's own. A project in Trino's SQL runs here without an
/// error and with other answers, so it is refused.
pub const PROFILE: &str = "ekos_lake";
