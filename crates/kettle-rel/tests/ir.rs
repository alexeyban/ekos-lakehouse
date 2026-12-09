//! RFC 0202: whole transformations into the IR — a realistic fact flow and the graph rules.

use ekos_lakehouse_kettle::{SourceFile, read_package};
use ekos_lakehouse_kettle_expr::{Fidelity, KType};
use ekos_lakehouse_kettle_rel::{Catalog, Field, Ir, Op, SinkMode, TableRef, build};

struct Shop;

impl Catalog for Shop {
    fn columns(&self, t: &TableRef) -> Option<Vec<Field>> {
        let f = |n: &str, t| Field::new(n, t);
        match t.table.as_str() {
            "orders" => Some(vec![
                f("id", KType::Integer),
                f("customer_id", KType::Integer),
                f("ordered_at", KType::Timestamp),
                f("status", KType::String),
                f("qty", KType::Integer),
                f("price", KType::BigNumber),
            ]),
            _ => None,
        }
    }
}

const CONN: &str = "<connection><name>src</name><type>POSTGRESQL</type><database>shop</database>\
                    <attributes><attribute><code>PREFERRED_SCHEMA_NAME</code><attribute>public</attribute></attribute></attributes></connection>\
                    <connection><name>dwh</name><type>POSTGRESQL</type><database>dwh</database></connection>";

fn ktr(body: &str, hops: &[(&str, &str)]) -> String {
    let hops: String = hops
        .iter()
        .map(|(a, b)| format!("<hop><from>{a}</from><to>{b}</to><enabled>Y</enabled></hop>"))
        .collect();
    format!(
        "<transformation><info><name>t</name></info>{CONN}<order>{hops}</order>{body}</transformation>"
    )
}

fn ir_of(files: &[(&str, String)], path: &str) -> Ir {
    let files: Vec<SourceFile> = files
        .iter()
        .map(|(p, t)| SourceFile {
            path: p.to_string(),
            text: t.clone(),
        })
        .collect();
    let p = read_package(&files, &[]);
    build(&p, p.transformation(path).expect("read"), &Shop)
}

fn node<'a>(ir: &'a Ir, step: &str) -> &'a ekos_lakehouse_kettle_rel::RelNode {
    ir.nodes.iter().find(|n| n.step == step).unwrap_or_else(|| {
        panic!(
            "no node {step}: {:#?}",
            ir.nodes.iter().map(|n| &n.step).collect::<Vec<_>>()
        )
    })
}

#[test]
fn a_fact_flow_lowers_step_by_step() {
    let body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection>
        <sql>SELECT id, customer_id, ordered_at, status, qty, price FROM orders WHERE status &lt;&gt; 'void'</sql></step>
      <step><name>calc</name><type>Calculator</type>
        <calculation><field_name>amount</field_name><calc_type>MULTIPLY</calc_type><field_a>qty</field_a><field_b>price</field_b><value_type>BigNumber</value_type></calculation>
        <calculation><field_name>order_day</field_name><calc_type>REMOVE_TIME_FROM_DATE</calc_type><field_a>ordered_at</field_a><value_type>Date</value_type></calculation>
        <calculation><field_name>tmp</field_name><calc_type>CONSTANT</calc_type><field_a>1</field_a><value_type>Integer</value_type><remove>Y</remove></calculation>
      </step>
      <step><name>keep</name><type>FilterRows</type><send_true_to>sort</send_true_to><send_false_to>rejected</send_false_to>
        <compare><condition><leftvalue>amount</leftvalue><function>&gt;</function><value><type>Number</type><text>0</text></value></condition></compare></step>
      <step><name>rejected</name><type>Dummy</type></step>
      <step><name>sort</name><type>SortRows</type><fields><field><name>customer_id</name><ascending>Y</ascending><case_sensitive>Y</case_sensitive></field></fields></step>
      <step><name>per customer</name><type>GroupBy</type><group><field><name>customer_id</name></field></group>
        <fields><field><aggregate>total</aggregate><subject>amount</subject><type>SUM</type></field>
                <field><aggregate>orders</aggregate><subject>id</subject><type>COUNT_ALL</type></field></fields></step>
      <step><name>out</name><type>TableOutput</type><connection>dwh</connection><schema>marts</schema><table>customer_totals</table><truncate>Y</truncate></step>"#;
    let t = ktr(
        body,
        &[
            ("orders", "calc"),
            ("calc", "keep"),
            ("keep", "sort"),
            ("keep", "rejected"),
            ("sort", "per customer"),
            ("per customer", "out"),
        ],
    );
    let ir = ir_of(&[("t.ktr", t)], "t.ktr");
    let src = node(&ir, "orders");
    assert!(matches!(&src.op, Op::Source { .. }));
    assert_eq!(src.schema.len(), 6);
    let calc = node(&ir, "calc");
    let names: Vec<_> = calc.schema.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "id",
            "customer_id",
            "ordered_at",
            "status",
            "qty",
            "price",
            "amount",
            "order_day"
        ],
        "removed field dropped"
    );
    let Op::Project { items } = &calc.op else {
        panic!()
    };
    assert_eq!(items[6].1.sql(), "(\"qty\" * \"price\")");
    let routed: Vec<_> = ir
        .nodes
        .iter()
        .filter(|n| n.step == "keep")
        .map(|n| n.branch.clone())
        .collect();
    assert_eq!(
        routed,
        vec![Some("sort".to_string()), Some("rejected".to_string())]
    );
    let agg = node(&ir, "per customer");
    assert_eq!(agg.fidelity, Fidelity::Exact, "{:?}", agg.notes);
    assert_eq!(
        agg.schema
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        vec!["customer_id", "total", "orders"]
    );
    let out = node(&ir, "out");
    let Op::Sink { sink } = &out.op else { panic!() };
    assert_eq!(
        (
            sink.mode,
            sink.target.table.as_str(),
            sink.target.schema.as_deref()
        ),
        (SinkMode::Insert, "customer_totals", Some("marts"))
    );
    assert!(
        ir.nodes.iter().all(|n| n.fidelity != Fidelity::Gap),
        "{:#?}",
        ir.nodes.iter().filter(|n| n.is_gap()).collect::<Vec<_>>()
    );
}

#[test]
fn group_by_on_unsorted_input_is_rewritten_not_exact() {
    let body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection><sql>select * from orders</sql></step>
      <step><name>g</name><type>GroupBy</type><group><field><name>status</name></field></group>
        <fields><field><aggregate>n</aggregate><subject>id</subject><type>COUNT_ALL</type></field></fields></step>"#;
    let ir = ir_of(&[("t.ktr", ktr(body, &[("orders", "g")]))], "t.ktr");
    let g = node(&ir, "g");
    assert_eq!(g.fidelity, Fidelity::Rewritten);
    assert!(
        g.notes.iter().any(|n| n.contains("consecutive")),
        "{:?}",
        g.notes
    );
}

#[test]
fn distribution_error_hops_and_unknown_steps_become_gaps() {
    let body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection><sql>select * from orders</sql><distribute>Y</distribute></step>
      <step><name>a</name><type>Dummy</type></step>
      <step><name>b</name><type>Dummy</type></step>
      <step><name>plugin</name><type>com.acme.Magic</type></step>
      <step><name>after</name><type>Dummy</type></step>"#;
    let t = ktr(
        body,
        &[
            ("orders", "a"),
            ("orders", "b"),
            ("a", "plugin"),
            ("plugin", "after"),
        ],
    );
    let ir = ir_of(&[("t.ktr", t)], "t.ktr");
    let a = node(&ir, "a");
    assert!(
        matches!(&a.op, Op::Gap { reason } if reason.contains("round-robin")),
        "{:?}",
        a.op
    );
    let after = node(&ir, "after");
    assert!(after.is_gap(), "a gap propagates downstream");
    // An error hop: the step is rewritten and the error target is a gap.
    let body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection><sql>select * from orders</sql></step>
      <step><name>calc</name><type>Calculator</type>
        <calculation><field_name>x</field_name><calc_type>ABS</calc_type><field_a>qty</field_a><value_type>Integer</value_type></calculation></step>
      <step><name>bad</name><type>Dummy</type></step>
      <step_error_handling><error><source_step>calc</source_step><target_step>bad</target_step><is_enabled>Y</is_enabled></error></step_error_handling>"#;
    let ir = ir_of(
        &[("t.ktr", ktr(body, &[("orders", "calc"), ("calc", "bad")]))],
        "t.ktr",
    );
    assert_eq!(node(&ir, "calc").fidelity, Fidelity::Rewritten);
    assert!(node(&ir, "bad").is_gap());
}

#[test]
fn a_mapping_is_inlined_with_its_renames() {
    let child = r#"<transformation><info><name>child</name></info>
      <order><hop><from>in</from><to>calc</to><enabled>Y</enabled></hop><hop><from>calc</from><to>out</to><enabled>Y</enabled></hop></order>
      <step><name>in</name><type>MappingInput</type></step>
      <step><name>calc</name><type>Calculator</type>
        <calculation><field_name>res</field_name><calc_type>ADD</calc_type><field_a>leftValue</field_a><field_b>rightValue</field_b><value_type>Integer</value_type></calculation></step>
      <step><name>out</name><type>MappingOutput</type></step></transformation>"#;
    let parent_body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection><sql>select id, qty from orders</sql></step>
      <step><name>m</name><type>Mapping</type><specification_method>filename</specification_method>
        <filename>${Internal.Transformation.Filename.Directory}/child.ktr</filename>
        <mappings><input><mapping><main_path>Y</main_path><rename_on_output>Y</rename_on_output>
          <connector><parent>id</parent><child>leftValue</child></connector>
          <connector><parent>qty</parent><child>rightValue</child></connector></mapping></input>
          <output><mapping><connector><parent>res</parent><child>total</child></connector></mapping></output></mappings></step>"#;
    let parent = ktr(parent_body, &[("orders", "m")]);
    let ir = ir_of(
        &[
            ("etl/parent.ktr", parent),
            ("etl/child.ktr", child.to_string()),
        ],
        "etl/parent.ktr",
    );
    let m = ir.nodes.iter().rev().find(|n| n.step == "m").unwrap();
    assert_eq!(
        m.schema.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        vec!["id", "qty", "total"]
    );
    assert!(
        ir.nodes.iter().any(|n| n.step == "m/calc"),
        "child steps are prefixed"
    );
    assert!(
        ir.nodes.iter().all(|n| !n.is_gap()),
        "{:#?}",
        ir.nodes.iter().filter(|n| n.is_gap()).collect::<Vec<_>>()
    );
}

#[test]
fn switch_case_routes_and_lookups_join() {
    let body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection><sql>select * from orders</sql></step>
      <step><name>status names</name><type>DataGrid</type>
        <fields><field><name>code</name><type>String</type></field><field><name>label</name><type>String</type></field></fields>
        <data><line><item>new</item><item>New order</item></line><line><item>paid</item><item>Paid</item></line></data></step>
      <step><name>label</name><type>StreamLookup</type><from>status names</from>
        <lookup><key><name>status</name><field>code</field></key><value><name>label</name><rename>status_label</rename><default>unknown</default><type>String</type></value></lookup></step>
      <step><name>route</name><type>SwitchCase</type><fieldname>status</fieldname><case_value_type>String</case_value_type><default_target_step>other</default_target_step>
        <cases><case><value>new</value><target_step>fresh</target_step></case><case><value>paid</value><target_step>fresh</target_step></case></cases></step>
      <step><name>fresh</name><type>Dummy</type></step>
      <step><name>other</name><type>Dummy</type></step>"#;
    let t = ktr(
        body,
        &[
            ("orders", "label"),
            ("status names", "label"),
            ("label", "route"),
            ("route", "fresh"),
            ("route", "other"),
        ],
    );
    let ir = ir_of(&[("t.ktr", t)], "t.ktr");
    let l = node(&ir, "label");
    assert!(
        matches!(&l.op, Op::Lookup { keys, .. } if keys == &[("status".to_string(), "code".to_string())])
    );
    assert_eq!(l.inputs.len(), 2);
    let fresh = ir
        .nodes
        .iter()
        .find(|n| n.step == "route" && n.branch.as_deref() == Some("fresh"))
        .unwrap();
    let Op::Filter { predicate } = &fresh.op else {
        panic!()
    };
    assert!(
        predicate.sql().contains(" OR "),
        "two cases to one target are OR-ed: {}",
        predicate.sql()
    );
    assert!(!node(&ir, "other").is_gap());
}

#[test]
fn javascript_and_java_class_steps_become_projections_and_filters() {
    let body = r#"
      <step><name>orders</name><type>TableInput</type><connection>src</connection><sql>select id, status, qty, price from orders</sql></step>
      <step><name>js</name><type>ScriptValueMod</type><compatible>N</compatible>
        <jsScripts><jsScript><jsScript_type>0</jsScript_type><jsScript_name>main</jsScript_name>
          <jsScript_script>// tier and skip void
var tier = 'small';
if (qty * price > 100) { tier = 'big'; }
if (status == 'void') { trans_Status = SKIP_TRANSFORMATION; }
var code = upper(status) + '-' + id;</jsScript_script></jsScript></jsScripts>
        <fields><field><name>tier</name><rename>tier</rename><type>String</type><replace>N</replace></field>
                <field><name>code</name><rename>order_code</rename><type>String</type><replace>N</replace></field></fields></step>
      <step><name>java</name><type>UserDefinedJavaClass</type>
        <definitions><definition><class_type>TRANSFORM_CLASS</class_type><class_name>Processor</class_name><class_source>
public boolean processRow(StepMetaInterface smi, StepDataInterface sdi) throws KettleException {
  Object[] r = getRow();
  if (r == null) { setOutputDone(); return false; }
  r = createOutputRow(r, data.outputRowMeta.size());
  String tier = get(Fields.In, "tier").getString(r);
  get(Fields.Out, "priority").setValue(r, tier.equals("big") ? Long.valueOf(1) : Long.valueOf(2));
  putRow(data.outputRowMeta, r);
  return true;
}</class_source></definition></definitions>
        <fields><field><field_name>priority</field_name><field_type>Integer</field_type></field></fields></step>"#;
    let ir = ir_of(
        &[("t.ktr", ktr(body, &[("orders", "js"), ("js", "java")]))],
        "t.ktr",
    );
    let js: Vec<_> = ir.nodes.iter().filter(|n| n.step == "js").collect();
    assert_eq!(
        js.len(),
        2,
        "a Project, then the Filter for the skipped rows: {:?}",
        js.iter().map(|n| &n.op).collect::<Vec<_>>()
    );
    let Op::Filter { predicate } = &js[1].op else {
        panic!("{:?}", js[1].op)
    };
    assert_eq!(
        predicate.sql(),
        "NOT ((\"status\" IS NOT DISTINCT FROM 'void'))"
    );
    assert!(js[1].schema.iter().any(|f| f.name == "order_code"));
    let java = node(&ir, "java");
    assert!(!java.is_gap(), "{:?}", java.op);
    let Op::Project { items } = &java.op else {
        panic!()
    };
    let priority = &items.iter().find(|(n, _)| n == "priority").unwrap().1;
    assert!(priority.sql().contains("'big'"), "{}", priority.sql());
}

/// RFC 0204 amendment: a step with no input says why — no hop, or rows from an earlier
/// transformation (file inputs are sources since RFC 0279; run-time values since RFC 0285).
#[test]
fn a_step_without_input_says_what_it_is() {
    let body = r#"
      <step><name>result</name><type>RowsFromResult</type></step>
      <step><name>alone</name><type>Constant</type></step>"#;
    let ir = ir_of(&[("t.ktr", ktr(body, &[]))], "t.ktr");
    let reason = |step: &str| match &node(&ir, step).op {
        Op::Gap { reason } => reason.clone(),
        op => panic!("{step}: {op:?}"),
    };
    assert!(reason("result").starts_with("rows the job passes"));
    assert_eq!(reason("alone"), "no enabled hop leads into the step");
}

/// EKOS RFC 0285: Get variables reads dbt vars (the static value as default), System info and
/// Block until steps finish need no input, and a Table input's variable with no static value
/// is a hole the rewrite reads as a var.
#[test]
fn run_time_values_are_vars_and_plumbing_is_orchestrated() {
    let body = r#"
      <step><name>wait</name><type>BlockUntilStepsFinish</type></step>
      <step><name>vars</name><type>GetVariable</type><fields>
        <field><name>study</name><variable>${STUDY_ID}</variable><type>String</type></field>
        <field><name>n</name><variable>${N}</variable><type>Integer</type><format>#</format></field>
        <field><name>job</name><variable>${Internal.Transformation.Name}</variable><type>String</type></field>
      </fields></step>
      <step><name>info</name><type>SystemInfo</type><fields>
        <field><name>now</name><type>system date (variable)</type></field>
      </fields></step>
      <step><name>q</name><type>TableInput</type><connection>src</connection>
        <sql>SELECT id FROM t WHERE study = '${STUDY_ID}' AND n &gt; ${N}</sql>
        <variables_active>Y</variables_active></step>"#;
    let ktr_text = ktr(body, &[("wait", "vars")]).replace(
        "<info>",
        "<info><parameters><parameter><name>N</name><default_value>7</default_value></parameter></parameters>",
    );
    let ir = ir_of(&[("t.ktr", ktr_text)], "t.ktr");
    assert!(matches!(node(&ir, "wait").op, Op::Orchestration { .. }));
    assert_eq!(
        node(&ir, "wait").fidelity,
        ekos_lakehouse_kettle_expr::Fidelity::Orchestrated
    );
    let vars = node(&ir, "vars");
    assert!(
        vars.inputs.is_empty(),
        "the ordering point is not a data input"
    );
    let Op::Values { rows } = &vars.op else {
        panic!("{:?}", vars.op)
    };
    let sql: Vec<String> = rows[0].iter().map(|e| e.sql()).collect();
    assert_eq!(
        sql[0],
        "CAST({{ ekos_var('kettle__STUDY_ID', 'text', none) }} AS varchar)"
    );
    assert!(
        sql[2].contains("'t'") || sql[2].starts_with('\''),
        "{}",
        sql[2]
    );
    assert_eq!(sql[1], "{{ ekos_var('kettle__N', 'integer', '7') }}");
    assert!(matches!(node(&ir, "info").op, Op::Values { .. }));
    let Op::Source {
        query: ekos_lakehouse_kettle_rel::SourceQuery::Sql { text, vars, .. },
    } = &node(&ir, "q").op
    else {
        panic!("{:?}", node(&ir, "q").op)
    };
    // `${N}` has a static value and is folded; `${STUDY_ID}` has none and is a hole.
    assert_eq!(
        text,
        "SELECT id FROM t WHERE study = '{{${STUDY_ID}}}' AND n > 7"
    );
    assert_eq!(vars.len(), 1);
    assert_eq!(vars[0].name, "kettle__STUDY_ID");
}

fn file_source(ir: &Ir, step: &str) -> ekos_lakehouse_kettle_rel::FileSource {
    match &node(ir, step).op {
        Op::Source {
            query: ekos_lakehouse_kettle_rel::SourceQuery::File(f),
        } => f.clone(),
        op => panic!("{step}: {op:?}"),
    }
}

fn field_sql(f: &ekos_lakehouse_kettle_rel::FileSource, name: &str) -> String {
    f.fields
        .iter()
        .find(|x| x.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
        .expr
        .sql()
}

const FIELD: &str = "<currency/><group/><position>-1</position><length>-1</length><precision>-1</precision><repeat>N</repeat>";

/// RFC 0279: a delimited text file is a file source; each field converts its landed text as
/// the step does.
#[test]
fn a_text_file_input_is_a_file_source_with_kettle_conversions() {
    let body = format!(
        r#"
      <step><name>read</name><type>TextFileInput</type>
        <file><name>${{dir}}/in/Trade Type.txt</name><filemask/><type>CSV</type><compression>None</compression></file>
        <separator>|</separator><enclosure>"</enclosure><header>Y</header><nr_headerlines>1</nr_headerlines>
        <encoding>UTF-8</encoding><format>Unix</format>
        <include>Y</include><include_field>src</include_field><rownum>Y</rownum><rownum_field>n</rownum_field>
        <fields>
          <field><name>id</name><type>Integer</type><format/><decimal/><nullif/><ifnull/><trim_type>both</trim_type>{FIELD}</field>
          <field><name>day</name><type>Date</type><format>yyyy-MM-dd</format><decimal/><nullif/><ifnull/><trim_type>none</trim_type>{FIELD}</field>
          <field><name>amount</name><type>Number</type><format/><decimal>,</decimal><nullif/><ifnull/><trim_type>none</trim_type>{FIELD}</field>
          <field><name>code</name><type>String</type><format/><decimal/><nullif>-</nullif><ifnull>none</ifnull><trim_type>right</trim_type>{FIELD}</field>
        </fields></step>
      <step><name>out</name><type>TableOutput</type><connection>dwh</connection><schema>s</schema><table>t</table></step>"#
    );
    let ir = ir_of(&[("t.ktr", ktr(&body, &[("read", "out")]))], "t.ktr");
    let f = file_source(&ir, "read");
    assert_eq!(f.name, "trade_type_txt");
    assert_eq!(f.path, "${dir}/in/Trade Type.txt");
    assert_eq!(f.format, ekos_lakehouse_kettle_rel::FileFormat::Delimited);
    for (k, v) in [
        ("separator", "|"),
        ("enclosure", "\""),
        ("header_lines", "1"),
        ("encoding", "UTF-8"),
        ("line_format", "Unix"),
    ] {
        assert_eq!(
            f.options.get(k).map(String::as_str),
            Some(v),
            "{k}: {:?}",
            f.options
        );
    }
    assert!(
        field_sql(&f, "id").contains("trim(\"id\")"),
        "{}",
        field_sql(&f, "id")
    );
    assert!(
        field_sql(&f, "day").contains("parse_datetime"),
        "{}",
        field_sql(&f, "day")
    );
    assert!(field_sql(&f, "day").contains("'yyyy-MM-dd'"));
    assert!(
        field_sql(&f, "amount").contains("replace(nullif(\"amount\", ''), ',', '.')"),
        "{}",
        field_sql(&f, "amount")
    );
    let code = field_sql(&f, "code");
    assert!(
        code.contains("rtrim") && code.contains("nullif") && code.contains("coalesce"),
        "{code}"
    );
    assert_eq!(field_sql(&f, "src"), "\"ekos_file\"");
    assert_eq!(field_sql(&f, "n"), "\"ekos_line\"");
    let read = node(&ir, "read");
    assert_eq!(read.fidelity, Fidelity::Exact, "{:?}", read.notes);
    let names: Vec<_> = read
        .schema
        .iter()
        .map(|x| (x.name.as_str(), x.ty))
        .collect();
    assert_eq!(
        names,
        vec![
            ("id", KType::Integer),
            ("day", KType::Date),
            ("amount", KType::Number),
            ("code", KType::String),
            ("src", KType::String),
            ("n", KType::Integer)
        ]
    );
    assert!(!node(&ir, "out").is_gap(), "the output reads the file");
}

/// RFC 0279: the other formats Kettle reads into rows.
#[test]
fn csv_excel_json_xml_and_file_names_are_file_sources() {
    use ekos_lakehouse_kettle_rel::FileFormat::*;
    let f = |name: &str, ty: &str| {
        format!(
            "<field><name>{name}</name><type>{ty}</type><format/><decimal/><trim_type>none</trim_type>{FIELD}</field>"
        )
    };
    let body = format!(
        r#"
      <step><name>csv</name><type>CsvInput</type><filename>/data/a.csv</filename><separator>;</separator><enclosure>"</enclosure><header>Y</header><encoding/><fields>{}</fields></step>
      <step><name>xls</name><type>ExcelInput</type><header>Y</header><file><name>/data/b.xlsx</name><filemask/></file><sheets><sheet><name>S1</name><startrow>2</startrow><startcol>0</startcol></sheet></sheets><fields>{}</fields></step>
      <step><name>json</name><type>JsonInput</type><IsInFields>N</IsInFields><file><name>/data/c.json</name><filemask/></file><fields><field><name>k</name><path>$.items[*].k</path><type>String</type><format/><trim_type>none</trim_type>{FIELD}</field></fields></step>
      <step><name>xml</name><type>getXMLData</type><IsInFields>N</IsInFields><loopxpath>/r/row</loopxpath><file><name>/data/d.xml</name><filemask/></file><fields><field><name>v</name><xpath>@v</xpath><type>Integer</type><format/><trim_type>none</trim_type>{FIELD}</field></fields></step>
      <step><name>names</name><type>GetFileNames</type><filefield>N</filefield><file><name>/data/in</name><filemask>.*\.csv</filemask></file></step>"#,
        f("a", "String"),
        f("b", "Integer"),
    );
    let ir = ir_of(&[("t.ktr", ktr(&body, &[]))], "t.ktr");
    let csv = file_source(&ir, "csv");
    assert_eq!((csv.format, csv.name.as_str()), (Delimited, "a_csv"));
    assert_eq!(csv.options.get("separator").map(String::as_str), Some(";"));
    let xls = file_source(&ir, "xls");
    assert_eq!(
        (xls.format, xls.options.get("sheet").map(String::as_str)),
        (Excel, Some("S1"))
    );
    assert_eq!(xls.options.get("start_row").map(String::as_str), Some("2"));
    let json = file_source(&ir, "json");
    assert_eq!(
        (json.format, json.fields[0].source.as_str()),
        (Json, "$.items[*].k")
    );
    let xml = file_source(&ir, "xml");
    assert_eq!((xml.format, xml.fields[0].source.as_str()), (Xml, "@v"));
    assert_eq!(
        xml.options.get("loop_path").map(String::as_str),
        Some("/r/row")
    );
    let names = file_source(&ir, "names");
    assert_eq!(names.format, FileNames);
    assert_eq!(names.path, "/data/in/.*\\.csv");
    assert!(names.fields.iter().any(|f| f.name == "filename"));
    assert!(names.fields.iter().any(|f| f.name == "short_filename"));
}

/// RFC 0279 §3: what a file step cannot be, each with its own reason.
#[test]
fn file_steps_that_are_not_sources_say_why() {
    let body = format!(
        r#"
      <step><name>by_field</name><type>TextFileInput</type><accept_filenames>Y</accept_filenames><accept_field>path</accept_field><file><name/></file><fields/></step>
      <step><name>no_value</name><type>CsvInput</type><filename>${{NOWHERE}}</filename><fields/></step>
      <step><name>skips</name><type>TextFileInput</type><error_ignored>Y</error_ignored><file><name>/a.txt</name><filemask/></file><fields/></step>
      <step><name>stax</name><type>XMLInputStream</type></step>
      <step><name>repeat</name><type>TextFileInput</type><file><name>/r.txt</name><filemask/></file><fields><field><name>x</name><type>String</type><format/><decimal/><trim_type>none</trim_type><currency/><group/><position>-1</position><length>-1</length><precision>-1</precision><repeat>Y</repeat></field></fields></step>
      <step><name>money</name><type>CsvInput</type><filename>/m.csv</filename><fields><field><name>p</name><type>Number</type><format>¤#,##0.00</format><decimal/><trim_type>none</trim_type>{FIELD}</field></fields></step>"#
    );
    let ir = ir_of(&[("t.ktr", ktr(&body, &[]))], "t.ktr");
    let reason = |step: &str| match &node(&ir, step).op {
        Op::Gap { reason } => reason.clone(),
        op => panic!("{step}: {op:?}"),
    };
    assert!(
        reason("by_field").contains("read from field `path` at run time"),
        "{}",
        reason("by_field")
    );
    assert!(
        reason("no_value").contains("has no value at design time"),
        "{}",
        reason("no_value")
    );
    assert!(
        reason("skips").contains("drops rows that fail to convert"),
        "{}",
        reason("skips")
    );
    assert_eq!(
        reason("stax"),
        "XML input stream (StAX) is not translated (RFC 0279 scope)"
    );
    assert!(reason("repeat").contains("repeat"), "{}", reason("repeat"));
    assert!(reason("money").contains("¤"), "{}", reason("money"));
}

/// EKOS RFC 0286: Split field to rows is an unnest of `split` (PDI's `Pattern.split(v, -1)`), the
/// piece and the row number appended, an empty piece null.
#[test]
fn split_field_to_rows_unnests_the_pieces() {
    let body = r#"
      <step><name>grid</name><type>DataGrid</type>
        <fields><field><name>id</name><type>Integer</type></field>
                <field><name>tags</name><type>String</type></field></fields>
        <data><line><item>1</item><item>a;b;</item></line></data></step>
      <step><name>split</name><type>SplitFieldToRows3</type>
        <splitfield>tags</splitfield><delimiter>;</delimiter><newfield>tag</newfield>
        <rownum>Y</rownum><rownum_field>n</rownum_field><resetrownumber>Y</resetrownumber></step>"#;
    let ir = ir_of(&[("t.ktr", ktr(body, &[("grid", "split")]))], "t.ktr");
    let nodes: Vec<_> = ir.nodes.iter().filter(|n| n.step == "split").collect();
    let Op::Unnest {
        source: ekos_lakehouse_kettle_rel::UnnestSource::Array(array),
        fields,
        ordinal,
        keep_empty,
    } = &nodes[0].op
    else {
        panic!("{:?}", nodes[0].op)
    };
    assert_eq!(
        array.sql(),
        "split(coalesce(CAST(\"tags\" AS varchar), ''), ';')"
    );
    assert_eq!(fields, &vec!["tag".to_string()]);
    assert_eq!(ordinal.as_deref(), Some("n"));
    assert!(!keep_empty);
    let names: Vec<&str> = nodes[1].schema.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["id", "tags", "tag", "n"]);
    assert!(!nodes[1].is_gap());

    // A row number running on across rows depends on their order: refused.
    let body = body.replace("<resetrownumber>Y", "<resetrownumber>N");
    let ir = ir_of(&[("t.ktr", ktr(&body, &[("grid", "split")]))], "t.ktr");
    assert!(node(&ir, "split").is_gap());
}

/// EKOS RFC 0286: Field splitter, Row normaliser and Row denormaliser.
#[test]
fn field_splitter_normaliser_and_denormaliser_lower() {
    let grid = r#"<step><name>grid</name><type>DataGrid</type>
        <fields><field><name>full</name><type>String</type></field>
                <field><name>q1</name><type>Integer</type></field>
                <field><name>q2</name><type>Integer</type></field></fields>
        <data><line><item>a,b</item><item>1</item><item>2</item></line></data></step>"#;
    let body = format!(
        r#"{grid}
      <step><name>split</name><type>FieldSplitter</type><splitfield>full</splitfield>
        <delimiter>,</delimiter><enclosure/><fields>
          <field><name>first</name><id/><type>String</type><trimtype>both</trimtype></field>
          <field><name>last</name><id/><type>String</type><trimtype>none</trimtype></field></fields></step>
      <step><name>norm</name><type>Normaliser</type><typefield>quarter</typefield><fields>
          <field><name>q1</name><value>1</value><norm>revenue</norm></field>
          <field><name>q2</name><value>2</value><norm>revenue</norm></field></fields></step>
      <step><name>denorm</name><type>Denormaliser</type><key_field>quarter</key_field>
        <group><field><name>first</name></field><field><name>last</name></field></group><fields>
          <field><field_name>revenue</field_name><key_value>1</key_value><target_name>r1</target_name>
            <target_type>Integer</target_type><target_aggregation_type>SUM</target_aggregation_type></field>
          <field><field_name>revenue</field_name><key_value>2</key_value><target_name>r2</target_name>
            <target_type>Integer</target_type><target_aggregation_type>-</target_aggregation_type></field>
        </fields></step>"#
    );
    let ir = ir_of(
        &[(
            "t.ktr",
            ktr(
                &body,
                &[("grid", "split"), ("split", "norm"), ("norm", "denorm")],
            ),
        )],
        "t.ktr",
    );
    let split = node(&ir, "split");
    assert!(!split.is_gap(), "{:?}", split.op);
    let names = |n: &ekos_lakehouse_kettle_rel::RelNode| {
        n.schema.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(split), ["first", "last", "q1", "q2"]);
    let Op::Project { items } = &split.op else {
        panic!()
    };
    assert!(
        items[0]
            .1
            .sql()
            .contains("element_at(split(CAST(\"full\" AS varchar), ','), 1)"),
        "{}",
        items[0].1.sql()
    );

    let norm: Vec<_> = ir.nodes.iter().filter(|n| n.step == "norm").collect();
    let Op::Unnest {
        source: ekos_lakehouse_kettle_rel::UnnestSource::Rows(rows),
        fields,
        ..
    } = &norm[0].op
    else {
        panic!("{:?}", norm[0].op)
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(fields, &vec!["quarter".to_string(), "revenue".to_string()]);
    assert_eq!(names(norm[1]), ["first", "last", "quarter", "revenue"]);

    let denorm = ir.nodes.iter().rfind(|n| n.step == "denorm").unwrap();
    assert!(!denorm.is_gap(), "{:?}", denorm.op);
    assert_eq!(names(denorm), ["first", "last", "r1", "r2"]);
    assert!(denorm.notes.iter().any(|n| n.contains("sorted on it")));
}

/// EKOS RFC 0286: Data validator keeps the rows every rule accepts; Generate random value marks
/// its columns.
#[test]
fn validator_and_random_values_lower() {
    let body = r#"
      <step><name>grid</name><type>DataGrid</type>
        <fields><field><name>a</name><type>String</type></field></fields>
        <data><line><item>AB</item></line></data></step>
      <step><name>check</name><type>Validator</type>
        <validator_field><name>a</name><max_length>3</max_length><null_allowed>N</null_allowed>
          <regular_expression>[A-Z]+</regular_expression>
          <allowed_value><value>AB</value><value>C</value></allowed_value></validator_field></step>
      <step><name>rnd</name><type>RandomValue</type><fields>
        <field><name>r</name><type>random number</type></field>
        <field><name>u</name><type>random uuid</type></field></fields></step>"#;
    let ir = ir_of(
        &[("t.ktr", ktr(body, &[("grid", "check"), ("check", "rnd")]))],
        "t.ktr",
    );
    let check = node(&ir, "check");
    let Op::Filter { predicate } = &check.op else {
        panic!("{:?}", check.op)
    };
    let sql = predicate.sql();
    for part in [
        "(length(\"a\") <= 3)",
        "regexp_like(\"a\", '^(?:[A-Z]+)$')",
        "IN ('AB', 'C')",
        "WHEN (\"a\" IS NULL) THEN FALSE",
    ] {
        assert!(sql.contains(part), "{part}: {sql}");
    }
    let rnd = node(&ir, "rnd");
    assert!(
        rnd.notes
            .iter()
            .any(|n| n.starts_with(ekos_lakehouse_kettle_rel::RANDOM_NOTE))
    );
    assert_eq!(
        rnd.schema
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        ["a", "r", "u"]
    );
}
