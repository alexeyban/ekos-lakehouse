//! EKOS RFC 0288 Part B: the tables a Kettle package needs in a sandbox it creates, read from the
//! steps themselves where the IR has no word for them:
//! - a Table output that lists no fields writes the fields it receives: the stream at its input,
//!   followed back through the steps that name fields (a Table input's select list, a Select
//!   values step's list);
//! - a `SELECT *` Table input reads a table whose columns the steps after it name (a Select values
//!   list, a sort key) — at least those must exist.
//!
//! Only steps that name fields are followed; a stream that passes through an unknown step stays
//! unknown and its table is left out, said with why.

use ekos_lakehouse_etl_expr::KType;
use ekos_lakehouse_kettle::{Package, Transformation};
use std::collections::{BTreeMap, BTreeSet};

/// A table the steps describe: its connection, columns, and how they were found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepTable {
    pub connection: String,
    /// Column and its type where the step says it (a dimension's key, version and dates).
    pub columns: Vec<(String, KType)>,
    pub from: String,
    /// A step of the package writes it (a Table output, a Dimension update).
    pub written: bool,
    /// Columns a dimension step gives a role: its technical key, version and validity dates.
    pub roles: BTreeMap<String, crate::sql_fixture::Fixed>,
}

/// Steps that pass their input through unchanged in its field names (rows filtered, sorted,
/// copied); a stream is followed back across them.
const PASS_THROUGH: [&str; 8] = [
    "SortRows",
    "FilterRows",
    "Dummy",
    "Unique",
    "UniqueRowsByHashSet",
    "BlockingStep",
    "DetectEmptyStream",
    "IfNull",
];

fn step<'a>(t: &'a Transformation, name: &str) -> Option<&'a ekos_lakehouse_kettle::Step> {
    t.steps.iter().find(|s| s.name == name)
}

fn upstream<'a>(t: &'a Transformation, name: &str) -> Option<&'a str> {
    t.hops
        .iter()
        .find(|h| h.to == name && h.enabled && !h.error)
        .map(|h| h.from.as_str())
}

fn downstream<'a>(t: &'a Transformation, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    t.hops
        .iter()
        .filter(move |h| h.from == name && h.enabled && !h.error)
        .map(|h| h.to.as_str())
}

/// A select list's output names; None when it has `*` or an unnamed expression.
pub fn select_names(sql: &str) -> Option<Vec<String>> {
    use sqlparser::ast::{Expr, SelectItem, SetExpr, Statement};
    let stmts =
        sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::MySqlDialect {}, sql).ok()?;
    let Some(Statement::Query(q)) = stmts.first() else {
        return None;
    };
    let SetExpr::Select(sel) = q.body.as_ref() else {
        return None;
    };
    sel.projection
        .iter()
        .map(|item| match item {
            SelectItem::ExprWithAlias { alias, .. } => Some(alias.value.clone()),
            SelectItem::UnnamedExpr(Expr::Identifier(i)) => Some(i.value.clone()),
            SelectItem::UnnamedExpr(Expr::CompoundIdentifier(p)) => {
                p.last().map(|i| i.value.clone())
            }
            _ => None,
        })
        .collect()
}

/// The single table a `SELECT * FROM t` reads, when that is the whole query (filters allowed).
pub fn star_table(sql: &str) -> Option<String> {
    use sqlparser::ast::{SelectItem, SetExpr, Statement, TableFactor};
    let stmts =
        sqlparser::parser::Parser::parse_sql(&sqlparser::dialect::MySqlDialect {}, sql).ok()?;
    let Some(Statement::Query(q)) = stmts.first() else {
        return None;
    };
    let SetExpr::Select(sel) = q.body.as_ref() else {
        return None;
    };
    if !matches!(sel.projection.as_slice(), [SelectItem::Wildcard(_)])
        || sel.from.len() != 1
        || !sel.from[0].joins.is_empty()
    {
        return None;
    }
    match &sel.from[0].relation {
        TableFactor::Table { name, .. } => name.0.last().map(|i| i.value.to_lowercase()),
        _ => None,
    }
}

/// The field names a stream carries out of `name`, followed back; None when unknown.
fn fields_out(t: &Transformation, name: &str, depth: usize) -> Option<Vec<String>> {
    if depth > 50 {
        return None;
    }
    let s = step(t, name)?;
    match s.type_id.as_str() {
        "TableInput" => select_names(s.xml.raw_at("sql")?),
        "SelectValues" => {
            let listed: Vec<String> = s
                .xml
                .at("fields")
                .into_iter()
                .flat_map(|f| f.children_named("field"))
                .filter_map(|f| {
                    f.text_at("rename")
                        .or_else(|| f.text_at("name"))
                        .map(str::to_string)
                })
                .collect();
            if !listed.is_empty() && !s.xml.flag_at("fields/select_unspecified", false) {
                return Some(listed);
            }
            let mut up = fields_out(t, upstream(t, name)?, depth + 1)?;
            let removed: BTreeSet<String> = s
                .xml
                .at("fields")
                .into_iter()
                .flat_map(|f| f.children_named("remove"))
                .filter_map(|r| r.text_at("name").map(str::to_string))
                .collect();
            up.retain(|f| !removed.contains(f));
            Some(up)
        }
        // A lookup adds the values it returns (renamed when asked).
        "DBLookup" => {
            let mut up = fields_out(t, upstream(t, name)?, depth + 1)?;
            for v in s
                .xml
                .at("lookup")
                .into_iter()
                .flat_map(|l| l.children_named("value"))
            {
                if let Some(n) = v.text_at("rename").or_else(|| v.text_at("name")) {
                    up.push(n.to_string());
                }
            }
            Some(up)
        }
        // A dimension lookup adds its technical key.
        "DimensionLookup" => {
            let mut up = fields_out(t, upstream(t, name)?, depth + 1)?;
            if let Some(r) = s.xml.at("fields/return")
                && let Some(n) = r.text_at("rename").or_else(|| r.text_at("name"))
            {
                up.push(n.to_string());
            }
            Some(up)
        }
        t_id if PASS_THROUGH.contains(&t_id) => fields_out(t, upstream(t, name)?, depth + 1),
        _ => None,
    }
}

/// The fields steps after `name` read by name before any step renames them: Select values lists
/// (their source names), sort keys, filter operands.
fn fields_named_after(t: &Transformation, name: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut todo: Vec<&str> = downstream(t, name).collect();
    let mut seen = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        let Some(s) = step(t, n) else { continue };
        match s.type_id.as_str() {
            "SelectValues" => {
                for f in s
                    .xml
                    .at("fields")
                    .into_iter()
                    .flat_map(|f| f.children.iter())
                {
                    if let Some(v) = f.text_at("name") {
                        out.insert(v.to_string());
                    }
                }
            }
            "SortRows" | "Unique" | "UniqueRowsByHashSet" => {
                for f in s
                    .xml
                    .at("fields")
                    .into_iter()
                    .flat_map(|f| f.children_named("field"))
                {
                    if let Some(v) = f.text_at("name") {
                        out.insert(v.to_string());
                    }
                }
                todo.extend(downstream(t, n));
            }
            "FilterRows" | "Dummy" | "BlockingStep" => todo.extend(downstream(t, n)),
            _ => {}
        }
    }
    out
}

/// Every table the steps describe, lower case → its description; where two steps describe one
/// table, their columns are merged.
pub fn tables(pk: &Package) -> BTreeMap<String, StepTable> {
    let mut out: BTreeMap<String, StepTable> = BTreeMap::new();
    fn add(
        out: &mut BTreeMap<String, StepTable>,
        table: String,
        conn: &str,
        cols: Vec<(String, KType)>,
        from: String,
        written: bool,
    ) {
        let e = out.entry(table).or_insert_with(|| StepTable {
            connection: conn.to_string(),
            columns: Vec::new(),
            from,
            written,
            roles: BTreeMap::new(),
        });
        e.written |= written;
        for (c, ty) in cols {
            match e
                .columns
                .iter_mut()
                .find(|(x, _)| x.eq_ignore_ascii_case(&c))
            {
                Some(slot) if slot.1 == KType::String => slot.1 = ty,
                Some(_) => {}
                None => e.columns.push((c, ty)),
            }
        }
    }
    let text = |cols: Vec<String>| {
        cols.into_iter()
            .map(|c| (c, KType::String))
            .collect::<Vec<_>>()
    };
    for t in &pk.transformations {
        for s in &t.steps {
            let x = &s.xml;
            let conn = x
                .text_at("connection")
                .or_else(|| x.text_at("lookup/connection"));
            let Some(conn) = conn else { continue };
            match s.type_id.as_str() {
                "TableOutput" if !x.flag_at("specify_fields", false) => {
                    let Some(table) = x.text_at("table") else {
                        continue;
                    };
                    if let Some(cols) = upstream(t, &s.name).and_then(|u| fields_out(t, u, 0)) {
                        add(
                            &mut out,
                            table.to_lowercase(),
                            conn,
                            text(cols),
                            format!(
                                "{}: Table output `{}` writes the fields it receives",
                                t.path, s.name
                            ),
                            true,
                        );
                    }
                }
                "TableInput" => {
                    let Some(sql) = x.raw_at("sql") else { continue };
                    if let Some(table) = star_table(sql) {
                        let cols: Vec<String> =
                            fields_named_after(t, &s.name).into_iter().collect();
                        if !cols.is_empty() {
                            add(
                                &mut out,
                                table,
                                conn,
                                text(cols),
                                format!(
                                    "{}: `SELECT *` in `{}`, columns the steps after it name",
                                    t.path, s.name
                                ),
                                false,
                            );
                        }
                    }
                }
                // Kettle's type-2 dimension: technical key, version, validity dates, natural
                // keys and attributes; `update = Y` maintains the table.
                "DimensionLookup" => {
                    let Some(table) = x.text_at("table") else {
                        continue;
                    };
                    let mut cols: Vec<(String, KType)> = Vec::new();
                    if let Some(r) = x.at("fields/return") {
                        if let Some(n) = r.text_at("name") {
                            cols.push((n.to_string(), KType::Integer));
                        }
                        cols.push((
                            r.text_at("version").unwrap_or("version").to_string(),
                            KType::Integer,
                        ));
                    }
                    if let Some(d) = x.at("fields/date") {
                        cols.push((
                            d.text_at("from").unwrap_or("date_from").to_string(),
                            KType::Timestamp,
                        ));
                        cols.push((
                            d.text_at("to").unwrap_or("date_to").to_string(),
                            KType::Timestamp,
                        ));
                    }
                    for f in x.at("fields").into_iter().flat_map(|f| f.children.iter()) {
                        if matches!(f.name.as_str(), "key" | "field")
                            && let Some(l) = f.text_at("lookup").or_else(|| f.text_at("name"))
                        {
                            cols.push((l.to_string(), KType::String));
                        }
                    }
                    let writes = x.flag_at("update", false);
                    let table = table.to_lowercase();
                    add(
                        &mut out,
                        table.clone(),
                        conn,
                        cols.clone(),
                        format!("{}: Dimension lookup/update `{}`", t.path, s.name),
                        writes,
                    );
                    // Read by a lookup only: rows a lookup finds, valid over Kettle's own default
                    // range (min_year .. max_year), version 1.
                    use crate::sql_fixture::Fixed;
                    let e = out.get_mut(&table).expect("added");
                    if let Some(r) = x.at("fields/return") {
                        if let Some(n) = r.text_at("name") {
                            e.roles.insert(n.to_lowercase(), Fixed::RowNumber);
                        }
                        e.roles.insert(
                            r.text_at("version").unwrap_or("version").to_lowercase(),
                            Fixed::Value("1".into(), "a dimension's version: 1".into()),
                        );
                    }
                    if let Some(d) = x.at("fields/date") {
                        let min = x.text_at("min_year").unwrap_or("1900");
                        let max = x.text_at("max_year").unwrap_or("2199");
                        e.roles.insert(
                            d.text_at("from").unwrap_or("date_from").to_lowercase(),
                            Fixed::Value(
                                format!("{min}-01-01 00:00:00"),
                                "a dimension row's start: the step's minimum year".into(),
                            ),
                        );
                        e.roles.insert(
                            d.text_at("to").unwrap_or("date_to").to_lowercase(),
                            Fixed::Value(
                                format!("{max}-12-31 23:59:59"),
                                "a dimension row's end: the step's maximum year".into(),
                            ),
                        );
                    }
                }
                // A lookup reads its table's key and value columns.
                "DBLookup" => {
                    let Some(table) = x.text_at("lookup/table") else {
                        continue;
                    };
                    let mut cols = Vec::new();
                    for k in x
                        .at("lookup")
                        .into_iter()
                        .flat_map(|l| l.children_named("key"))
                    {
                        if let Some(f) = k.text_at("field") {
                            cols.push(f.to_string());
                        }
                        if let Some(f) = k
                            .text_at("name2")
                            .filter(|_| k.text_at("condition") == Some("BETWEEN"))
                        {
                            cols.push(f.to_string());
                        }
                    }
                    for v in x
                        .at("lookup")
                        .into_iter()
                        .flat_map(|l| l.children_named("value"))
                    {
                        if let Some(n) = v.text_at("name") {
                            cols.push(n.to_string());
                        }
                    }
                    add(
                        &mut out,
                        table.to_lowercase(),
                        conn,
                        text(cols),
                        format!("{}: Database lookup `{}`", t.path, s.name),
                        false,
                    );
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_lists_and_star_tables() {
        assert_eq!(
            select_names("select a.id id_x, name, b.c from t a join u b on a.k = b.k"),
            Some(vec!["id_x".into(), "name".into(), "c".into()])
        );
        assert_eq!(select_names("select * from t"), None);
        assert_eq!(select_names("select count(*) from t"), None);
        assert_eq!(
            star_table("SELECT * FROM phases WHERE year > 2017"),
            Some("phases".into())
        );
        assert_eq!(star_table("select * from a join b on a.x = b.x"), None);
    }

    fn ktr(xml: &str) -> Package {
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("t.ktr"), xml).expect("write");
        crate::pentaho_cmd::read_dir(dir.path(), &Default::default())
    }

    #[test]
    fn a_table_output_without_fields_writes_what_select_values_sends() {
        let pk = ktr(r#"<transformation><info><name>t</name></info>
<order><hop><from>in</from><to>sort</to><enabled>Y</enabled></hop><hop><from>sort</from><to>sel</to><enabled>Y</enabled></hop><hop><from>sel</from><to>out</to><enabled>Y</enabled></hop></order>
<step><name>in</name><type>TableInput</type><connection>ORI</connection><sql>select * from phases</sql></step>
<step><name>sort</name><type>SortRows</type><fields><field><name>year</name></field></fields></step>
<step><name>sel</name><type>SelectValues</type><fields><field><name>id</name><rename>id_phase</rename></field><field><name>name</name></field></fields></step>
<step><name>out</name><type>TableOutput</type><connection>DES</connection><table>stg_phases</table><specify_fields>N</specify_fields></step>
</transformation>"#);
        let t = tables(&pk);
        let names = |v: &[(String, KType)]| v.iter().map(|(c, _)| c.clone()).collect::<Vec<_>>();
        assert_eq!(names(&t["stg_phases"].columns), ["id_phase", "name"]);
        assert!(t["stg_phases"].written && !t["phases"].written);
        assert_eq!(t["stg_phases"].connection, "DES");
        let mut src = names(&t["phases"].columns);
        src.sort();
        assert_eq!(src, ["id", "name", "year"]);
        assert_eq!(t["phases"].connection, "ORI");
    }
}
