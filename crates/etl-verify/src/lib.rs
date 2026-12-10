//! EKOS RFC 0281: engine-neutral differential verification of a translated ETL job. The legacy job's
//! output and the dbt models' output are compared here; running either is the caller's.
//!
//! - [`files`]: reading (and writing) the files a job reads, as its component reads them;
//! - [`compare`]: normalised multiset comparison, per-column differences, tolerances, the control;
//! - [`mutate`]: wrong versions of a model's SQL that the data must tell from the real one;
//! - [`generate`]: input rows built from the relational IR to reach every filter, join and trap;
//! - [`report`]: a run's report.

pub mod compare;
pub mod coverage;
pub mod files;
pub mod generate;
pub mod mutate;
pub mod report;

pub use compare::{
    Basis, ColumnDiff, ColumnReport, CompareOptions, Comparison, Control, ModelCheck, Outcome, Row,
    Tolerance, Undecided, columns_to_compare, compare, compare_with, normalize,
};
pub use files::{
    FileSpec, date_only_columns, format_java_date, java_date, mask_matches, parse_file,
    parse_pg_csv, parse_xlsx, pattern_is_date_only, write_file, write_pg_csv,
};
pub use report::{DataOrigin, Report};
