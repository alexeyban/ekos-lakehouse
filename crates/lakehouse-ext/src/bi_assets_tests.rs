use super::*;

fn table(name: &str, props: Value) -> KirObject {
    let mut o = KirObject::new(name, ObjectKind::Table);
    if let Value::Object(m) = props {
        o.properties = m.into_iter().collect();
    }
    o
}

fn estate() -> Vec<KirObject> {
    let mut mart = KirObject::new(
        "gold mart sales_by_month",
        ObjectKind::Custom("LakehouseMart".into()),
    );
    mart.id = det("mart");
    vec![
        table(
            "sales_by_month",
            json!({"origin": "live", "owner": "gold_doli"}),
        ),
        table(
            "sales_by_month",
            json!({"origin": "live", "owner": "other_schema"}),
        ),
        table("gold__sales_by_month", json!({"dbt_kind": "model"})),
        table("orders", json!({"dbt_kind": "source"})),
        table("dolibarr__llx_facture", json!({"dbt_kind": "model"})),
        mart,
    ]
}

#[test]
fn a_read_is_matched_by_name_and_schema_and_a_mart_brings_its_model() {
    let objs = estate();
    let refs: Vec<&KirObject> = objs.iter().collect();
    let marts = vec!["sales_by_month".to_string()];
    let t = targets("gold_doli.sales_by_month", &refs, &marts);
    let want: HashSet<KirId> = [objs[0].id, objs[2].id, objs[5].id].into();
    assert_eq!(
        t.into_iter().collect::<HashSet<_>>(),
        want,
        "not the other schema's table"
    );
    assert_eq!(
        targets("silver_doli.dolibarr__llx_facture", &refs, &marts),
        vec![objs[4].id]
    );
    assert!(
        targets("bronze.orders", &refs, &marts).is_empty(),
        "a dbt source is not a model"
    );
}

fn read() -> (Vec<BiDashboard>, Vec<BiChart>) {
    (
        vec![BiDashboard {
            id: 3,
            title: "Made by hand".into(),
            url: "/superset/dashboard/3/".into(),
            published: true,
        }],
        vec![
            BiChart {
                id: 7,
                name: "Sales".into(),
                viz: "bar".into(),
                dataset: "gold_doli.sales_by_month".into(),
                reads: vec!["gold_doli.sales_by_month".into()],
                dashboards: vec![3],
                ..Default::default()
            },
            BiChart {
                id: 8,
                name: "Loose chart".into(),
                viz: "table".into(),
                dataset: "x.nothing_known".into(),
                reads: vec!["x.nothing_known".into()],
                ..Default::default()
            },
        ],
    )
}

#[test]
fn a_second_sync_writes_nothing_and_a_removed_chart_gets_one_version() {
    let mut objs = estate();
    let marts = vec!["sales_by_month".to_string()];
    let (d, c) = read();
    let mut edges: Vec<KirRelationship> = vec![];
    let first = {
        let refs: Vec<&KirObject> = objs.iter().collect();
        plan(&d, &c, &refs, &marts, &|_| false)
    };
    assert_eq!(first.objects.len(), 3, "one dashboard, two charts");
    assert_eq!(
        first.relationships.len(),
        4,
        "three reads of chart 7 and its dashboard"
    );
    assert_eq!(first.unresolved, vec!["chart 8: x.nothing_known"]);
    let loose = first.objects.iter().find(|o| o.id == chart_id(8)).unwrap();
    assert_eq!(loose.properties["unresolved"], json!(["x.nothing_known"]));
    // As written: with the run.
    for o in &first.objects {
        let mut o = o.clone();
        o.properties.insert("run_id".into(), json!("r1"));
        objs.push(o);
    }
    edges.extend(first.relationships.iter().cloned());
    let exists = |r: &KirRelationship| edges.iter().any(|e| e.id == r.id);
    let second = {
        let refs: Vec<&KirObject> = objs.iter().collect();
        plan(&d, &c, &refs, &marts, &exists)
    };
    assert!(
        second.objects.is_empty() && second.relationships.is_empty(),
        "{second:?}"
    );
    // Chart 8 deleted in Superset.
    let third = {
        let refs: Vec<&KirObject> = objs.iter().collect();
        plan(&d, &c[..1], &refs, &marts, &exists)
    };
    assert_eq!(third.removed, 1);
    assert_eq!(third.objects.len(), 1);
    assert_eq!(third.objects[0].properties["removed"], json!(true));
    objs.push(third.objects[0].clone());
    let fourth = {
        let refs: Vec<&KirObject> = objs.iter().collect();
        plan(&d, &c[..1], &refs, &marts, &exists)
    };
    assert_eq!(fourth.removed, 0, "removed once");
}
