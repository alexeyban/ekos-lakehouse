//! One contract, every store (RFC 0312 §9): the lease, both append fences, reading after a position, and the run
//! request inbox. SQLite always; PostgreSQL when `EKOS_FLOW_PG_URL` names a database the test may write to (its
//! `flow_*` tables are dropped first).

use flow_core::model::{Event, Key, Kind, StepDef};
use flow_core::store::{AppendError, MemStore, RunRequest, Store};

fn created(run: &str) -> Event {
    let step = StepDef {
        id: "a".into(),
        kind: Kind::Idempotent,
        needs: vec![],
        paused: None,
        command: vec![],
    };
    Event::RunCreated {
        run: run.into(),
        steps: vec![step],
        max_attempts: 3,
    }
}

fn contract(s: &mut dyn Store) {
    // The lease: taken, renewed under one epoch, refused to another holder until it runs out, then a new epoch.
    let e1 = s.lease("p1", 1_000, 100).unwrap().expect("free lease");
    assert_eq!(
        s.lease("p1", 1_050, 100).unwrap(),
        Some(e1),
        "a renewal keeps the epoch"
    );
    assert_eq!(
        s.lease("p2", 1_100, 100).unwrap(),
        None,
        "renewed until 1150"
    );
    let e2 = s.lease("p2", 1_151, 100).unwrap().expect("expired");
    assert!(e2 > e1);

    // Appends: at the right length under the current epoch only.
    s.append(e2, 0, &[created("r1")]).unwrap();
    assert_eq!(
        s.append(e1, 1, &[created("r2")]),
        Err(AppendError::Fenced),
        "a deposed epoch"
    );
    assert_eq!(
        s.append(e2, 0, &[created("r2")]),
        Err(AppendError::Fenced),
        "a stale length"
    );
    let intent = Event::Intent {
        key: Key::new("r1", "a", 1),
    };
    s.append(e2, 1, &[intent.clone(), created("r2")]).unwrap();
    assert_eq!(
        s.read_after(0).unwrap(),
        vec![created("r1"), intent.clone(), created("r2")]
    );
    assert_eq!(s.read_after(1).unwrap(), vec![intent, created("r2")]);
    assert!(s.read_after(3).unwrap().is_empty());

    // Release: only by the holder at its epoch; then anyone may take it at once.
    s.release("p1", e2).unwrap();
    assert_eq!(
        s.lease("p3", 1_160, 100).unwrap(),
        None,
        "a release by another holder does nothing"
    );
    s.release("p2", e2).unwrap();
    let e3 = s.lease("p3", 1_161, 100).unwrap().expect("released");
    assert!(e3 > e2);
    assert_eq!(s.append(e2, 3, &[created("r3")]), Err(AppendError::Fenced));

    // Requests: in order, one per run id.
    let req = |run: &str| RunRequest {
        run: run.into(),
        steps: vec![],
        max_attempts: 1,
    };
    s.submit(&req("x")).unwrap();
    s.submit(&req("y")).unwrap();
    s.submit(&req("x")).unwrap();
    let all = s.requests_after(0).unwrap();
    assert_eq!(
        all.iter().map(|(_, r)| r.run.as_str()).collect::<Vec<_>>(),
        ["x", "y"]
    );
    assert_eq!(s.requests_after(all[0].0).unwrap().len(), 1);
}

#[test]
fn memory() {
    contract(&mut MemStore::default());
}

#[test]
fn sqlite() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("state.sqlite");
    contract(&mut flow_core::sqlite::SqliteStore::open(&path).unwrap());
    // A second connection sees the same log and lease.
    let mut again = flow_core::sqlite::SqliteStore::open(&path).unwrap();
    assert_eq!(again.read_after(0).unwrap().len(), 3);
    assert_eq!(again.lease("p4", 1_200, 100).unwrap(), None);
}

#[test]
fn postgres() {
    let Ok(url) = std::env::var("EKOS_FLOW_PG_URL") else {
        eprintln!("EKOS_FLOW_PG_URL not set: PostgreSQL store not tested");
        return;
    };
    let mut c = postgres::Client::connect(&url, postgres::NoTls).unwrap();
    c.batch_execute("DROP TABLE IF EXISTS flow_lease, flow_events, flow_requests")
        .unwrap();
    contract(&mut flow_core::postgres::PgStore::connect(&url).unwrap());
    race(4, 30, || {
        Box::new(flow_core::postgres::PgStore::connect(&url).unwrap())
    });
}

/// `n` connections race to append at one length, `rounds` times: exactly one wins each round.
fn race(n: usize, rounds: u64, open: impl Fn() -> Box<dyn Store + Send> + Sync) {
    let mut s = open();
    let e = s.lease("racer", 10_000, u64::MAX / 4).unwrap().unwrap(); // after any lease the contract left
    let base = s.read_after(0).unwrap().len() as u64;
    for round in 0..rounds {
        let wins: usize = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..n)
                .map(|i| {
                    let open = &open;
                    sc.spawn(move || {
                        open()
                            .append(e, base + round, &[created(&format!("r{round}-{i}"))])
                            .is_ok() as usize
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).sum()
        });
        assert_eq!(wins, 1, "round {round}");
    }
}

#[test]
fn concurrent_appends_at_one_length_admit_one() {
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("state.sqlite");
    race(4, 50, || {
        Box::new(flow_core::sqlite::SqliteStore::open(&path).unwrap())
    });
}
