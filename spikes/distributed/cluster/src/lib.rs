//! Spike P8.2: a Ballista session that knows what an `ekos-lake` session knows: its functions, its cast rule
//! and its settings. The scheduler, every executor and the client build theirs from here, so a plan one of them
//! writes names nothing another lacks.

use ballista_core::object_store::{session_config_with_s3_support, session_state_with_s3_support};
use datafusion::error::Result;
use datafusion::execution::SessionState;
use datafusion::prelude::{SessionConfig, SessionContext};
use ekos_lakehouse_engine::{casts, functions, trino};

/// The settings of `lakehouse_engine::session::Engine::new`, over Ballista's own.
pub fn config() -> SessionConfig {
    session_config_with_s3_support()
        .set_str("datafusion.execution.time_zone", "+00:00")
        .set_usize("datafusion.sql_parser.recursion_limit", 150)
        .set_str("datafusion.sql_parser.default_null_ordering", "nulls_last")
        .set_bool("datafusion.sql_parser.map_string_types_to_utf8view", false)
}

/// Ballista's state with object storage, and the engine's functions and rule added to it.
pub fn state(config: SessionConfig) -> Result<SessionState> {
    let ctx = SessionContext::new_with_state(session_state_with_s3_support(config)?);
    add(&ctx);
    Ok(ctx.state())
}

/// The engine's functions and cast rule, as `Engine::new` adds them.
pub fn add(ctx: &SessionContext) {
    functions::register(ctx);
    trino::register(ctx);
    casts::register(ctx, vec![]);
}
