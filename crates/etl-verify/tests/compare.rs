//! RFC 0281 §2–§3: per-column differences, tolerances, the control.

use ekos_lakehouse_etl_verify::*;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn rows(v: &[&[Option<&str>]]) -> Vec<Row> {
    v.iter()
        .map(|r| r.iter().map(|x| x.map(str::to_string)).collect())
        .collect()
}

#[test]
fn one_wrong_column_is_named_by_key_and_by_column() {
    let h = s(&["ID", "NAME", "AMOUNT"]);
    let legacy = rows(&[
        &[Some("1"), Some("a"), Some("10")],
        &[Some("2"), Some("b"), Some("20")],
    ]);
    let dbt = rows(&[
        &[Some("1"), Some("a"), Some("11")],
        &[Some("2"), Some("b"), Some("20")],
    ]);
    let keyed = compare_with(
        &h,
        (&h, &legacy),
        (&h, &dbt),
        &CompareOptions {
            key: s(&["id"]),
            ..Default::default()
        },
    )
    .unwrap();
    let Outcome::Differs {
        by_column: Some(r), ..
    } = keyed.outcome
    else {
        panic!("{keyed:?}")
    };
    assert_eq!(r.basis, Basis::Key);
    assert_eq!(r.columns.len(), 1);
    assert_eq!(r.columns[0].column, "AMOUNT");
    assert_eq!(r.columns[0].pairs_differing, 1);
    assert_eq!(
        r.columns[0].pairs[0],
        (vec![Some("1".into())], Some("10".into()), Some("11".into()))
    );

    let Outcome::Differs {
        by_column: Some(r), ..
    } = compare(&h, (&h, &legacy), (&h, &dbt)).unwrap()
    else {
        panic!()
    };
    assert_eq!(r.basis, Basis::Column);
    assert_eq!(r.columns.len(), 1);
    assert_eq!(r.columns[0].column, "AMOUNT");
    assert_eq!(r.columns[0].only_legacy, vec![Some("10".to_string())]);
    assert_eq!(r.columns[0].only_dbt, vec![Some("11".to_string())]);
}

#[test]
fn a_value_swapped_between_rows_is_caught_by_rows_not_by_column_alone() {
    let h = s(&["A", "B"]);
    let legacy = rows(&[&[Some("1"), Some("x")], &[Some("2"), Some("y")]]);
    let dbt = rows(&[&[Some("1"), Some("y")], &[Some("2"), Some("x")]]);
    let Outcome::Differs {
        only_legacy_count,
        by_column: Some(r),
        ..
    } = compare(&h, (&h, &legacy), (&h, &dbt)).unwrap()
    else {
        panic!()
    };
    assert_eq!(only_legacy_count, 2);
    assert_eq!(r.basis, Basis::Column);
    assert!(r.columns.is_empty(), "{r:?}");
}

#[test]
fn a_key_that_is_not_unique_falls_back_to_columns_and_says_why() {
    let h = s(&["K", "V"]);
    let legacy = rows(&[&[Some("1"), Some("a")], &[Some("1"), Some("b")]]);
    let dbt = rows(&[&[Some("1"), Some("a")], &[Some("1"), Some("c")]]);
    let c = compare_with(
        &h,
        (&h, &legacy),
        (&h, &dbt),
        &CompareOptions {
            key: s(&["K"]),
            ..Default::default()
        },
    )
    .unwrap();
    let Outcome::Differs {
        by_column: Some(r), ..
    } = c.outcome
    else {
        panic!()
    };
    assert_eq!(r.basis, Basis::Column);
    assert_eq!(
        r.key_not_used.as_deref(),
        Some("the key is not unique on the legacy side")
    );
}

#[test]
fn twenty_rows_are_kept_per_side() {
    let h = s(&["A"]);
    let legacy: Vec<Row> = (0..30).map(|i| vec![Some(i.to_string())]).collect();
    let Outcome::Differs {
        only_legacy,
        only_legacy_count,
        ..
    } = compare(&h, (&h, &legacy), (&h, &[])).unwrap()
    else {
        panic!()
    };
    assert_eq!((only_legacy.len(), only_legacy_count), (20, 30));
}

#[test]
fn a_tolerance_is_explicit_counted_and_still_strict_at_a_boundary() {
    let h = s(&["X"]);
    let l = rows(&[&[Some("0.30000000000000004")]]);
    let d = rows(&[&[Some("0.3")]]);
    assert!(matches!(
        compare(&h, (&h, &l), (&h, &d)).unwrap(),
        Outcome::Differs { .. }
    ));
    let tol = Tolerance {
        decimals: Some(6),
        fraction_digits: None,
    };
    let c = compare_with(
        &h,
        (&h, &l),
        (&h, &d),
        &CompareOptions {
            key: vec![],
            tolerance: tol.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(c.outcome, Outcome::Equal { rows: 1 });
    assert_eq!(c.tolerance_applied, 1);
    assert_eq!(tol.describe(), "numbers rounded half-even to 6 decimals");

    let (l, d) = (rows(&[&[Some("0.0000015")]]), rows(&[&[Some("0.0000014")]]));
    let c = compare_with(
        &h,
        (&h, &l),
        (&h, &d),
        &CompareOptions {
            key: vec![],
            tolerance: tol,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(matches!(c.outcome, Outcome::Differs { .. }), "{c:?}");
}

#[test]
fn rounding_is_half_even_and_fractions_truncate() {
    let t = Tolerance {
        decimals: Some(1),
        fraction_digits: Some(3),
    };
    assert_eq!(t.apply(Some("0.25")).0.as_deref(), Some("0.2"));
    assert_eq!(t.apply(Some("0.35")).0.as_deref(), Some("0.4"));
    assert_eq!(t.apply(Some("0.251")).0.as_deref(), Some("0.3"));
    assert_eq!(t.apply(Some("9.96")).0.as_deref(), Some("10"));
    assert_eq!(t.apply(Some("-0.04")).0.as_deref(), Some("0"));
    assert_eq!(
        t.apply(Some("2026-01-01 10:00:00.123456")).0.as_deref(),
        Some("2026-01-01 10:00:00.123")
    );
    assert_eq!(t.apply(Some("abc")), (Some("abc".into()), false));
    assert!(Tolerance::default().is_exact());
}

#[test]
fn the_control_finds_its_planted_row_and_says_when_it_cannot_run() {
    let h = s(&["A"]);
    let r = rows(&[&[Some("1")], &[Some("2")]]);
    let c = Control::plant(&h, (&h, &r), (&h, &r));
    assert_eq!(c.found_the_planted_difference, Some(true));
    assert_eq!(c.word(), "passed");
    assert_eq!(
        serde_json::to_value(&c).unwrap(),
        serde_json::json!({"ran": true, "found_the_planted_difference": true})
    );
    let c = Control::plant(&h, (&h, &[]), (&h, &[]));
    assert!(!c.ran);
    assert_eq!(c.word(), "not run");
}

#[test]
fn a_report_carries_its_control_tolerance_and_data() {
    let m = ModelCheck::not_verified("m", "T", "disabled".into());
    let r = Report::new(
        vec![m],
        Control::not_run("nothing compared equal"),
        Tolerance::default(),
        DataOrigin::Own,
    );
    assert_eq!(
        r.summary(1, 0),
        "0 equal, 0 differ, 1 not verified; 1 models built, 0 failed to build; comparer control: not run"
    );
    let v = serde_json::to_value(&r).unwrap();
    assert_eq!(v["data"], "own");
    assert_eq!(v["tolerance_in_words"], "exact (after normalisation)");
    assert!(v.get("mutation_score").is_none());
}

/// EKOS RFC 0289: a key whose repeats the data does not order.
fn undecided() -> ekos_lakehouse_etl_verify::Undecided {
    let mut candidates = std::collections::BTreeMap::new();
    candidates.insert(
        vec![Some("0".to_string())],
        vec![
            vec![Some("A1".to_string())],
            vec![Some("Ünïcødé ✓".to_string())],
        ],
    );
    ekos_lakehouse_etl_verify::Undecided {
        key: s(&["id"]),
        columns: s(&["definition"]),
        candidates,
    }
}

#[test]
fn an_undecided_key_holding_a_candidate_is_order_dependent_never_equal() {
    let h = s(&["id", "definition"]);
    let legacy = rows(&[&[Some("0"), Some("Ünïcødé ✓")], &[Some("1"), Some("x")]]);
    let dbt = rows(&[&[Some("0"), Some("A1")], &[Some("1"), Some("x")]]);
    let options = CompareOptions {
        key: s(&["id"]),
        undecided: Some(undecided()),
        ..Default::default()
    };
    let c = compare_with(&h, (&h, &legacy), (&h, &dbt), &options).unwrap();
    assert_eq!(
        c.outcome,
        Outcome::OrderDependent {
            rows: 2,
            undecided_keys: 1,
            order_columns: s(&["definition"])
        }
    );
    // Without the undecided keys the same rows differ.
    let plain = compare_with(
        &h,
        (&h, &legacy),
        (&h, &dbt),
        &CompareOptions {
            key: s(&["id"]),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(matches!(plain.outcome, Outcome::Differs { .. }));
}

#[test]
fn a_value_no_repeat_had_still_differs_and_no_undecided_key_stays_equal() {
    let h = s(&["id", "definition"]);
    let options = CompareOptions {
        undecided: Some(undecided()),
        ..Default::default()
    };
    let legacy = rows(&[&[Some("0"), Some("Ünïcødé ✓")]]);
    let wrong = rows(&[&[Some("0"), Some("B2")]]);
    let c = compare_with(&h, (&h, &legacy), (&h, &wrong), &options).unwrap();
    assert!(matches!(c.outcome, Outcome::Differs { .. }), "{c:?}");
    let other = rows(&[&[Some("1"), Some("x")]]);
    let c = compare_with(&h, (&h, &other), (&h, &other), &options).unwrap();
    assert_eq!(c.outcome, Outcome::Equal { rows: 1 });
}
