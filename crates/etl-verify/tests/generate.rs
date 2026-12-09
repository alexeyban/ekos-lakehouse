//! RFC 0281 §5: generated rows from a hand-built IR, and files that read back unchanged.

use std::collections::BTreeMap;

use ekos_lakehouse_etl_expr::{BinOp, Expr, Fidelity, KType, Lit};
use ekos_lakehouse_etl_rel::{Field, Ir, JoinKind, Op, RelNode, SourceQuery, TableRef};
use ekos_lakehouse_etl_verify::generate::{GenOptions, SourceId, generate};
use ekos_lakehouse_etl_verify::{FileSpec, parse_file, write_file};

fn node(id: usize, step: &str, op: Op, inputs: Vec<usize>, schema: Vec<Field>) -> RelNode {
    RelNode {
        id,
        step: step.into(),
        step_type: "t".into(),
        branch: None,
        op,
        inputs,
        schema,
        fidelity: Fidelity::Exact,
        notes: vec![],
        line: 0,
    }
}

fn source(id: usize, table: &str, cols: &[(&str, KType)]) -> RelNode {
    let fields: Vec<Field> = cols.iter().map(|(n, t)| Field::new(n, *t)).collect();
    let list: Vec<&str> = cols.iter().map(|(n, _)| *n).collect();
    node(
        id,
        &format!("read_{table}"),
        Op::Source {
            query: SourceQuery::Sql {
                text: format!("SELECT {} FROM {table}", list.join(", ")),
                tables: vec![TableRef {
                    connection: None,
                    schema: Some("s".into()),
                    table: table.into(),
                }],
                limit: None,
                vars: Vec::new(),
            },
        },
        vec![],
        fields,
    )
}

fn col(n: &str) -> Box<Expr> {
    Box::new(Expr::Col { name: n.into() })
}

/// orders (id, amount, cust) ⋈ customers (cid, name), filtered on amount > 100 after a rename,
/// grouped by name, plus a filter over a computed field.
fn ir() -> Ir {
    let orders = source(
        0,
        "orders",
        &[
            ("id", KType::Integer),
            ("amount", KType::Integer),
            ("cust", KType::String),
        ],
    );
    let customers = source(
        1,
        "customers",
        &[("cid", KType::String), ("name", KType::String)],
    );
    let mut renamed = orders.schema.clone();
    renamed[1].name = "amt".into();
    let project = node(
        2,
        "rename",
        Op::Project {
            items: vec![
                ("id".into(), Expr::Col { name: "id".into() }),
                (
                    "amt".into(),
                    Expr::Col {
                        name: "amount".into(),
                    },
                ),
                (
                    "cust".into(),
                    Expr::Col {
                        name: "cust".into(),
                    },
                ),
                (
                    "twice".into(),
                    Expr::Binary {
                        op: BinOp::Mul,
                        left: col("amount"),
                        right: Box::new(Expr::Lit { value: Lit::Int(2) }),
                    },
                ),
            ],
        },
        vec![0],
        renamed,
    );
    let filter = node(
        3,
        "big",
        Op::Filter {
            predicate: Expr::Binary {
                op: BinOp::And,
                left: Box::new(Expr::Binary {
                    op: BinOp::Gt,
                    left: col("amt"),
                    right: Box::new(Expr::Lit {
                        value: Lit::Int(100),
                    }),
                }),
                right: Box::new(Expr::Binary {
                    op: BinOp::Lt,
                    left: col("twice"),
                    right: Box::new(Expr::Lit {
                        value: Lit::Int(5000),
                    }),
                }),
            },
        },
        vec![2],
        vec![],
    );
    let mut joined = orders.schema.clone();
    joined.extend(customers.schema.clone());
    let join = node(
        4,
        "join",
        Op::Join {
            kind: JoinKind::Inner,
            keys: vec![("cust".into(), "cid".into())],
            condition: None,
        },
        vec![3, 1],
        joined.clone(),
    );
    let agg = node(
        5,
        "by_name",
        Op::Aggregate {
            group_by: vec!["name".into()],
            aggs: vec![],
        },
        vec![4],
        vec![],
    );
    // The filter's input has the fields of the projection.
    let mut ir = Ir {
        transformation: "t".into(),
        nodes: vec![orders, customers, project, filter, join, agg],
    };
    ir.nodes[3].schema = ir.nodes[2].schema.clone();
    ir.nodes[3].schema.push(Field::new("twice", KType::Integer));
    ir.nodes[2].schema.push(Field::new("twice", KType::Integer));
    ir
}

fn rows_with(d: &ekos_lakehouse_etl_verify::generate::GenSource, purpose: &str) -> Vec<usize> {
    d.purposes
        .iter()
        .enumerate()
        .filter(|(_, p)| p.contains(purpose))
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn each_fact_adds_its_rows_with_a_purpose() {
    let d = generate(&[ir()], &GenOptions::default());
    let orders = d
        .sources
        .iter()
        .find(|s| s.source.table == "orders")
        .unwrap();
    let customers = d
        .sources
        .iter()
        .find(|s| s.source.table == "customers")
        .unwrap();
    assert_eq!(orders.purposes[0], "base row");
    // The filter on `amt` reaches `orders.amount` through the rename: 100, 99, 101, null.
    let amount: Vec<Option<&str>> = rows_with(orders, "filter amt > 100")
        .iter()
        .map(|i| orders.rows[*i][1].as_deref())
        .collect();
    assert_eq!(amount, vec![Some("100"), Some("99"), Some("101"), None]);
    // The join key: one row on both sides, one on each side only.
    let on_both = rows_with(orders, "key cust = cid at step join: on both sides");
    assert_eq!(orders.rows[on_both[0]][2].as_deref(), Some("K100"));
    let c_both = rows_with(customers, "key cust = cid at step join: on both sides");
    assert_eq!(customers.rows[c_both[0]][0].as_deref(), Some("K100"));
    assert_eq!(rows_with(orders, "on the main side only").len(), 1);
    assert_eq!(rows_with(customers, "on the lookup side only").len(), 1);
    // The group key `name`: a second customers row with the base row's name.
    let dup = rows_with(customers, "key name at step by_name");
    assert_eq!(dup.len(), 1);
    assert_eq!(customers.rows[dup[0]][1], customers.rows[0][1]);
    // Traps: an integer column gets 0, -1 and 7; a text column "" and non-ASCII text.
    assert!(rows_with(orders, "orders.amount: not whole when divided").len() == 1);
    assert!(rows_with(customers, "customers.name: empty string").len() == 1);
    // The computed field cannot be traced.
    assert!(
        d.untraced
            .iter()
            .any(|u| u.step == "big" && u.fact == "predicate twice < 5000"),
        "{:?}",
        d.untraced
    );
}

#[test]
fn the_same_ir_gives_the_same_rows_and_the_cap_lists_what_it_cut() {
    let a = generate(&[ir()], &GenOptions::default());
    let b = generate(&[ir()], &GenOptions::default());
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
    let small = generate(
        &[ir()],
        &GenOptions {
            max_rows: 3,
            ..Default::default()
        },
    );
    for s in &small.sources {
        assert!(s.rows.len() <= 3);
    }
    assert!(small.cut.iter().any(|(sid, _)| *sid
        == SourceId {
            schema: Some("s".into()),
            table: "orders".into()
        }));
}

#[test]
fn a_column_the_job_declares_not_nullable_gets_no_null() {
    let orders = SourceId {
        schema: Some("s".into()),
        table: "orders".into(),
    };
    let nulls = |d: &ekos_lakehouse_etl_verify::generate::Dataset, col: &str| {
        let s = d.sources.iter().find(|s| s.source == orders).unwrap();
        let i = s.columns.iter().position(|c| c.name == col).unwrap();
        s.rows.iter().filter(|r| r[i].is_none()).count()
    };
    let all = generate(&[ir()], &GenOptions::default());
    let first = all
        .sources
        .iter()
        .find(|s| s.source == orders)
        .unwrap()
        .columns[0]
        .name
        .clone();
    assert!(nulls(&all, &first) > 0);
    let kept = generate(
        &[ir()],
        &GenOptions {
            not_null: vec![(orders.clone(), first.clone())],
            ..Default::default()
        },
    );
    assert_eq!(nulls(&kept, &first), 0);
}

#[test]
fn a_source_query_that_is_not_plain_columns_is_untraced() {
    let mut ir = ir();
    if let Op::Source {
        query: SourceQuery::Sql { text, .. },
    } = &mut ir.nodes[1].op
    {
        *text = "SELECT cid, upper(name) AS name FROM customers".into();
    }
    let d = generate(&[ir], &GenOptions::default());
    assert!(d.sources.iter().all(|s| s.source.table != "customers"));
    assert!(d.untraced.iter().any(|u| u.step == "read_customers"));
}

fn spec() -> FileSpec {
    FileSpec {
        file: "f.csv".into(),
        job: "j".into(),
        component: "c".into(),
        columns: vec![
            ("A".into(), KType::String),
            ("N".into(), KType::Integer),
            ("D".into(), KType::Date),
            ("ekos_file".into(), KType::String),
        ],
        separator: ";".into(),
        header: 1,
        encoding: "UTF-8".into(),
        remove_empty_rows: false,
        csv_quoting: false,
        excel: false,
        patterns: BTreeMap::from([("D".to_string(), "dd/MM/yyyy".to_string())]),
    }
}

#[test]
fn a_written_file_reads_back_to_the_same_rows() {
    let rows = vec![
        vec![
            Some("x".into()),
            Some("1".into()),
            Some("2024-02-29 00:00:00".into()),
            None,
        ],
        vec![Some("".into()), None, None, None],
        vec![
            Some("Ünï".into()),
            Some("-7".into()),
            Some("2023-12-31 00:00:00".into()),
            None,
        ],
    ];
    let s = spec();
    let bytes = write_file(&s, &rows).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("29/02/2024"));
    let back = parse_file(&bytes, &s, "p").unwrap();
    let want: Vec<Vec<Option<String>>> = rows
        .into_iter()
        .map(|mut r| {
            r[3] = Some("p".into());
            r
        })
        .collect();
    assert_eq!(back, want);
}

#[test]
fn what_would_not_read_back_is_refused() {
    let s = spec();
    for (row, why) in [
        (vec![None, Some("1".into()), None], "a null text field"),
        (vec![Some("a;b".into()), None, None], "holds the separator"),
        (vec![Some("a\nb".into()), None, None], "holds a line break"),
    ] {
        let e = write_file(&s, &[row]).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    let mut one = spec();
    one.columns.truncate(1);
    let e = write_file(&one, &[vec![Some("".into())]]).unwrap_err();
    assert!(e.contains("an empty line"), "{e}");
    let mut latin = spec();
    latin.encoding = "ISO-8859-1".into();
    assert!(write_file(&latin, &[vec![Some("✓".into()), None, None]]).is_err());
    assert_eq!(
        write_file(&latin, &[vec![Some("é".into()), None, None]]).unwrap(),
        b"A;N;D\n\xe9;;\n"
    );
    let mut ascii = spec();
    ascii.encoding = "US-ASCII".into();
    assert!(write_file(&ascii, &[vec![Some("é".into()), None, None]]).is_err());
    let bytes = write_file(&ascii, &[vec![Some("e".into()), None, None]]).unwrap();
    assert_eq!(bytes, b"A;N;D\ne;;\n");
    let rows = parse_file(&bytes, &ascii, "f.csv").unwrap();
    assert_eq!(rows[0][0].as_deref(), Some("e"));
}

#[test]
fn a_byte_us_ascii_cannot_map_is_replaced_as_java_reads_it() {
    let mut ascii = spec();
    ascii.encoding = "US-ASCII".into();
    let rows = parse_file(b"A;N;D\n\xe9;;\n", &ascii, "f.csv").unwrap();
    assert_eq!(rows[0][0].as_deref(), Some("\u{fffd}"));
}

#[test]
fn a_lookup_gets_its_key_twice_and_identical_probes_are_one_row() {
    let main = source(
        0,
        "sales",
        &[("pid", KType::Integer), ("qty", KType::Integer)],
    );
    let lookup = node(
        1,
        "find_product",
        Op::Lookup {
            table: Some(TableRef {
                connection: None,
                schema: Some("s".into()),
                table: "product".into(),
            }),
            keys: vec![("pid".into(), "id".into())],
            values: vec![ekos_lakehouse_etl_rel::LookupValue {
                name: "label".into(),
                rename: "label".into(),
                default: None,
                ty: KType::String,
            }],
            valid_at: None,
            inner: false,
        },
        vec![0],
        vec![],
    );
    // Two facts asking for the same duplicate row on `sales`: one row serves both.
    let distinct = node(
        2,
        "uniq",
        Op::Distinct {
            keys: vec!["pid".into()],
            count: None,
        },
        vec![0],
        vec![],
    );
    let agg = node(
        3,
        "by_pid",
        Op::Aggregate {
            group_by: vec!["pid".into()],
            aggs: vec![],
        },
        vec![0],
        vec![],
    );
    let ir = Ir {
        transformation: "t".into(),
        nodes: vec![main, lookup, distinct, agg],
    };
    let d = generate(&[ir], &GenOptions::default());
    let product = d
        .sources
        .iter()
        .find(|s| s.source.table == "product")
        .unwrap();
    let with_hit: Vec<&Vec<Option<String>>> = product
        .rows
        .iter()
        .filter(|r| r[0].as_deref() == Some("100"))
        .collect();
    assert_eq!(with_hit.len(), 2, "{:?}", product.rows);
    let sales = d
        .sources
        .iter()
        .find(|s| s.source.table == "sales")
        .unwrap();
    let dup = rows_with(sales, "key pid at step uniq");
    assert_eq!(dup.len(), 1);
    assert!(
        sales.purposes[dup[0]].contains("key pid at step by_pid"),
        "{:?}",
        sales.purposes
    );
}
