//! The translator corpus harness (EKOS RFC 0278, Phase 0).
//!
//! Every later slice of the Talend / Pentaho completion plan is measured with this crate: it
//! reads each project of a fetched corpus (`scripts/corpus-fetch.sh`), translates it the way the
//! lakehouse does, and reduces the result to counts — the scoreboard. `compare` then says whether
//! a change made any project worse. Nothing here calls a model or a network service; `dbt parse`
//! is the only process it starts, and only when asked.
//!
//! The corpora are third-party and never vendored: the scoreboard holds counts, folded gap
//! reasons and table names only.

pub mod compare;
pub mod corpus;
pub mod dbt;
pub mod pentaho;
pub mod rootcause;
pub mod score;
pub mod scoreboard;
mod synth;
pub mod talend;

/// Run `f` on a thread with a 64 MiB stack: a real project's expressions nest deeper than the
/// default stack allows, as the harness of 6 Dec 2026 found.
pub fn with_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(f)
        .expect("spawn the worker thread")
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// The message of a caught panic.
pub fn panic_message(e: &(dyn std::any::Any + Send)) -> String {
    let msg = e
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default();
    msg.chars().take(300).collect()
}
