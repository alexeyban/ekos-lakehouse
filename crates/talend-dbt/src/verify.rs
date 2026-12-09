//! EKOS RFC 0268 phase 3: the pure half of the differential run. How each landed file is read is the job's
//! own file component ([`file_specs`]); reading, comparing and the rest are engine-neutral and live in
//! `ekos-lakehouse-etl-verify` since RFC 0281, re-exported here.

use ekos_lakehouse_etl_rel::{NoCatalog, Op, SourceQuery};
use ekos_lakehouse_talend_rel::{Options, lower_job_with};
use ekos_talend::Project;

pub use ekos_lakehouse_etl_verify::compare::*;
pub use ekos_lakehouse_etl_verify::files::*;

/// The relational IR of every latest job, expanded (joblets inlined): what the test-data generator
/// The synthetic bronze plans a project is translated against when no deployed plan is given
/// (moved from `corpus-eval` for `talend verify`, EKOS RFC 0284): one lakehouse source per engine
/// the jobs read, holding every table their SQL inputs read and no job writes, with the columns
/// they read.
pub fn synthetic_plans(p: &Project) -> ekos_lakehouse_etl_dbt::synth::Synth {
    use ekos_lakehouse_etl_dbt::synth::{Sources, key};
    let mut reads = Sources::default();
    for job in p.jobs.iter().filter(|j| j.latest) {
        let l = ekos_lakehouse_talend_rel::lower_job(&p.expand(job).job, &p.routines, &NoCatalog);
        for n in &l.ir.nodes {
            match &n.op {
                Op::Sink { sink } => {
                    reads
                        .written
                        .insert(key(sink.target.schema.as_deref(), &sink.target.table));
                }
                Op::Source {
                    query: SourceQuery::Sql { tables, .. },
                } => {
                    for (t, engine) in tables.iter().filter_map(|t| {
                        let e = t.connection.as_ref()?.engine().lakehouse()?;
                        Some((t, e))
                    }) {
                        reads.add_read(
                            engine,
                            key(t.schema.as_deref(), &t.table),
                            n.schema.iter().map(|f| (f.name.clone(), f.ty)),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    reads.plans()
}

/// (`etl-verify::generate`, RFC 0281) reads.
pub fn lowered_irs(project: &Project, options: &Options) -> Vec<ekos_lakehouse_etl_rel::Ir> {
    project
        .jobs
        .iter()
        .filter(|j| j.latest)
        .map(|j| {
            let job = project.expand(j).job;
            lower_job_with(&job, &project.routines, &NoCatalog, options).ir
        })
        .collect()
}

/// Every file source of the project's latest jobs, with how its component reads it.
pub fn file_specs(project: &Project, options: &Options) -> Vec<FileSpec> {
    let mut out: Vec<FileSpec> = Vec::new();
    for j in project.jobs.iter().filter(|j| j.latest) {
        let job = project.expand(j).job;
        let l = lower_job_with(&job, &project.routines, &NoCatalog, options);
        for n in &l.ir.nodes {
            let Op::Source {
                query: SourceQuery::Sql { tables, .. },
            } = &n.op
            else {
                continue;
            };
            let [t] = tables.as_slice() else { continue };
            if t.schema.as_deref() != Some("files") {
                continue;
            }
            let Some(c) = job.component(&n.step) else {
                continue;
            };
            let p = |name: &str| {
                c.params
                    .get(name)
                    .and_then(ekos_talend::Param::text)
                    .map(|v| job.fold(v))
                    .filter(|f| f.complete())
                    .map(|f| f.text)
            };
            let flag = |name: &str| p(name).is_some_and(|v| v.eq_ignore_ascii_case("true"));
            let spec = FileSpec {
                file: t.table.clone(),
                job: job.name.clone(),
                component: n.step.clone(),
                columns: n.schema.iter().map(|f| (f.name.clone(), f.ty)).collect(),
                separator: p("FIELDSEPARATOR").unwrap_or_else(|| ";".into()),
                header: p("HEADER").and_then(|h| h.trim().parse().ok()).unwrap_or(0),
                encoding: p("ENCODING").unwrap_or_else(|| "UTF-8".into()),
                remove_empty_rows: flag("REMOVE_EMPTY_ROW"),
                csv_quoting: flag("CSV_OPTION"),
                excel: c.component_type == "tFileInputExcel",
                patterns: c
                    .schemas
                    .iter()
                    .flat_map(|s| &s.columns)
                    .filter_map(|col| {
                        let p = col.pattern.as_deref()?.trim().trim_matches('"');
                        (!p.is_empty()).then(|| (col.name.clone(), p.to_string()))
                    })
                    .collect(),
            };
            if !out.iter().any(|s| s.file == spec.file) {
                out.push(spec);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ekos_lakehouse_etl_expr::KType;
    use std::collections::BTreeMap;

    fn spec(cols: &[(&str, KType)]) -> FileSpec {
        FileSpec {
            file: "ICOM_*_X.csv".into(),
            job: "j".into(),
            component: "tFileInputDelimited_1".into(),
            columns: cols.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
            separator: "|".into(),
            header: 1,
            encoding: "UTF-8".into(),
            remove_empty_rows: true,
            csv_quoting: false,
            excel: false,
            patterns: BTreeMap::new(),
        }
    }

    #[test]
    fn a_date_is_read_with_its_columns_pattern() {
        assert_eq!(
            java_date("01-03-2023", "dd-MM-yyyy").unwrap(),
            "2023-03-01 00:00:00"
        );
        assert_eq!(
            java_date("20230301 1405", "yyyyMMdd HHmm").unwrap(),
            "2023-03-01 14:05:00"
        );
        assert!(java_date("01-Mar-2023", "dd-MMM-yyyy").is_err());
        assert!(java_date("2023/03/01", "dd-MM-yyyy").is_err());
    }

    #[test]
    fn a_file_with_carriage_returns_is_read_as_talend_reads_it() {
        let s = spec(&[
            ("A", KType::String),
            ("N", KType::Integer),
            (ekos_lakehouse_etl_rel::LANDED_FILE, KType::String),
        ]);
        let rows = parse_file(b"A|N\rx|1\r|\r\ry\r", &s, "C:\\d\\f.csv").unwrap();
        assert_eq!(
            rows,
            vec![
                vec![
                    Some("x".into()),
                    Some("1".into()),
                    Some("C:\\d\\f.csv".into())
                ],
                vec![Some("".into()), None, Some("C:\\d\\f.csv".into())],
                vec![Some("y".into()), None, Some("C:\\d\\f.csv".into())],
            ]
        );
    }

    #[test]
    fn a_postgresql_csv_keeps_null_apart_from_empty_text() {
        let (h, rows) = parse_pg_csv("A,B,C\n1,,\"\"\n\"x,\"\"y\"\"\nz\",2,3\n");
        assert_eq!(h, vec!["A", "B", "C"]);
        assert_eq!(rows[0], vec![Some("1".into()), None, Some("".into())]);
        assert_eq!(rows[1][0].as_deref(), Some("x,\"y\"\nz"));
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn masks_match_like_a_file_list() {
        assert!(mask_matches(
            "ICOM_*_TYPE_CLIENT.csv",
            "ICOM_20250605_TYPE_CLIENT.csv"
        ));
        assert!(!mask_matches(
            "ICOM_*_TYPE_CLIENT.csv",
            "ICOM_20250605_CLIENT.csv"
        ));
        assert!(mask_matches("a*.csv|b?.txt", "b1.txt"));
    }

    #[test]
    fn values_normalize_across_engines() {
        assert_eq!(normalize(Some("12.50")), Some("12.5".into()));
        assert_eq!(normalize(Some("3.000")), Some("3".into()));
        assert_eq!(normalize(Some("t")), Some("true".into()));
        assert_eq!(
            normalize(Some("2026-11-22 16:16:30.000")),
            Some("2026-11-22 16:16:30".into())
        );
        assert_eq!(
            normalize(Some("2020-01-01 00:00:00")),
            Some("2020-01-01".into())
        );
        assert_eq!(
            normalize(Some("2020-01-01 00:00:00.000")),
            Some("2020-01-01".into())
        );
        assert_eq!(normalize(Some("T001")), Some("T001".into()));
        assert_eq!(normalize(None), None);
    }

    #[test]
    fn rows_compare_as_multisets_and_a_missing_row_is_found() {
        let h: Vec<String> = vec!["A".into(), "B".into()];
        let hd: Vec<String> = vec!["b".into(), "a".into()];
        let t = vec![
            vec![Some("1".into()), Some("x".into())],
            vec![Some("1".into()), Some("x".into())],
        ];
        let d = vec![
            vec![Some("x".into()), Some("1.0".into())],
            vec![Some("x".into()), Some("1".into())],
        ];
        let cols = vec!["A".to_string(), "B".to_string()];
        assert_eq!(
            compare(&cols, (&h, &t), (&hd, &d)).unwrap(),
            Outcome::Equal { rows: 2 }
        );
        let Outcome::Differs {
            only_legacy_count,
            only_dbt_count,
            ..
        } = compare(&cols, (&h, &t), (&hd, &d[..1])).unwrap()
        else {
            panic!()
        };
        assert_eq!((only_legacy_count, only_dbt_count), (1, 0));
    }

    #[test]
    fn clock_columns_and_database_keys_are_left_out_with_why() {
        let t: Vec<String> = ["ID_DIM", "CD", "DT_INSERTION", "EXTRA"]
            .map(String::from)
            .to_vec();
        let d: Vec<String> = ["id_dim", "cd", "dt_insertion"].map(String::from).to_vec();
        let (keep, out) = columns_to_compare(
            &t,
            &d,
            &["DT_INSERTION".into()],
            &["id_dim".to_string()].into(),
        );
        assert_eq!(keep, vec!["CD"]);
        assert_eq!(out.len(), 3);
    }
}
