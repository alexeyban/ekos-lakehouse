//! The native lakehouse engine (EKOS RFC 0308, 0309): DataFusion over Iceberg tables that iceberg-rust
//! reads and writes. Everything that names an iceberg-rust or DataFusion type lives in this crate.

pub mod casts;
pub mod catalog;
pub mod commit;
pub mod export;
pub mod moves;
pub use ekos_lakehouse_lake_client::config;
pub mod functions;
pub mod maintain;
pub mod parse;
pub mod rewrite;
pub mod schema;
pub mod session;
pub mod text;
pub mod trino;
pub mod write;
