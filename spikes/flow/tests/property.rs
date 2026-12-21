//! Random scenarios with crashes at every point; each must fold to a consistent, finished run.
//! `FLOW_SEEDS=n` runs more; a failure prints its seed, and `FLOW_SEED=s` replays one.

use flow_spike::sim::{Stats, scenario};

#[test]
fn every_scenario_folds_to_a_consistent_finished_run() {
    if let Ok(s) = std::env::var("FLOW_SEED") {
        let seed: u64 = s.parse().unwrap();
        println!("{:?}", scenario(seed, 30));
        return;
    }
    let seeds: u64 = std::env::var("FLOW_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
    let mut total = Stats::default();
    let mut failures = Vec::new();
    for seed in 0..seeds {
        let n = 3 + (seed % 40) as usize;
        match std::panic::catch_unwind(|| scenario(seed, n)) {
            Ok(Ok(s)) => {
                total.ticks += s.ticks;
                total.crashes += s.crashes;
                total.fenced += s.fenced;
                total.deaths += s.deaths;
                total.takeovers += s.takeovers;
                total.interrupted += s.interrupted;
                total.retried += s.retried;
            }
            Ok(Err(e)) => failures.push(e),
            Err(_) => failures.push(format!("seed {seed}: panicked (an impossible transition)")),
        }
    }
    println!("{seeds} scenarios: {total:?}");
    assert!(failures.is_empty(), "{} of {seeds} failed:\n{}", failures.len(), failures.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
    assert!(total.crashes > 0 && total.fenced > 0 && total.deaths > 0 && total.takeovers > 0 && total.retried > 0 && total.interrupted > 0,
        "the scenarios did not exercise every kind of fault: {total:?}");
}
