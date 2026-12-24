use super::*;
use datafusion::arrow::array::{Int64Array, RecordBatch, StringArray};
use datafusion::datasource::MemTable;
use datafusion::prelude::SessionContext;

fn base() -> Arc<dyn TableProvider> {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("email", DataType::Utf8, true),
        Field::new("org_id", DataType::Int64, false),
    ]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from(vec![1, 2, 3])),
            Arc::new(StringArray::from(vec![
                "ann@acme.io",
                "bob@acme.io",
                "cy@else.io",
            ])),
            Arc::new(Int64Array::from(vec![11, 12, 13])),
        ],
    )
    .unwrap();
    Arc::new(MemTable::try_new(schema, vec![vec![batch]]).unwrap())
}

fn rule(filter: Option<&str>, masks: &[(&str, &str)]) -> Rule {
    Rule {
        row_filter: filter.map(str::to_string),
        masks: masks
            .iter()
            .map(|(c, m)| (c.to_string(), m.to_string()))
            .collect(),
        policies: vec!["p".into()],
    }
}

async fn rows(rule: Rule, sql: &str) -> Vec<Vec<String>> {
    let ctx = SessionContext::new();
    ctx.register_table("t", Arc::new(GuardedTable::new(base(), rule)))
        .unwrap();
    let batches = ctx.sql(sql).await.unwrap().collect().await.unwrap();
    let mut out = vec![];
    for b in batches {
        for r in 0..b.num_rows() {
            out.push(
                (0..b.num_columns())
                    .map(|c| {
                        datafusion::arrow::util::display::array_value_to_string(b.column(c), r)
                            .unwrap()
                    })
                    .collect(),
            );
        }
    }
    out
}

#[tokio::test]
async fn rows_are_filtered_and_a_masked_column_never_shows_its_value() {
    let r = rule(Some("org_id IN (11, 13)"), &[("email", "hash")]);
    let got = rows(r.clone(), "SELECT id, email FROM t ORDER BY id").await;
    assert_eq!(got.len(), 2, "org 12 is filtered out");
    assert_eq!(got[0][0], "1");
    assert_eq!(got[0][1].len(), 64, "a SHA-256 in hex");
    assert!(!got.iter().any(|row| row[1].contains('@')));
    // A filter on the clear value finds nothing: it sees the mask.
    let none = rows(
        r.clone(),
        "SELECT count(*) FROM t WHERE email = 'ann@acme.io'",
    )
    .await;
    assert_eq!(none[0][0], "0");
    // An aggregate sees only the mask too.
    let max = rows(r, "SELECT max(email) FROM t").await;
    assert!(!max[0][0].contains('@'));
}

#[tokio::test]
async fn null_and_partial_masks_and_a_projection_of_unmasked_columns() {
    let got = rows(rule(None, &[("email", "null")]), "SELECT email FROM t").await;
    assert!(got.iter().all(|r| r[0].is_empty()), "{got:?}");
    let got = rows(
        rule(None, &[("email", "partial")]),
        "SELECT email FROM t ORDER BY email",
    )
    .await;
    assert_eq!(got[0][0], "an***");
    let got = rows(
        rule(Some("org_id = 12"), &[("email", "null")]),
        "SELECT id, org_id FROM t",
    )
    .await;
    assert_eq!(got, vec![vec!["2".to_string(), "12".to_string()]]);
}

#[test]
fn the_document_is_read_and_a_bad_reload_keeps_the_last_good_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("policies.json");
    std::fs::write(
        &path,
        serde_json::json!({
            "labelled": {"Doli_Dolibarr.LLX_Societe": {"EMAIL": ["email"]}},
            "grants": [{"policy": "analysts", "group": "analysts", "tables": ["doli_dolibarr.llx_societe"],
                        "masks": {"email": "hash"}}],
        })
        .to_string(),
    )
    .unwrap();
    let p = Policies::read(&path).unwrap();
    assert_eq!(
        p.rule("analysts", "doli_dolibarr", "llx_societe").masks["email"],
        "hash"
    );
    assert_eq!(
        p.rule("bi", "doli_dolibarr", "llx_societe").masks["email"],
        "null",
        "deny by default"
    );
    assert!(p.rule("bi", "doli_dolibarr", "llx_user").is_open());
    std::fs::write(&path, "not json").unwrap();
    p.reload();
    assert_eq!(
        p.rule("analysts", "doli_dolibarr", "llx_societe").masks["email"],
        "hash"
    );
    assert!(
        Policies::read(&dir.path().join("missing.json")).is_err(),
        "no file, no start"
    );
}

#[tokio::test]
async fn a_missing_value_stays_missing_under_every_mask() {
    let schema = Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("email", DataType::Utf8, true),
    ]));
    let batch = RecordBatch::try_new(
        schema.clone(),
        vec![
            Arc::new(Int64Array::from(vec![1, 2])),
            Arc::new(StringArray::from(vec![Some("ann@acme.io"), None])),
        ],
    )
    .unwrap();
    let table: Arc<dyn TableProvider> =
        Arc::new(MemTable::try_new(schema, vec![vec![batch]]).unwrap());
    for kind in ["hash", "partial"] {
        let ctx = SessionContext::new();
        ctx.register_table(
            "t",
            Arc::new(GuardedTable::new(
                table.clone(),
                rule(None, &[("email", kind)]),
            )),
        )
        .unwrap();
        let b = ctx
            .sql("SELECT email FROM t ORDER BY id")
            .await
            .unwrap()
            .collect()
            .await
            .unwrap();
        let col = b[0].column(0);
        assert!(!col.is_null(0), "{kind}: a value is masked, not removed");
        assert!(col.is_null(1), "{kind}: a missing value stays missing");
    }
}
