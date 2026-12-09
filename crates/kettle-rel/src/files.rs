//! File inputs as lakehouse sources (EKOS RFC 0279).
//!
//! A step that reads a file becomes a [`SourceQuery::File`]: the file as landed in the lakehouse,
//! one text column per declared field plus `ekos_file` / `ekos_line`, and per field the expression
//! that does what Kettle does to the text — trim, null-if, empty to null, if-null, conversion with
//! the field's format. The landing itself is not ours to do; its spec travels with the source.

use crate::build::Lowering;
use crate::model::{FileField, FileFormat, FileSource, LANDED_FILE, LANDED_LINE, Op, SourceQuery};
use crate::steps::convert;
use ekos_lakehouse_kettle::Step;
use ekos_lakehouse_kettle::variables::Scope;
use ekos_lakehouse_kettle::xml::Node;
use ekos_lakehouse_kettle_expr::{BinOp, Expr, Fidelity, Func, Gap, KType};
use std::collections::BTreeMap;

use ekos_lakehouse_etl_rel::Field;

/// The file steps this module lowers.
pub(crate) const FILE_INPUTS: &[&str] = &[
    "TextFileInput",
    "CsvInput",
    "ExcelInput",
    "JsonInput",
    "getXMLData",
    "GetFileNames",
];

/// File steps that stay out of RFC 0279, each refused by name.
pub(crate) const OUT_OF_SCOPE: &[&str] =
    &["XMLInputStream", "LoadFileInput", "YamlInput", "HL7Input"];

/// How a file input whose name has no design-time value is refused (the D3 rule of RFC 0268).
pub const NO_FILE_NAME: &str = "the file name ";

/// A dbt-safe slug (the rule `etl-dbt::slug` follows).
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() { "x".into() } else { out }
}

fn has_variable(s: &str) -> bool {
    s.contains("${") || s.contains("%%")
}

/// Lowers a file input step (`step.type_id` in [`FILE_INPUTS`]).
pub(crate) fn lower(step: &Step, scope: &Scope) -> Result<Lowering, Gap> {
    let x = &step.xml;
    let ty = step.type_id.as_str();
    if let Some(field) = name_from_field(ty, x) {
        return Err(Gap::new(format!(
            "the file name is read from field `{field}` at run time (RFC 0285)"
        )));
    }
    if x.flag_at("error_ignored", false) {
        return Err(Gap::new(
            "Kettle drops rows that fail to convert (error handling is on); the model would keep them",
        ));
    }
    let (dir_or_file, mask) = file_entry(ty, x)?;
    let resolved = scope.resolve(&dir_or_file).text;
    let path = match &mask {
        Some(m) => format!("{}/{m}", resolved.trim_end_matches(['/', '\\'])),
        None => resolved.clone(),
    };
    let base = match &mask {
        Some(m) => m.clone(),
        None => resolved
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_string(),
    };
    if base.trim().is_empty() || has_variable(&base) {
        return Err(Gap::new(format!(
            "{NO_FILE_NAME}`{dir_or_file}` has no value at design time"
        )));
    }
    let (format, mut options) = spec(ty, x);
    let name = if format == FileFormat::FileNames {
        let dir = resolved.trim_end_matches(['/', '\\']);
        format!(
            "{}__file_names",
            slug(dir.rsplit(['/', '\\']).next().unwrap_or(dir))
        )
    } else {
        slug(&base)
    };
    if let Some(m) = &mask {
        options.insert("mask".into(), m.clone());
    }
    let mut fields = Vec::new();
    let mut schema = Vec::new();
    let mut fidelity = Fidelity::Exact;
    let mut notes = Vec::new();
    if format == FileFormat::FileNames {
        for (n, t) in FILE_NAME_FIELDS {
            let (expr, ty) = file_name_field(n, t);
            fields.push(FileField {
                name: n.to_string(),
                source: String::new(),
                expr,
            });
            schema.push(Field::new(n, ty));
        }
    } else {
        let fixed = options.get("file_type").map(String::as_str) == Some("Fixed");
        for f in x
            .at("fields")
            .map(|f| f.children_named("field").collect::<Vec<_>>())
            .unwrap_or_default()
        {
            let fname = f.text_at("name").unwrap_or_default().to_string();
            if fname.is_empty() {
                continue;
            }
            let t = KType::parse(f.text_at("type").unwrap_or_default());
            let l = field_expr(&fname, t, f)?;
            fidelity = fidelity.max(l.fidelity);
            notes.extend(l.notes.into_iter().map(|n| format!("`{fname}`: {n}")));
            let source = match format {
                FileFormat::Json => f.text_at("path").unwrap_or_default().to_string(),
                FileFormat::Xml => f.text_at("xpath").unwrap_or_default().to_string(),
                _ if fixed => format!(
                    "{}:{}",
                    f.text_at("position").unwrap_or("-1"),
                    f.text_at("length").unwrap_or("-1")
                ),
                _ => String::new(),
            };
            fields.push(FileField {
                name: fname.clone(),
                source,
                expr: l.expr,
            });
            schema.push(Field::new(&fname, t));
        }
    }
    // The file-name and row-number fields Kettle adds: the landing's own columns.
    for (on, field, landed, t) in extra_fields(ty, x) {
        if on && !field.is_empty() {
            fields.push(FileField {
                name: field.clone(),
                source: String::new(),
                expr: Expr::col(landed),
            });
            schema.push(Field::new(&field, t));
        }
    }
    Ok(Lowering::Node(
        Op::Source {
            query: SourceQuery::File(FileSource {
                name,
                path,
                format,
                options,
                fields,
            }),
        },
        Vec::new(),
        schema,
        fidelity,
        notes,
    ))
}

/// The field a step takes its file names from, when it does (no static file to land).
fn name_from_field(ty: &str, x: &Node) -> Option<String> {
    let field = |tag: &str| x.text_at(tag).unwrap_or("?").to_string();
    match ty {
        "TextFileInput" | "ExcelInput" if x.flag_at("accept_filenames", false) => {
            Some(field("accept_field"))
        }
        "JsonInput" if x.flag_at("IsInFields", false) => Some(field("valueField")),
        "getXMLData" if x.flag_at("IsInFields", false) => Some(field("XmlField")),
        "GetFileNames" if x.flag_at("filefield", false) => Some(field("dynamic_filename_field")),
        _ => None,
    }
}

/// The step's one file (or directory) and its mask.
fn file_entry(ty: &str, x: &Node) -> Result<(String, Option<String>), Gap> {
    if ty == "CsvInput" {
        return Ok((x.text_at("filename").unwrap_or_default().to_string(), None));
    }
    let entries: Vec<(String, Option<String>)> = x
        .children_named("file")
        .map(|f| {
            (
                f.text_at("name").unwrap_or_default().to_string(),
                f.text_at("filemask")
                    .filter(|m| !m.trim().is_empty())
                    .map(str::to_string),
            )
        })
        .collect();
    match entries.as_slice() {
        [] => Ok((String::new(), None)),
        [one] => Ok(one.clone()),
        many => Err(Gap::new(format!(
            "the step reads {} file entries; one landed table per entry is not translated yet",
            many.len()
        ))),
    }
}

/// The landing spec: the format and what the step says about the layout.
fn spec(ty: &str, x: &Node) -> (FileFormat, BTreeMap<String, String>) {
    let mut o = BTreeMap::new();
    let mut put = |k: &str, v: Option<&str>| {
        if let Some(v) = v.filter(|v| !v.is_empty() && *v != "None") {
            o.insert(k.to_string(), v.to_string());
        }
    };
    let header = |default: &str| -> String {
        if x.flag_at("header", false) {
            x.text_at("nr_headerlines").unwrap_or(default).to_string()
        } else {
            "0".into()
        }
    };
    match ty {
        "TextFileInput" => {
            let file_type = x
                .at("file")
                .and_then(|f| f.text_at("type"))
                .or_else(|| x.text_at("file_type"))
                .unwrap_or("CSV");
            put("file_type", Some(file_type));
            put("separator", x.raw_at("separator"));
            put("enclosure", x.raw_at("enclosure"));
            put("escape", x.raw_at("escapechar"));
            put("header_lines", Some(&header("1")));
            if x.flag_at("footer", false) {
                put("footer_lines", x.text_at("nr_footerlines"));
            }
            put("encoding", x.text_at("encoding"));
            put("line_format", x.text_at("format"));
            put(
                "compression",
                x.at("file")
                    .and_then(|f| f.text_at("compression"))
                    .or_else(|| x.text_at("compression")),
            );
            let format = if file_type == "Fixed" {
                FileFormat::Fixed
            } else {
                FileFormat::Delimited
            };
            (format, o)
        }
        "CsvInput" => {
            put("separator", x.raw_at("separator"));
            put("enclosure", x.raw_at("enclosure"));
            put("header_lines", Some(&header("1")));
            put("encoding", x.text_at("encoding"));
            (FileFormat::Delimited, o)
        }
        "ExcelInput" => {
            let sheets: Vec<&Node> = x
                .at("sheets")
                .map(|s| s.children_named("sheet").collect())
                .unwrap_or_default();
            let names: Vec<&str> = sheets.iter().filter_map(|s| s.text_at("name")).collect();
            put("sheet", Some(&names.join(",")));
            if let Some(s) = sheets.first() {
                put("start_row", s.text_at("startrow"));
                put("start_col", s.text_at("startcol"));
            }
            put(
                "header_lines",
                Some(if x.flag_at("header", false) { "1" } else { "0" }),
            );
            put("spreadsheet_type", x.text_at("spreadsheet_type"));
            (FileFormat::Excel, o)
        }
        "JsonInput" => (FileFormat::Json, o),
        "getXMLData" => {
            put("loop_path", x.text_at("loopxpath"));
            put("encoding", x.text_at("encoding"));
            (FileFormat::Xml, o)
        }
        _ => (FileFormat::FileNames, o),
    }
}

/// `(enabled, field name, landed column, type)` of the file-name and row-number fields.
fn extra_fields(ty: &str, x: &Node) -> Vec<(bool, String, &'static str, KType)> {
    let text = |t: &str| x.text_at(t).unwrap_or_default().trim().to_string();
    match ty {
        "TextFileInput" | "JsonInput" | "getXMLData" => vec![
            (
                x.flag_at("include", false),
                text("include_field"),
                LANDED_FILE,
                KType::String,
            ),
            (
                x.flag_at("rownum", false),
                text("rownum_field"),
                LANDED_LINE,
                KType::Integer,
            ),
        ],
        "CsvInput" => vec![
            (
                x.flag_at("include_filename", false),
                text("filename_field"),
                LANDED_FILE,
                KType::String,
            ),
            (true, text("rownum_field"), LANDED_LINE, KType::Integer),
        ],
        "ExcelInput" => vec![
            (true, text("filefield"), LANDED_FILE, KType::String),
            (true, text("rownumfield"), LANDED_LINE, KType::Integer),
        ],
        _ => vec![],
    }
}

/// Kettle's Get file names fields, landed as text in the formats the landing writes.
const FILE_NAME_FIELDS: &[(&str, &str)] = &[
    ("filename", "String"),
    ("short_filename", "String"),
    ("path", "String"),
    ("type", "String"),
    ("exists", "Boolean"),
    ("ishidden", "Boolean"),
    ("isreadable", "Boolean"),
    ("iswriteable", "Boolean"),
    ("lastmodifiedtime", "Date"),
    ("size", "Integer"),
    ("extension", "String"),
    ("uri", "String"),
    ("rooturi", "String"),
];

/// A file-names field over its landed text: booleans land as `Y`/`N`, the time as
/// `yyyy-MM-dd HH:mm:ss` (the landing's own format, so the conversion is exact).
fn file_name_field(name: &str, ty: &str) -> (Expr, KType) {
    let c = Expr::col(name);
    match ty {
        "Boolean" => (Expr::bin(BinOp::Eq, c, Expr::str("Y")), KType::Boolean),
        "Date" => (
            Expr::call(
                Func::ParseDatetime,
                vec![c, Expr::str("yyyy-MM-dd HH:mm:ss")],
            ),
            KType::Date,
        ),
        "Integer" => (Expr::cast(c, KType::Integer), KType::Integer),
        _ => (c, KType::String),
    }
}

/// A number mask that parses a plain number the same as no mask: digits, `#`, `0`, one `.`.
fn plain_number_mask(m: &str) -> bool {
    m.chars().all(|c| matches!(c, '#' | '0' | '.' | '-')) && m.matches('.').count() <= 1
}

/// One field's value over its landed text, in Kettle's order: trim, null-if, empty is null,
/// if-null, then the conversion with the field's format.
fn field_expr(name: &str, t: KType, f: &Node) -> Result<ekos_lakehouse_kettle_expr::Lowered, Gap> {
    text_field(Expr::col(name), name, t, f, "trim_type")
}

/// [`field_expr`] over any text expression, with the field's trim tag (`trim_type` in file
/// inputs, `trimtype` in Field splitter — EKOS RFC 0286).
pub(crate) fn text_field(
    base: Expr,
    name: &str,
    t: KType,
    f: &Node,
    trim_tag: &str,
) -> Result<ekos_lakehouse_kettle_expr::Lowered, Gap> {
    if f.flag_at("repeat", false) {
        return Err(Gap::new(format!(
            "field `{name}` repeats the last non-empty value, which depends on row order"
        )));
    }
    let mut e = base;
    e = match f.text_at(trim_tag).unwrap_or("none") {
        "both" => Expr::call(Func::Trim, vec![e]),
        "left" => Expr::call(Func::LTrim, vec![e]),
        "right" => Expr::call(Func::RTrim, vec![e]),
        _ => e,
    };
    if let Some(v) = f.raw_at("nullif").filter(|v| !v.is_empty()) {
        e = Expr::call(Func::NullIf, vec![e, Expr::str(v)]);
    }
    e = Expr::call(Func::NullIf, vec![e, Expr::str("")]);
    if let Some(v) = f.raw_at("ifnull").filter(|v| !v.is_empty()) {
        e = Expr::call(Func::Coalesce, vec![e, Expr::str(v)]);
    }
    let mut notes = Vec::new();
    let mask = f.text_at("format").filter(|m| !m.trim().is_empty());
    let number = matches!(t, KType::Integer | KType::Number | KType::BigNumber);
    if number {
        if let Some(g) = f.raw_at("group").filter(|g| !g.is_empty())
            && mask.is_some_and(|m| m.contains(','))
        {
            e = Expr::call(Func::Replace, vec![e, Expr::str(g), Expr::str("")]);
            notes.push(format!(
                "the grouping symbol `{g}` is removed before the number is read"
            ));
        }
        if let Some(d) = f.raw_at("decimal").filter(|d| !d.is_empty() && *d != ".") {
            e = Expr::call(Func::Replace, vec![e, Expr::str(d), Expr::str(".")]);
        }
    }
    let mask = match mask {
        Some(m) if number && m.contains(['¤', '%', 'E']) => {
            return Err(Gap::new(format!(
                "number conversion mask `{m}` (currency, percent or exponent)"
            )));
        }
        Some(m) if number && (plain_number_mask(m) || !notes.is_empty()) => None,
        m => m,
    };
    let mut l = convert(e, KType::String, t, mask)?;
    if !notes.is_empty() {
        l.fidelity = l.fidelity.max(Fidelity::Rewritten);
        l.notes.extend(notes);
    }
    Ok(l)
}
