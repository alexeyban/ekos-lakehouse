//! Functions generated SQL uses and DataFusion lacks (EKOS RFC 0308 §5), with Trino's meaning.

use datafusion::arrow::array::{ArrayRef, AsArray, BinaryArray, Int64Array, StringArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::DataType;
use datafusion::error::Result as DFResult;
use datafusion::logical_expr::{ColumnarValue, Volatility, create_udf};
use datafusion::prelude::SessionContext;
use std::sync::Arc;

type Function = Arc<dyn Fn(&[ColumnarValue]) -> DFResult<ColumnarValue> + Send + Sync>;

fn unary(f: impl Fn(&ArrayRef) -> DFResult<ArrayRef> + Send + Sync + 'static) -> Function {
    Arc::new(move |a| {
        let a = ColumnarValue::values_to_arrays(a)?;
        Ok(ColumnarValue::Array(f(&a[0])?))
    })
}

/// Registers every function of the engine.
pub fn register(ctx: &SessionContext) {
    use DataType::{Binary, Int64, Utf8};
    let im = Volatility::Immutable;
    ctx.register_udf(create_udf(
        "to_utf8",
        vec![Utf8],
        Binary,
        im,
        unary(|a| Ok(cast(a, &Binary)?)),
    ));
    ctx.register_udf(create_udf(
        "to_hex",
        vec![Binary],
        Utf8,
        im,
        unary(|a| {
            let it = a
                .as_binary::<i32>()
                .iter()
                .map(|v| v.map(|b| b.iter().map(|x| format!("{x:02X}")).collect::<String>()));
            Ok(Arc::new(StringArray::from_iter(it)))
        }),
    ));
    ctx.register_udf(create_udf(
        "hmac_sha256",
        vec![Binary, Binary],
        Binary,
        im,
        Arc::new(|a| {
            use hmac::Mac;
            let a = ColumnarValue::values_to_arrays(a)?;
            let (m, k) = (a[0].as_binary::<i32>(), a[1].as_binary::<i32>());
            let out: Vec<Option<Vec<u8>>> = m
                .iter()
                .zip(k.iter())
                .map(|(m, k)| {
                    let (m, k) = (m?, k?);
                    let mut h = hmac::Hmac::<sha2::Sha256>::new_from_slice(k).ok()?;
                    h.update(m);
                    Some(h.finalize().into_bytes().to_vec())
                })
                .collect();
            Ok(ColumnarValue::Array(Arc::new(BinaryArray::from_iter(out))))
        }),
    ));
    // The first 15 hex digits of a hash as an integer (RFC 0155): DataFusion reads no hexadecimal.
    ctx.register_udf(create_udf(
        "ekos_prefix60",
        vec![Utf8],
        Int64,
        im,
        unary(|a| {
            let it = a
                .as_string::<i32>()
                .iter()
                .map(|v| v.and_then(|s| i64::from_str_radix(s.get(..15)?, 16).ok()));
            Ok(Arc::new(Int64Array::from_iter(it)))
        }),
    ));
}
