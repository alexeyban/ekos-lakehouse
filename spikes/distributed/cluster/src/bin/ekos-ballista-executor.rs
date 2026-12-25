//! Ballista's executor (its own `main`, without the log-file options) with the engine's functions.
use ballista_core::object_store::runtime_env_with_s3_support;
use ballista_core::registry::BallistaFunctionRegistry;
use ballista_executor::config::Config;
use ballista_executor::executor_process::{ExecutorProcessConfig, start_executor_process};
use clap::Parser;
use std::sync::Arc;

#[tokio::main]
async fn main() -> ballista_core::error::Result<()> {
    let mut config: ExecutorProcessConfig = Config::parse().try_into()?;
    tracing_subscriber::fmt().with_ansi(false).init();
    let state = distributed_spike::state(distributed_spike::config())?;
    config.override_config_producer = Some(Arc::new(distributed_spike::config));
    config.override_runtime_producer = Some(Arc::new(runtime_env_with_s3_support));
    config.override_function_registry = Some(Arc::new(BallistaFunctionRegistry::from(&state)));
    start_executor_process(Arc::new(config)).await
}
