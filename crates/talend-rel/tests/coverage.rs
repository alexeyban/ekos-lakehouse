//! EKOS RFC 0283 (S7): generic JDBC components, custom routines, multi-statement SQL components.

use ekos_lakehouse_etl_expr::Fidelity;
use ekos_lakehouse_etl_rel::{Ir, NoCatalog, Op, RelNode};
use ekos_lakehouse_talend_rel::{Lowering, lower_job};
use ekos_talend::{ProjectFile, read_project};

fn node(kind: &str, name: &str, extra: &str) -> String {
    format!(
        r#"<node componentName="{kind}"><elementParameter field="TEXT" name="UNIQUE_NAME" value="{name}"/>{extra}</node>"#
    )
}

fn meta(cols: &[(&str, &str)]) -> String {
    let cols: String = cols
        .iter()
        .map(|(c, t)| format!(r#"<column name="{c}" type="{t}"/>"#))
        .collect();
    format!(r#"<metadata connector="FLOW" name="x">{cols}</metadata>"#)
}

fn strings(cols: &[&str]) -> String {
    meta(&cols.iter().map(|c| (*c, "id_String")).collect::<Vec<_>>())
}

fn param(name: &str, value: &str) -> String {
    let v = value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(r#"<elementParameter field="TEXT" name="{name}" value="{v}"/>"#)
}

fn link(label: &str, from: &str, to: &str) -> String {
    format!(
        r#"<connection connectorName="FLOW" label="{label}" metaname="{label}" source="{from}" target="{to}"/>"#
    )
}

fn lowered(body: &str, context: &str) -> Lowering {
    let xml = format!(
        r#"<talendfile:ProcessType xmlns:talendfile="platform:/resource/org.talend.model/model/TalendFile.xsd" defaultContext="Default"><context name="Default">{context}</context>{body}</talendfile:ProcessType>"#
    );
    let p = read_project(
        "",
        &[ProjectFile {
            path: "process/j_0.1.item".into(),
            text: xml,
        }],
    );
    let job = p.expand(&p.jobs[0]).job;
    lower_job(&job, &p.routines, &NoCatalog)
}

fn of<'a>(ir: &'a Ir, step: &str) -> Vec<&'a RelNode> {
    ir.nodes.iter().filter(|n| n.step == step).collect()
}

fn no_gaps(l: &Lowering) {
    for n in &l.ir.nodes {
        assert!(!n.is_gap(), "{}: {:?}", n.step, n.op);
    }
}

fn jdbc_job(url: &str, driver: &str) -> String {
    [
        node(
            "tJDBCConnection",
            "tJDBCConnection_1",
            &format!("{}{}", param("URL", url), param("DRIVER_CLASS", driver)),
        ),
        node(
            "tJDBCInput",
            "tJDBCInput_1",
            &format!(
                "{}{}{}{}{}",
                param("USE_EXISTING_CONNECTION", "true"),
                param("CONNECTION", "tJDBCConnection_1"),
                param("URL", "\"jdbc:\""),
                param("QUERY", "\"SELECT a FROM t\""),
                strings(&["a"])
            ),
        ),
        node(
            "tJDBCOutput",
            "tJDBCOutput_1",
            &format!(
                "{}{}{}{}",
                param("USE_EXISTING_CONNECTION", "true"),
                param("CONNECTION", "tJDBCConnection_1"),
                param("TABLE", "\"u\""),
                strings(&["a"])
            ),
        ),
        link("row1", "tJDBCInput_1", "tJDBCOutput_1"),
    ]
    .concat()
}

#[test]
fn a_jdbc_url_from_a_context_default_names_the_engine_and_says_so() {
    let l = lowered(
        &jdbc_job("context.dbUrl", "context.dbDriver"),
        r#"<contextParameter name="dbUrl" type="id_String" value="jdbc:postgresql://h:5432/engine?stringtype=unspecified"/>
           <contextParameter name="dbDriver" type="id_String" value="org.postgresql.Driver"/>"#,
    );
    no_gaps(&l);
    for step in ["tJDBCInput_1", "tJDBCOutput_1"] {
        let n = of(&l.ir, step)[0];
        assert_eq!(n.fidelity, Fidelity::Rewritten, "{step}");
        assert!(
            n.notes.iter().any(|t| t.contains("engine `postgresql` read from the default of `context.dbUrl`")),
            "{step}: {:?}",
            n.notes
        );
    }
    let source = of(&l.ir, "tJDBCInput_1")[0];
    let Op::Source { query } = &source.op else {
        panic!("{:?}", source.op)
    };
    let text = format!("{query:?}");
    assert!(text.contains("POSTGRESQL"), "{text}");
}

#[test]
fn a_literal_jdbc_url_is_exact_and_an_unknown_one_is_a_gap_naming_it() {
    let l = lowered(&jdbc_job("\"jdbc:mysql://h/db\"", "\"\""), "");
    no_gaps(&l);
    assert_eq!(of(&l.ir, "tJDBCInput_1")[0].fidelity, Fidelity::Exact);
    // The driver names the engine when the URL does not.
    let l = lowered(
        &jdbc_job("context.u", "\"org.postgresql.Driver\""),
        r#"<contextParameter name="u" type="id_String" value=""/>"#,
    );
    no_gaps(&l);
    let l = lowered(
        &jdbc_job(
            "\"jdbc:jstels:mdb:\" + context.f",
            "\"jstels.jdbc.mdb.MDBDriver2\"",
        ),
        r#"<contextParameter name="f" type="id_String" value="/data/x.mdb"/>"#,
    );
    let n = of(&l.ir, "tJDBCInput_1")[0];
    assert!(n.is_gap());
    assert!(
        format!("{:?}", n.op).contains("jdbc:jstels:mdb:"),
        "{:?}",
        n.op
    );
}

fn row_job(query: &str, out_link: bool) -> String {
    let mut parts = vec![node(
        "tPostgresqlRow",
        "tPostgresqlRow_1",
        &format!("{}{}", param("QUERY", query), strings(&["a"])),
    )];
    if out_link {
        parts.push(node("tLogRow", "tLogRow_1", &strings(&["a"])));
        parts.push(link("row1", "tPostgresqlRow_1", "tLogRow_1"));
    }
    parts.concat()
}

fn statements(l: &Lowering) -> Vec<(String, String)> {
    l.ir.nodes
        .iter()
        .filter_map(|n| match &n.op {
            Op::Statement { verb, target, .. } => Some((
                verb.clone(),
                target.as_ref().map(|t| t.table.clone()).unwrap_or_default(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn several_statements_are_one_node_each_in_order() {
    let l = lowered(
        &row_job(
            "\"DELETE FROM a WHERE file_id = \" + context.id + \" ; \nDELETE FROM b WHERE x = 'p;q' ; TRUNCATE c; INSERT INTO d SELECT * FROM e;\"",
            false,
        ),
        r#"<contextParameter name="id" type="id_Integer" value="7"/>"#,
    );
    no_gaps(&l);
    assert_eq!(
        statements(&l),
        [
            ("DELETE".into(), "a".into()),
            ("DELETE".into(), "b".into()),
            ("TRUNCATE".into(), "c".into()),
            ("INSERT".into(), "d".into()),
        ]
    );
    let nodes = of(&l.ir, "tPostgresqlRow_1");
    assert!(
        nodes[1]
            .notes
            .iter()
            .any(|n| n == "statement 2 of 4 of the component, run in this order")
    );
    // The `;` inside a string literal did not split the second statement.
    let Op::Statement { sql, .. } = &nodes[1].op else {
        panic!()
    };
    assert!(sql.contains("'p;q'"), "{sql}");
}

#[test]
fn maintenance_and_unread_selects_are_left_out_and_a_failing_statement_is_named() {
    let l = lowered(
        &row_job("\"SELECT 1; DELETE FROM a; ANALYZE a\"", false),
        "",
    );
    no_gaps(&l);
    assert_eq!(statements(&l), [("DELETE".into(), "a".into())]);
    let notes = &of(&l.ir, "tPostgresqlRow_1")[0].notes;
    assert_eq!(
        notes.iter().filter(|n| n.contains("is left out")).count(),
        2,
        "{notes:?}"
    );

    let l = lowered(
        &row_job("\"DELETE FROM a; CREATE TABLE z (i int)\"", false),
        "",
    );
    let n = of(&l.ir, "tPostgresqlRow_1");
    assert_eq!(n.len(), 1);
    assert!(n[0].is_gap());
    assert!(
        format!("{:?}", n[0].op).contains("statement 2 of 2: a `CREATE` statement"),
        "{:?}",
        n[0].op
    );
}
