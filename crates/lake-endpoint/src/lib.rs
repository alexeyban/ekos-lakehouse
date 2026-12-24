//! The lakehouse's tables, read-only, over the PostgreSQL wire protocol (EKOS RFC 0311).
//!
//! The wire protocol is `pgwire`, the rows `arrow-pg`, most of `pg_catalog` `datafusion-pg-catalog`. The
//! connection, the sign-in and what a statement may do are here and not `datafusion-postgres`'s own
//! server: that one serves in the clear when its certificate cannot be read, gives every client one
//! session, and rewrites people's queries with rules meant for `pg_catalog` (a subquery that looks at
//! the outer row becomes NULL).

mod access;
mod connection;
mod errors;
mod flight;
mod functions;
mod listing;
mod meaning;
mod names;
mod nothing;
mod policy;
mod server;
mod statement;
mod stop;
mod system;

pub use server::{Server, serve};
