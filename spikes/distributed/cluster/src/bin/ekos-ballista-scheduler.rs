//! Ballista's scheduler (its own `main`, without the log-file options) with the engine's session.
use ballista_core::error::BallistaError;
use ballista_scheduler::cluster::BallistaCluster;
use ballista_scheduler::config::{Config, SchedulerConfig};
use ballista_scheduler::scheduler_process::start_server;
use clap::Parser;
use std::sync::Arc;

fn main() -> ballista_core::error::Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_io()
        .enable_time()
        .thread_stack_size(32 * 1024 * 1024)
        .build()
        .expect("a runtime")
        .block_on(async {
            let opt = Config::parse();
            tracing_subscriber::fmt().with_ansi(false).init();
            let addr = format!("{}:{}", opt.bind_host, opt.bind_port)
                .parse()
                .map_err(|e: std::net::AddrParseError| {
                    BallistaError::Configuration(e.to_string())
                })?;
            let config: SchedulerConfig = opt.try_into()?;
            let config = config
                .with_override_config_producer(Arc::new(distributed_spike::config))
                .with_override_session_builder(Arc::new(distributed_spike::state));
            let cluster = BallistaCluster::new_from_config(&config).await?;
            start_server(cluster, addr, Arc::new(config)).await
        })
}
