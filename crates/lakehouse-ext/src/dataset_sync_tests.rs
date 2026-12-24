use super::*;
use ekos_govern::products::{Publication, Spec};
use ekos_lakehouse_gold::dashboard::Mart;
use ekos_lakehouse_gold::{ColRef, MartSpec, Resolved};
use std::cell::RefCell;

fn agg(term: &str, func: &str, distinct: bool) -> Resolved {
    Resolved {
        term: term.into(),
        section: "measures",
        written: format!("{func} of t.c"),
        resolution: Ok(Term::Aggregate {
            func: func.into(),
            distinct,
            arg: Some(ColRef {
                table: "t".into(),
                column: "c".into(),
            }),
            table: "t".into(),
        }),
        how: String::new(),
        via: vec![],
    }
}

fn mart() -> Mart {
    Mart {
        spec: MartSpec {
            mart: "sales_by_month".into(),
            grain: vec!["month".into()],
            dimensions: vec![("month".into(), "month of llx_facture.datef".into())],
            measures: vec![
                ("sales".into(), "sum of llx_facture.total_ht".into()),
                ("lines".into(), "count of llx_facturedet".into()),
                (
                    "customers".into(),
                    "count distinct of llx_facture.fk_soc".into(),
                ),
            ],
            filters: vec![],
            prose: "Invoiced sales per month.\n".into(),
        },
        digest: "d".into(),
        resolved: vec![
            agg("sales", "sum", false),
            agg("lines", "count", false),
            agg("customers", "count", true),
        ],
    }
}

fn product(published: bool, matches: bool) -> Product {
    let mut p = Product {
        name: "Sales".into(),
        purpose: "Sales per month".into(),
        owner: Some("Dana Analyst".into()),
        domain: None,
        tables: vec![],
        contents: vec![],
        reads: vec![],
        terms: vec![],
        access: "ask Dana".into(),
        spec: Some(Spec {
            mart: "sales_by_month".into(),
            path: "marts/sales_by_month.md".into(),
            digest: "x".into(),
            approved_by: "sam".into(),
            approved_at: "2026-12-01".into(),
            merged_by: None,
            merged_at: None,
            model_matches_spec: matches,
        }),
        publication: None,
        changed_by: "dana".into(),
    };
    if published {
        p.publication = Some(Publication {
            by: "dana".into(),
            at: "2026-12-02".into(),
            digest: p.digest(),
        });
    }
    p
}

#[test]
fn the_dataset_says_what_the_specification_says() {
    let d = desired(&mart(), "gold", &[], &[], &[]);
    assert!(
        d.description
            .starts_with("Invoiced sales per month.\n\nMaintained by EKOS")
    );
    assert_eq!(
        d.columns,
        vec![
            ("month".into(), "month of llx_facture.datef".into()),
            ("sales".into(), "sum of llx_facture.total_ht".into()),
            ("lines".into(), "count of llx_facturedet".into()),
            (
                "customers".into(),
                "count distinct of llx_facture.fk_soc".into()
            ),
        ]
    );
    let m: Vec<(&str, &str)> = d
        .metrics
        .iter()
        .map(|m| (m.name.as_str(), m.expression.as_str()))
        .collect();
    assert_eq!(m, vec![("sales", "SUM(sales)"), ("lines", "SUM(lines)")]);
    assert_eq!(d.skipped.len(), 1, "a distinct count does not roll up");
    assert!(d.skipped[0].starts_with("customers:"));
    assert!(d.owners.is_empty());
    assert_eq!(d.certification, None);
}

#[test]
fn owners_come_from_the_product_then_its_domain() {
    let p = product(false, true);
    assert_eq!(
        owners_of("sales_by_month", std::slice::from_ref(&p), &[]),
        vec!["Dana Analyst"]
    );
    let mut q = p.clone();
    q.owner = None;
    q.domain = Some("Finance".into());
    let dom = Domain {
        name: "Finance".into(),
        description: String::new(),
        owners: vec!["sam".into(), "kim".into()],
        stewards: vec![],
        rules: vec![],
        confirmation: None,
        changed_by: String::new(),
    };
    assert_eq!(
        owners_of("sales_by_month", &[q.clone()], &[dom]),
        vec!["sam", "kim"]
    );
    assert!(owners_of("other_mart", &[p], &[]).is_empty());
}

#[test]
fn ekos_certifies_only_a_product_published_as_built() {
    assert!(certification_of("sales_by_month", &[product(true, true)]).is_some());
    assert_eq!(
        certification_of("sales_by_month", &[product(false, true)]),
        None
    );
    assert_eq!(
        certification_of("sales_by_month", &[product(true, false)]),
        None
    );
    let mut edited = product(true, true);
    edited.purpose = "changed since publication".into();
    assert_eq!(certification_of("sales_by_month", &[edited]), None);
}

#[test]
fn owners_match_one_user_or_none() {
    let users = vec![
        User {
            id: 1,
            name: "Dana Analyst".into(),
            email: "analyst@example.invalid".into(),
        },
        User {
            id: 2,
            name: "Sam Lee".into(),
            email: "sam@example.invalid".into(),
        },
        User {
            id: 3,
            name: "Sam Lee".into(),
            email: "slee@example.invalid".into(),
        },
    ];
    let (ids, missing) = match_owners(
        &[
            "dana analyst".into(),
            "analyst".into(),
            "Sam Lee".into(),
            "nobody".into(),
        ],
        &users,
    );
    assert_eq!(ids, vec![1]);
    assert_eq!(
        missing,
        vec!["sam lee", "nobody"],
        "two users named alike are no match"
    );
}

// ───────────── an in-memory Superset with the REST API's replace-the-list semantics ─────────────

struct Fake {
    datasets: RefCell<Vec<Value>>,
    writes: RefCell<Vec<String>>,
}

impl Fake {
    fn new() -> Self {
        Fake {
            datasets: RefCell::new(vec![]),
            writes: RefCell::new(vec![]),
        }
    }
}

impl SupersetApi for Fake {
    fn read(&self, path: &str) -> anyhow::Result<Value> {
        if path.starts_with("/api/v1/dataset/related/owners") {
            return Ok(json!({"result": [
                {"value": 7, "text": "Dana Analyst", "extra": {"email": "analyst@example.invalid"}}
            ]}));
        }
        if path.starts_with("/api/v1/dataset/?q=") {
            return Ok(
                json!({"result": self.datasets.borrow().iter().map(|d| json!({
                "id": d["id"], "table_name": d["table_name"], "schema": d["schema"],
                "database": {"id": 1}, "sql": null})).collect::<Vec<_>>()}),
            );
        }
        let id: i64 = path.trim_start_matches("/api/v1/dataset/").parse()?;
        let ds = self.datasets.borrow();
        let d = ds.iter().find(|d| d["id"] == id).cloned().unwrap();
        Ok(json!({"result": d}))
    }

    fn write(&self, method: &str, path: &str, body: Option<&Value>) -> anyhow::Result<Value> {
        self.writes.borrow_mut().push(format!("{method} {path}"));
        let body = body.cloned().unwrap_or(Value::Null);
        let mut ds = self.datasets.borrow_mut();
        if method == "POST" {
            let id = ds.len() as i64 + 1;
            let cols: Vec<Value> = ["month", "sales", "lines", "customers"]
                .iter()
                .enumerate()
                .map(|(i, c)| json!({"id": i + 1, "column_name": c, "description": null}))
                .collect();
            ds.push(
                json!({"id": id, "table_name": body["table_name"], "schema": body["schema"],
                           "description": null, "columns": cols, "metrics": [
                               {"id": 1, "metric_name": "count", "expression": "COUNT(*)",
                                "description": null, "extra": null}],
                           "owners": [], "extra": null}),
            );
            return Ok(json!({"id": id}));
        }
        let id: i64 = path
            .trim_start_matches("/api/v1/dataset/")
            .split('?')
            .next()
            .unwrap()
            .parse()?;
        let d = ds.iter_mut().find(|d| d["id"] == id).unwrap();
        for (k, v) in body.as_object().unwrap() {
            match k.as_str() {
                "owners" => {
                    d["owners"] = json!(
                        v.as_array()
                            .unwrap()
                            .iter()
                            .map(|i| json!({"id": i}))
                            .collect::<Vec<_>>()
                    );
                }
                "metrics" => {
                    let mut next = 100;
                    d["metrics"] = json!(
                        v.as_array()
                            .unwrap()
                            .iter()
                            .map(|m| {
                                let mut m = m.clone();
                                if m.get("id").is_none() {
                                    next += 1;
                                    m["id"] = json!(next);
                                }
                                m
                            })
                            .collect::<Vec<_>>()
                    );
                }
                _ => d[k] = v.clone(),
            }
        }
        Ok(Value::Null)
    }
}

#[test]
fn a_second_run_writes_nothing() {
    let sup = Fake::new();
    let d = desired(&mart(), "gold", &[product(true, true)], &[], &[]);
    let first = sync(&sup, 1, std::slice::from_ref(&d), false).unwrap();
    assert!(first[0].created && first[0].wrote);
    for want in [
        "description",
        "column sales: description",
        "metric sales: added",
        "metric lines: added",
        "certification",
        "owners",
    ] {
        assert!(
            first[0].changes.iter().any(|c| c == want),
            "{want}: {:?}",
            first[0].changes
        );
    }
    let n = sup.writes.borrow().len();
    let second = sync(&sup, 1, std::slice::from_ref(&d), false).unwrap();
    assert!(second[0].changes.is_empty(), "{:?}", second[0].changes);
    assert!(!second[0].wrote);
    assert_eq!(
        sup.writes.borrow().len(),
        n,
        "no request written on the second run"
    );
    let ds = sup.datasets.borrow();
    let names: Vec<&str> = ds[0]["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["metric_name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec!["count", "sales", "lines"],
        "Superset's own metric is kept"
    );
}

#[test]
fn drift_is_put_back_and_a_persons_work_is_kept() {
    let sup = Fake::new();
    let d = desired(&mart(), "gold", &[], &[], &[]);
    sync(&sup, 1, std::slice::from_ref(&d), false).unwrap();
    {
        let mut ds = sup.datasets.borrow_mut();
        let x = &mut ds[0];
        x["description"] = json!("edited in Superset");
        for m in x["metrics"].as_array_mut().unwrap() {
            if m["metric_name"] == "sales" {
                m["expression"] = json!("SUM(sales) * 2");
            }
        }
        x["metrics"].as_array_mut().unwrap().push(json!(
            {"id": 50, "metric_name": "margin", "expression": "SUM(m)", "description": null, "extra": null}));
        x["extra"] =
            json!(r#"{"certification": {"certified_by": "Finance team", "details": "ok"}}"#);
    }
    let out = sync(&sup, 1, std::slice::from_ref(&d), false).unwrap();
    assert!(out[0].changes.contains(&"description".to_string()));
    assert!(
        out[0]
            .changes
            .contains(&"metric sales: put back".to_string())
    );
    assert!(out[0].notes.iter().any(|n| n.contains("Finance team")));
    assert!(out[0].notes.iter().any(|n| n.contains("names no owner")));
    let ds = sup.datasets.borrow();
    let m = ds[0]["metrics"].as_array().unwrap();
    assert!(
        m.iter().any(|m| m["metric_name"] == "margin"),
        "a person's metric stays"
    );
    assert!(
        m.iter()
            .any(|m| m["metric_name"] == "sales" && m["expression"] == "SUM(sales)")
    );
    assert!(ds[0]["extra"].as_str().unwrap().contains("Finance team"));
}

#[test]
fn a_dry_run_writes_nothing() {
    let sup = Fake::new();
    let d = desired(&mart(), "gold", &[], &[], &[]);
    let out = sync(&sup, 1, &[d], true).unwrap();
    assert_eq!(out[0].changes, vec!["dataset: created"]);
    assert!(sup.writes.borrow().is_empty());
}

fn term(name: &str, asset: &str, approved: bool) -> GlossaryTerm {
    let mut t = GlossaryTerm {
        domain: "Finance".into(),
        name: name.into(),
        definition: "d".into(),
        synonyms: vec![],
        parent: None,
        owner: None,
        links: vec![glossary::Link {
            asset: asset.into(),
            how: "person".into(),
        }],
        source: "person".into(),
        approval: None,
        deprecated: None,
        changed_by: "sam".into(),
    };
    if approved {
        t.approval = Some(glossary::Approval {
            by: "sam".into(),
            at: "2026-12-01".into(),
            digest: t.digest(),
        });
    }
    t
}

#[test]
fn an_approved_term_leads_its_description_and_a_draft_does_not() {
    let terms = vec![
        term(
            "Net sales",
            "lakehouse/gold/gold__sales_by_month.sales",
            true,
        ),
        term(
            "Invoice line",
            "lakehouse/gold/gold__sales_by_month.lines",
            false,
        ),
        term("Sales mart", "lakehouse/gold/sales_by_month", true),
    ];
    let d = desired(&mart(), "gold", &[], &[], &terms);
    assert!(
        d.description
            .starts_with("[Sales mart] Invoiced sales per month.")
    );
    let col = |n: &str| d.columns.iter().find(|(c, _)| c == n).unwrap().1.clone();
    assert_eq!(col("sales"), "[Net sales] sum of llx_facture.total_ht");
    assert_eq!(
        col("lines"),
        "count of llx_facturedet",
        "a draft term is not shown"
    );
    assert_eq!(col("month"), "month of llx_facture.datef");
}
