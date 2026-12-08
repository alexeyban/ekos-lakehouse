//! RFC 0281 §4: mutation operators, stable ids, the printer control and scoring.

use std::collections::BTreeMap;

use ekos_lakehouse_etl_verify::Outcome;
use ekos_lakehouse_etl_verify::mutate::*;

const SQL: &str = "SELECT a.id, COALESCE(b.name, 'x') AS name FROM t AS a LEFT JOIN u AS b ON a.id = b.id AND b.ok IS NULL WHERE a.n > 10 AND a.s <> 'z'";

#[test]
fn each_operator_comes_first_once_then_second_sites() {
    let (reprinted, ms) = mutants("m", SQL, 10).unwrap();
    assert!(reprinted.starts_with("SELECT a.id"));
    let ops: Vec<Operator> = ms.iter().map(|m| m.operator).collect();
    assert_eq!(
        &ops[..5],
        &[
            Operator::Cmp,
            Operator::DropPred,
            Operator::Join,
            Operator::Const,
            Operator::Null
        ]
    );
    for m in &ms {
        assert_ne!(m.sql, reprinted, "{m:?}");
        assert!(m.id.starts_with(&format!("m:{}:", m.operator.name())));
    }
    let join = ms.iter().find(|m| m.operator == Operator::Join).unwrap();
    assert!(
        join.sql.contains(" JOIN u AS b") && !join.sql.contains("LEFT JOIN"),
        "{}",
        join.sql
    );
    let drop = ms
        .iter()
        .find(|m| m.operator == Operator::DropPred)
        .unwrap();
    assert_eq!(drop.before, "a.n > 10");
    assert!(!drop.sql.contains("a.n > 10"), "{}", drop.sql);
    let null = ms.iter().find(|m| m.operator == Operator::Null).unwrap();
    assert!(
        null.sql.contains("b.ok IS NOT NULL") || !null.sql.contains("COALESCE"),
        "{}",
        null.sql
    );
}

#[test]
fn five_is_the_default_cap_and_ids_are_stable() {
    let (_, a) = mutants("m", SQL, MAX_MUTANTS).unwrap();
    let (_, b) = mutants("m", SQL, MAX_MUTANTS).unwrap();
    assert_eq!(a.len(), 5);
    assert_eq!(a, b);
}

/// A run's own schema names (`v<id>_`) change every run; ids and shown fragments leave them out,
/// so a person's reason for a survivor stays attached (found on fixture B: two runs, two ids).
#[test]
fn a_runs_own_names_change_no_id() {
    let one = "SELECT a.k FROM \"memory\".\"v1111aaaa_gold\".t AS a LEFT JOIN (SELECT k FROM \"memory\".\"v1111aaaa_silver\".u) AS b ON a.k = b.k WHERE a.n > 1";
    let two = one.replace("v1111aaaa_", "v2222bbbb_");
    let mut run = |sql: &str| {
        if sql.contains("<=") || sql.contains(">=") {
            differs()
        } else {
            equal()
        }
    };
    let a = check(
        "m",
        one,
        MAX_MUTANTS,
        &["v1111aaaa_"],
        &BTreeMap::new(),
        &mut run,
    );
    let b = check(
        "m",
        &two,
        MAX_MUTANTS,
        &["v2222bbbb_"],
        &BTreeMap::new(),
        &mut run,
    );
    assert!(!a.mutants.is_empty());
    let ids = |r: &ModelMutation| r.mutants.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&a), ids(&b));
    assert_eq!(a.mutants, b.mutants);
    assert!(a.mutants.iter().all(|m| !m.before.contains("v1111aaaa_")));
    // Without the hint the ids differ: the test would catch a caller that forgets it.
    let c = check("m", &two, MAX_MUTANTS, &[], &BTreeMap::new(), &mut run);
    assert_ne!(ids(&a), ids(&c));
}

#[test]
fn constants_and_comparisons_change_as_documented() {
    let (_, ms) = mutants("m", "SELECT x FROM t WHERE x >= 1.25 AND y = 'a'", 10).unwrap();
    let texts: Vec<(String, String)> = ms
        .iter()
        .map(|m| (m.before.clone(), m.after.clone()))
        .collect();
    assert!(
        texts.contains(&("x >= 1.25".into(), "x > 1.25".into())),
        "{texts:?}"
    );
    assert!(
        texts.contains(&("y = 'a'".into(), "y <> 'a'".into())),
        "{texts:?}"
    );
    assert!(texts.contains(&("1.25".into(), "1.26".into())), "{texts:?}");
    assert!(texts.contains(&("'a'".into(), "'a~'".into())), "{texts:?}");
}

#[test]
fn a_join_on_with_one_condition_becomes_on_true() {
    let (_, ms) = mutants("m", "SELECT 1 FROM t JOIN u ON t.k = u.k", 10).unwrap();
    let drop = ms
        .iter()
        .find(|m| m.operator == Operator::DropPred)
        .unwrap();
    assert!(drop.sql.contains("ON true"), "{}", drop.sql);
}

#[test]
fn not_one_query_is_refused() {
    assert!(mutants("m", "DELETE FROM t", 5).is_err());
    assert!(mutants("m", "SELECT 1; SELECT 2", 5).is_err());
}

fn equal() -> Result<Outcome, String> {
    Ok(Outcome::Equal { rows: 3 })
}

fn differs() -> Result<Outcome, String> {
    Ok(Outcome::Differs {
        legacy_rows: 3,
        dbt_rows: 2,
        only_legacy: vec![],
        only_dbt: vec![],
        only_legacy_count: 1,
        only_dbt_count: 0,
        by_column: None,
    })
}

#[test]
fn scoring_counts_kills_survivors_and_reasons() {
    let (reprinted, ms) = mutants("m", SQL, MAX_MUTANTS).unwrap();
    // The first mutant survives (with a reason), the second fails to build, the rest are killed.
    let mut reasons = BTreeMap::new();
    reasons.insert(
        ms[0].id.clone(),
        "equivalent: b.id is a foreign key".to_string(),
    );
    let first = ms[0].sql.clone();
    let second = ms[1].sql.clone();
    let mut run = |sql: &str| -> Result<Outcome, String> {
        if sql == reprinted || sql == first {
            equal()
        } else if sql == second {
            Err("Trino: line 1".into())
        } else {
            differs()
        }
    };
    let r = check("m", SQL, MAX_MUTANTS, &[], &reasons, &mut run);
    assert_eq!(r.not_run, None);
    assert_eq!((r.killed, r.scored, r.unexplained), (3, 4, 0));
    assert_eq!(r.mutants[0].status, Status::Survived);
    assert_eq!(
        r.mutants[0].reason.as_deref(),
        Some("equivalent: b.id is a foreign key")
    );
    assert!(matches!(r.mutants[1].status, Status::NotRun { .. }));

    let mut score = Score::default();
    score.add(&r);
    assert_eq!(score.summary(), "mutants: 3/4 killed");
}

#[test]
fn no_mutant_is_trusted_when_the_reprinted_sql_is_not_equal() {
    let mut run = |_: &str| differs();
    let r = check("m", SQL, MAX_MUTANTS, &[], &BTreeMap::new(), &mut run);
    assert_eq!(
        r.not_run.as_deref(),
        Some("re-printed SQL is not equal: the printer changed its meaning")
    );
    assert!(r.mutants.is_empty());
    let mut score = Score::default();
    score.add(&r);
    assert_eq!(score.models_not_run, 1);
}

#[test]
fn a_survivor_without_a_reason_is_called_weak_data() {
    let mut run = |_: &str| equal();
    let r = check(
        "m",
        "SELECT x FROM t WHERE x > 1",
        5,
        &[],
        &BTreeMap::new(),
        &mut run,
    );
    assert_eq!(r.killed, 0);
    assert_eq!(r.unexplained, r.scored);
    let mut score = Score::default();
    score.add(&r);
    assert!(
        score
            .summary()
            .contains("surviving without a reason: the data is too weak there")
    );
}
