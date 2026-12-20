//! Errors as a PostgreSQL client reads them: a code it knows, and no inside of the server.

use datafusion::common::SchemaError;
use datafusion::error::DataFusionError;
use pgwire::error::{ErrorInfo, PgWireError};

pub fn error(code: &str, message: impl Into<String>) -> PgWireError {
    PgWireError::UserError(Box::new(ErrorInfo::new(
        "ERROR".into(),
        code.into(),
        message.into(),
    )))
}

pub fn fatal(code: &str, message: impl Into<String>) -> PgWireError {
    PgWireError::UserError(Box::new(ErrorInfo::new(
        "FATAL".into(),
        code.into(),
        message.into(),
    )))
}

pub fn of_query(e: DataFusionError) -> PgWireError {
    let code = match e.find_root() {
        DataFusionError::SQL(..) => "42601",
        DataFusionError::SchemaError(s, _) => match s.as_ref() {
            SchemaError::FieldNotFound { .. } => "42703",
            SchemaError::AmbiguousReference { .. } => "42702",
            _ => "42P10",
        },
        DataFusionError::Plan(m) if m.contains("table '") && m.contains("not found") => "42P01",
        DataFusionError::Plan(m) if m.contains("Invalid function") => "42883",
        DataFusionError::Plan(_) => "42000",
        DataFusionError::NotImplemented(_) => "0A000",
        DataFusionError::ResourcesExhausted(_) => "53200",
        DataFusionError::Execution(_) | DataFusionError::ArrowError(..) => "22000",
        // The catalog or the storage: its text may hold an address, and the client cannot act on it.
        _ => {
            let id = format!("{:08x}", rand::random::<u32>());
            tracing::error!("[{id}] {e}");
            return error(
                "58000",
                format!(
                    "the lakehouse could not be read; the server's log has the reason under {id}"
                ),
            );
        }
    };
    // What went wrong, and not which of the optimizer's rules met it.
    error(code, e.find_root().strip_backtrace())
}
