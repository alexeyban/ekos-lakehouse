//! Reading the files a legacy job reads, as its component reads them (EKOS RFC 0268 phase 3, moved here by
//! RFC 0281), and writing generated rows back in the same format.

use std::collections::BTreeMap;

use ekos_lakehouse_etl_expr::KType;
use serde::{Deserialize, Serialize};

/// How one `talend_files` source is read: the file component's own settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileSpec {
    /// The source's table name: the file as written, or a `tFileList`'s masks (`a*.csv|b*.csv`).
    pub file: String,
    pub job: String,
    pub component: String,
    /// Columns in file order, with their types; `ekos_file` last when the file comes from a list.
    pub columns: Vec<(String, KType)>,
    pub separator: String,
    pub header: usize,
    pub encoding: String,
    pub remove_empty_rows: bool,
    /// `CSV_OPTION`: quoted fields. Not supported yet: such a source is not landed.
    pub csv_quoting: bool,
    /// A workbook (`tFileInputExcel`): its sheets, read cell by cell.
    #[serde(default)]
    pub excel: bool,
    /// A date column's pattern as the schema declares it (`dd-MM-yyyy`), by column.
    #[serde(default)]
    pub patterns: BTreeMap<String, String>,
}

/// Whether `name` matches one of `masks` (`|`-separated globs with `*` and `?`), case-sensitive.
pub fn mask_matches(masks: &str, name: &str) -> bool {
    fn glob(p: &[u8], s: &[u8]) -> bool {
        match (p.first(), s.first()) {
            (None, None) => true,
            (Some(b'*'), _) => glob(&p[1..], s) || (!s.is_empty() && glob(p, &s[1..])),
            (Some(b'?'), Some(_)) => glob(&p[1..], &s[1..]),
            (Some(a), Some(b)) if a == b => glob(&p[1..], &s[1..]),
            _ => false,
        }
    }
    masks
        .split('|')
        .any(|m| glob(m.as_bytes(), name.as_bytes()))
}

/// A file's rows as the component reads them: lines end at `\r\n`, `\r` or `\n` (as Talend's
/// delimited reader does), the header lines skipped, empty lines dropped when asked, fields split on
/// the separator with no quoting, missing fields null, extra ones ignored. `path` fills `ekos_file`.
pub fn parse_file(
    bytes: &[u8],
    spec: &FileSpec,
    path: &str,
) -> Result<Vec<Vec<Option<String>>>, String> {
    if spec.excel {
        return parse_xlsx(bytes, spec, path);
    }
    if spec.csv_quoting {
        return Err(format!(
            "{}: quoted CSV is not supported yet",
            spec.component
        ));
    }
    let text = match spec.encoding.to_ascii_uppercase().as_str() {
        "UTF-8" | "UTF8" => String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string())?,
        "ISO-8859-1" | "ISO-8859-15" | "LATIN1" | "WINDOWS-1252" | "CP1252" => {
            bytes.iter().map(|b| *b as char).collect()
        }
        // Java's decoder replaces a byte it cannot map; it does not fail.
        "US-ASCII" | "ASCII" => bytes
            .iter()
            .map(|b| if b.is_ascii() { *b as char } else { '\u{fffd}' })
            .collect(),
        other => {
            return Err(format!(
                "{}: encoding {other} is not supported yet",
                spec.component
            ));
        }
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let data: Vec<&(String, KType)> = spec
        .columns
        .iter()
        .filter(|(n, _)| n != ekos_lakehouse_etl_rel::LANDED_FILE)
        .collect();
    let with_path = spec
        .columns
        .iter()
        .any(|(n, _)| n == ekos_lakehouse_etl_rel::LANDED_FILE);
    let mut rows = Vec::new();
    for line in text
        .split("\r\n")
        .flat_map(|l| l.split(['\r', '\n']))
        .skip(spec.header)
    {
        if line.is_empty() && spec.remove_empty_rows {
            continue;
        }
        let fields: Vec<&str> = line.split(spec.separator.as_str()).collect();
        let mut row: Vec<Option<String>> = Vec::new();
        for (i, (name, ty)) in data.iter().enumerate() {
            let v = fields.get(i).copied();
            // An empty field is null except for text, which Talend keeps as "".
            let v = v.filter(|v| !v.is_empty() || *ty == KType::String);
            row.push(match (v, spec.patterns.get(name)) {
                (Some(v), Some(p)) if matches!(ty, KType::Date | KType::Timestamp) => Some(
                    java_date(v, p).map_err(|e| format!("{}: `{name}`: {e}", spec.component))?,
                ),
                (v, _) => v.map(str::to_string),
            });
        }
        if with_path {
            row.push(Some(path.to_string()));
        }
        rows.push(row);
    }
    // A last line ended by the row separator is not a row.
    if text.ends_with(['\r', '\n'])
        && rows.last().is_some_and(|r| {
            r.iter()
                .take(data.len())
                .all(|v| v.as_deref().unwrap_or("").is_empty())
        })
    {
        rows.pop();
    }
    Ok(rows)
}

/// A workbook's rows as `tFileInputExcel` reads them in user mode: every sheet in order (the
/// component's `ALL_SHEETS`), the header rows skipped once, each row's cells from the first column
/// by position. A cell is its shared string or its number; a number in a date column is Excel's
/// day count from 1899-12-30, given as `yyyy-MM-dd 00:00:00`.
pub fn parse_xlsx(
    bytes: &[u8],
    spec: &FileSpec,
    path: &str,
) -> Result<Vec<Vec<Option<String>>>, String> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut read = |name: &str| -> Option<String> {
        let mut f = z.by_name(name).ok()?;
        let mut s = String::new();
        f.read_to_string(&mut s).ok()?;
        Some(s)
    };
    let shared: Vec<String> = match read("xl/sharedStrings.xml") {
        Some(x) => {
            let d = roxmltree::Document::parse(&x).map_err(|e| e.to_string())?;
            d.descendants()
                .filter(|n| n.has_tag_name("si"))
                .map(|si| {
                    si.descendants()
                        .filter(|n| n.has_tag_name("t"))
                        .filter_map(|t| t.text())
                        .collect()
                })
                .collect()
        }
        None => Vec::new(),
    };
    let mut sheets: Vec<(usize, String)> = Vec::new();
    for i in 1..=64 {
        match read(&format!("xl/worksheets/sheet{i}.xml")) {
            Some(x) => sheets.push((i, x)),
            None => break,
        }
    }
    let data: Vec<&(String, KType)> = spec
        .columns
        .iter()
        .filter(|(n, _)| n != ekos_lakehouse_etl_rel::LANDED_FILE)
        .collect();
    let with_path = spec
        .columns
        .iter()
        .any(|(n, _)| n == ekos_lakehouse_etl_rel::LANDED_FILE);
    let col_index = |r: &str| -> usize {
        r.chars()
            .take_while(char::is_ascii_alphabetic)
            .fold(0usize, |a, c| {
                a * 26 + (c.to_ascii_uppercase() as usize - 'A' as usize + 1)
            })
            .saturating_sub(1)
    };
    let mut rows = Vec::new();
    let mut skipped = 0usize;
    for (_, x) in &sheets {
        let d = roxmltree::Document::parse(x).map_err(|e| e.to_string())?;
        for r in d.descendants().filter(|n| n.has_tag_name("row")) {
            if skipped < spec.header {
                skipped += 1;
                continue;
            }
            let mut cells: Vec<Option<String>> = vec![None; data.len()];
            for c in r.children().filter(|n| n.has_tag_name("c")) {
                let i = col_index(c.attribute("r").unwrap_or("A"));
                let Some((_, ty)) = data.get(i) else { continue };
                let raw = c
                    .children()
                    .find(|n| n.has_tag_name("v"))
                    .and_then(|v| v.text());
                let value = match (c.attribute("t"), raw) {
                    (Some("s"), Some(v)) => {
                        v.parse::<usize>().ok().and_then(|k| shared.get(k).cloned())
                    }
                    (Some("inlineStr"), _) => Some(
                        c.descendants()
                            .filter(|n| n.has_tag_name("t"))
                            .filter_map(|t| t.text())
                            .collect(),
                    ),
                    (_, Some(v)) if matches!(ty, KType::Date | KType::Timestamp) => {
                        let days = v.parse::<f64>().map_err(|e| e.to_string())? as i64;
                        Some(format!("{} 00:00:00", civil_from_days(days - 25_569)))
                    }
                    (_, v) => v.map(str::to_string),
                };
                cells[i] = value;
            }
            if spec.remove_empty_rows && cells.iter().all(Option::is_none) {
                continue;
            }
            if with_path {
                cells.push(Some(path.to_string()));
            }
            rows.push(cells);
        }
    }
    Ok(rows)
}

/// A date written in a numeric Java `SimpleDateFormat` pattern (`dd-MM-yyyy`, `yyyyMMdd HH:mm`), as
/// `yyyy-MM-dd HH:mm:ss`. A pattern with names (`MMM`, `EEE`) or zones is refused.
pub fn java_date(v: &str, pattern: &str) -> Result<String, String> {
    let (mut y, mut mo, mut d, mut h, mut mi, mut s) = (0i64, 1i64, 1i64, 0i64, 0i64, 0i64);
    let (p, b) = (pattern.as_bytes(), v.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < p.len() {
        let c = p[i];
        let run = p[i..].iter().take_while(|x| **x == c).count();
        if c.is_ascii_alphabetic() {
            if !matches!(c, b'y' | b'M' | b'd' | b'H' | b'm' | b's') || (c == b'M' && run > 2) {
                return Err(format!("pattern `{pattern}` is not numeric"));
            }
            // A field takes its width, or more digits when the pattern's next character is not a
            // digit field (Java's lenient numbers).
            let next_is_field = p.get(i + run).is_some_and(u8::is_ascii_alphabetic);
            let len = if next_is_field {
                run.max(if c == b'y' { 4 } else { 2 })
                    .min(b.len().saturating_sub(j))
            } else {
                b[j..].iter().take_while(|x| x.is_ascii_digit()).count()
            };
            let n: i64 = std::str::from_utf8(&b[j..j + len])
                .ok()
                .and_then(|t| t.parse().ok())
                .ok_or_else(|| format!("`{v}` does not match `{pattern}`"))?;
            match c {
                b'y' => y = n,
                b'M' => mo = n,
                b'd' => d = n,
                b'H' => h = n,
                b'm' => mi = n,
                _ => s = n,
            }
            j += len;
            i += run;
        } else {
            if b.get(j) != Some(&c) {
                return Err(format!("`{v}` does not match `{pattern}`"));
            }
            i += 1;
            j += 1;
        }
    }
    if j != b.len() {
        return Err(format!("`{v}` does not match `{pattern}`"));
    }
    Ok(format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"))
}

/// `yyyy-MM-dd` of a day count since 1970-01-01 (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> String {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

/// Rows as PostgreSQL's CSV with a header, the inverse of [`parse_pg_csv`]: every non-null value
/// quoted (so `""` stays an empty string), a null an unquoted empty field (EKOS RFC 0282: the
/// source tables the sandbox loads).
pub fn write_pg_csv(header: &[String], rows: &[Vec<Option<String>>]) -> String {
    let quote = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let mut out = header
        .iter()
        .map(|h| quote(h))
        .collect::<Vec<_>>()
        .join(",");
    out.push('\n');
    for r in rows {
        let cells: Vec<String> = r
            .iter()
            .map(|v| v.as_deref().map(quote).unwrap_or_default())
            .collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    out
}

/// A table PostgreSQL wrote with `\copy … with (format csv, header)`: its header and rows. A
/// quoted field is text (`""` is an empty string); an unquoted empty field is NULL.
pub fn parse_pg_csv(text: &str) -> (Vec<String>, Vec<Vec<Option<String>>>) {
    let mut rows: Vec<Vec<Option<String>>> = Vec::new();
    let mut row: Vec<Option<String>> = Vec::new();
    let mut field = String::new();
    let (mut quoted, mut in_quotes, mut any) = (false, false, false);
    let mut chars = text.chars().peekable();
    let end_field = |row: &mut Vec<Option<String>>, field: &mut String, quoted: &mut bool| {
        row.push(if field.is_empty() && !*quoted {
            None
        } else {
            Some(std::mem::take(field))
        });
        *quoted = false;
    };
    while let Some(c) = chars.next() {
        any = true;
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                in_quotes = true;
                quoted = true;
            }
            ',' => end_field(&mut row, &mut field, &mut quoted),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                end_field(&mut row, &mut field, &mut quoted);
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            _ => field.push(c),
        }
    }
    if any {
        end_field(&mut row, &mut field, &mut quoted);
        rows.push(row);
    }
    let header = rows
        .first()
        .map(|h| h.iter().map(|v| v.clone().unwrap_or_default()).collect())
        .unwrap_or_default();
    (header, rows.into_iter().skip(1).collect())
}

/// Why one generated value cannot be written so that [`parse_file`] reads it back unchanged.
pub fn unwritable(value: Option<&str>, ty: KType, spec: &FileSpec) -> Option<String> {
    let Some(v) = value else {
        // An empty field reads back as `""` in a text column.
        return (ty == KType::String)
            .then(|| "a null text field reads back as an empty string".to_string());
    };
    if v.is_empty() && ty != KType::String {
        return Some("an empty non-text field reads back as null".into());
    }
    if v.contains(spec.separator.as_str()) {
        return Some(format!("holds the separator `{}`", spec.separator));
    }
    if v.contains(['\r', '\n']) {
        return Some("holds a line break".into());
    }
    if latin1(&spec.encoding) && v.chars().any(|c| c as u32 > 0xFF) {
        return Some(format!("has a character {} cannot hold", spec.encoding));
    }
    if ascii(&spec.encoding) && !v.is_ascii() {
        return Some(format!("has a character {} cannot hold", spec.encoding));
    }
    None
}

fn ascii(encoding: &str) -> bool {
    matches!(encoding.to_ascii_uppercase().as_str(), "US-ASCII" | "ASCII")
}

fn latin1(encoding: &str) -> bool {
    matches!(
        encoding.to_ascii_uppercase().as_str(),
        "ISO-8859-1" | "ISO-8859-15" | "LATIN1" | "WINDOWS-1252" | "CP1252"
    )
}

/// `value` (`yyyy-MM-dd HH:mm:ss`, or a date alone) written in a numeric Java `SimpleDateFormat`
/// pattern: the inverse of [`java_date`].
pub fn format_java_date(value: &str, pattern: &str) -> Result<String, String> {
    let num = |a: usize, b: usize| -> Result<i64, String> {
        value
            .get(a..b)
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| format!("`{value}` is not yyyy-MM-dd HH:mm:ss"))
    };
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, s) = if value.len() >= 19 {
        (num(11, 13)?, num(14, 16)?, num(17, 19)?)
    } else {
        (0, 0, 0)
    };
    let p = pattern.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < p.len() {
        let c = p[i];
        let run = p[i..].iter().take_while(|x| **x == c).count();
        if c.is_ascii_alphabetic() {
            let n = match c {
                b'y' => y,
                b'M' if run <= 2 => mo,
                b'd' => d,
                b'H' => h,
                // A 12-hour clock: 1–12.
                b'h' => (h + 11) % 12 + 1,
                b'm' => mi,
                b's' => s,
                _ => return Err(format!("pattern `{pattern}` is not numeric")),
            };
            let width = if c == b'y' && run == 2 { 2 } else { run };
            let n = if c == b'y' && run == 2 { n % 100 } else { n };
            out.push_str(&format!("{n:0width$}"));
            i += run;
        } else {
            out.push(c as char);
            i += 1;
        }
    }
    Ok(out)
}

/// Whether a Java date pattern holds no time of day (no `H`, `h`, `k`, `K`, `m` or `s`).
pub fn pattern_is_date_only(pattern: &str) -> bool {
    !pattern
        .chars()
        .any(|c| matches!(c, 'H' | 'h' | 'k' | 'K' | 'm' | 's'))
}

/// Rows written as the component reads them: the header lines (the column names, then empty
/// lines), fields joined by the separator, a date column in its pattern, `\n` after every line,
/// in the file's encoding. `ekos_file` is not written: the reader fills it. A value [`parse_file`]
/// would not read back unchanged is refused with the row and column.
pub fn write_file(spec: &FileSpec, rows: &[Vec<Option<String>>]) -> Result<Vec<u8>, String> {
    if spec.excel || spec.csv_quoting {
        return Err(format!(
            "{}: only an unquoted delimited file can be written",
            spec.component
        ));
    }
    if !latin1(&spec.encoding)
        && !ascii(&spec.encoding)
        && !matches!(
            spec.encoding.to_ascii_uppercase().as_str(),
            "UTF-8" | "UTF8"
        )
    {
        // What [`parse_file`] cannot read is not written.
        return Err(format!(
            "{}: encoding {} is not supported yet",
            spec.component, spec.encoding
        ));
    }
    let data: Vec<&(String, KType)> = spec
        .columns
        .iter()
        .filter(|(n, _)| n != ekos_lakehouse_etl_rel::LANDED_FILE)
        .collect();
    let mut text = String::new();
    for h in 0..spec.header {
        if h == 0 {
            let names: Vec<&str> = data.iter().map(|(n, _)| n.as_str()).collect();
            text.push_str(&names.join(&spec.separator));
        }
        text.push('\n');
    }
    for (r, row) in rows.iter().enumerate() {
        let mut fields = Vec::with_capacity(data.len());
        for (i, (name, ty)) in data.iter().enumerate() {
            let v = row.get(i).cloned().flatten();
            if let Some(why) = unwritable(v.as_deref(), *ty, spec) {
                return Err(format!("row {}, `{name}`: {why}", r + 1));
            }
            let v = match (v, spec.patterns.get(name)) {
                (Some(v), Some(p)) if matches!(ty, KType::Date | KType::Timestamp) => {
                    let text = format_java_date(&v, p)
                        .map_err(|e| format!("row {}, `{name}`: {e}", r + 1))?;
                    // A pattern without the time (or the seconds) cannot hold every value.
                    let back = java_date(&text, p).unwrap_or_default();
                    let whole = if v.len() == 10 {
                        format!("{v} 00:00:00")
                    } else {
                        v.clone()
                    };
                    if back != whole {
                        return Err(format!(
                            "row {}, `{name}`: the pattern `{p}` cannot hold `{v}`",
                            r + 1
                        ));
                    }
                    text
                }
                (v, _) => v.unwrap_or_default(),
            };
            fields.push(v);
        }
        let line = fields.join(&spec.separator);
        if line.is_empty() {
            return Err(format!("row {}: an empty line is not read as a row", r + 1));
        }
        text.push_str(&line);
        text.push('\n');
    }
    Ok(if latin1(&spec.encoding) {
        text.chars().map(|c| c as u32 as u8).collect()
    } else {
        text.into_bytes()
    })
}

/// The timestamp columns of file sources whose pattern holds only a date (RFC 0281 §5).
pub fn date_only_columns(specs: &[FileSpec]) -> Vec<(crate::generate::SourceId, String)> {
    specs
        .iter()
        .flat_map(|s| {
            s.patterns
                .iter()
                .filter(|(_, p)| pattern_is_date_only(p))
                .map(|(c, _)| {
                    (
                        crate::generate::SourceId {
                            schema: Some("files".into()),
                            table: s.file.clone(),
                        },
                        c.clone(),
                    )
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excel_day_number_is_its_date() {
        // 43831 is 2020-01-01 in Excel's 1900 system (fixture B's first holiday).
        assert_eq!(civil_from_days(43_831 - 25_569), "2020-01-01");
        assert_eq!(civil_from_days(46_016 - 25_569), "2025-12-25");
    }
}
