//! Values as text, in the form Trino gives them, so a reader of one engine reads the other:
//! a timestamp as `2024-01-02 03:04:05.120000` (with ` UTC` when it has a zone), bytes in base64,
//! everything else as DataFusion casts it. (Trino's protocol cuts a timestamp to milliseconds unless the
//! statement casts it to text; this never does.)

use anyhow::{Result, bail};
use base64::Engine as _;
use datafusion::arrow::array::{Array, ArrayRef, AsArray, RecordBatch};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, TimeUnit, TimestampMicrosecondType};

/// A day since 1970 as year, month, day (Howard Hinnant's `civil_from_days`).
pub(crate) fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m as u32, d as u32)
}

/// The inverse: days since 1970.
pub(crate) fn days(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Microseconds since 1970 as a calendar time.
pub fn timestamp(us: i64) -> String {
    let (y, m, d) = civil(us.div_euclid(86_400_000_000));
    let rest = us.rem_euclid(86_400_000_000);
    let s = rest / 1_000_000;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{:06}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        rest % 1_000_000
    )
}

/// An Iceberg `uuid` is sixteen bytes here: its text, as every other engine writes it.
pub(crate) fn uuids(a: &ArrayRef) -> Vec<Option<String>> {
    a.as_fixed_size_binary()
        .iter()
        .map(|v| {
            v.and_then(|v| uuid::Uuid::from_slice(v).ok())
                .map(|u| u.to_string())
        })
        .collect()
}

fn column(a: &ArrayRef) -> Result<Vec<Option<String>>> {
    let n = a.len();
    Ok(match a.data_type() {
        DataType::Timestamp(_, zone) => {
            let tail = if zone.is_some() { " UTC" } else { "" };
            let us = cast(a, &DataType::Timestamp(TimeUnit::Microsecond, zone.clone()))?;
            let us = us.as_primitive::<TimestampMicrosecondType>();
            us.iter().map(|v| v.map(|v| timestamp(v) + tail)).collect()
        }
        DataType::FixedSizeBinary(16) => uuids(a),
        DataType::Binary
        | DataType::LargeBinary
        | DataType::BinaryView
        | DataType::FixedSizeBinary(_) => {
            let b = cast(a, &DataType::Binary)?;
            let e = base64::engine::general_purpose::STANDARD;
            b.as_binary::<i32>()
                .iter()
                .map(|v| v.map(|v| e.encode(v)))
                .collect()
        }
        DataType::Null => vec![None; n],
        t if t.is_nested() => bail!("a {t} has no text form here: select its parts"),
        _ => {
            let s = cast(a, &DataType::Utf8)?;
            s.as_string::<i32>()
                .iter()
                .map(|v| v.map(String::from))
                .collect()
        }
    })
}

pub fn rows(batches: &[RecordBatch]) -> Result<Vec<Vec<Option<String>>>> {
    let mut out = vec![];
    for b in batches {
        let mut cols: Vec<_> = b
            .columns()
            .iter()
            .map(|c| Ok(column(c)?.into_iter()))
            .collect::<Result<_>>()?;
        for _ in 0..b.num_rows() {
            out.push(cols.iter_mut().map(|c| c.next().flatten()).collect());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{civil, days, timestamp};

    #[test]
    fn days_and_dates_are_inverse() {
        for d in (-800_000..800_000).step_by(97) {
            let (y, m, day) = civil(d);
            assert_eq!(days(y, m, day), d);
        }
        assert_eq!(civil(0), (1970, 1, 1));
    }

    #[test]
    fn timestamps_before_and_after_1970() {
        assert_eq!(timestamp(0), "1970-01-01 00:00:00.000000");
        assert_eq!(timestamp(-1), "1969-12-31 23:59:59.999999");
        assert_eq!(
            timestamp(1_709_164_800_120_000),
            "2024-02-29 00:00:00.120000"
        );
        assert_eq!(
            timestamp(-62_135_596_800_000_000),
            "0001-01-01 00:00:00.000000"
        );
        assert_eq!(
            timestamp(-3_772_310_400_000_000),
            "1850-06-18 00:00:00.000000"
        );
    }
}
