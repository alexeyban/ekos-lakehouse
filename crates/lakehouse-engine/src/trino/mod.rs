//! Trino's meaning of the expressions where DataFusion's differs (EKOS RFC 0308 §5). The dialect
//! (`ekos-lakehouse-lake-sql`) writes these functions by name; they see the real types, which the
//! statement's text does not show. Result types are Trino's too: a table built here has the columns the
//! Trino profile's has.

mod aggregates;
mod arithmetic;
mod convert;
mod dates;

use datafusion::arrow::array::ArrayRef;
use datafusion::arrow::datatypes::DataType;
use datafusion::error::{DataFusionError, Result};
use datafusion::logical_expr::{
    ColumnarValue, ScalarFunctionArgs, ScalarUDF, ScalarUDFImpl, Signature, Volatility,
};
use datafusion::prelude::SessionContext;
use std::hash::{Hash, Hasher};

pub use arithmetic::binary_type;

type Returns = fn(&[DataType]) -> Result<DataType>;
type Runs = fn(&[ArrayRef], &DataType) -> Result<ArrayRef>;

/// A function of any argument types: it says its result's type, or why it has none.
#[derive(Debug)]
struct Function {
    name: &'static str,
    signature: Signature,
    returns: Returns,
    runs: Runs,
}

impl PartialEq for Function {
    fn eq(&self, o: &Self) -> bool {
        self.name == o.name
    }
}
impl Eq for Function {}
impl Hash for Function {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.name.hash(h);
    }
}

impl ScalarUDFImpl for Function {
    fn name(&self) -> &str {
        self.name
    }
    fn signature(&self) -> &Signature {
        &self.signature
    }
    fn return_type(&self, args: &[DataType]) -> Result<DataType> {
        (self.returns)(args)
    }
    fn invoke_with_args(&self, a: ScalarFunctionArgs) -> Result<ColumnarValue> {
        let scalar = a.args.iter().all(|v| matches!(v, ColumnarValue::Scalar(_)));
        let n = if scalar { 1 } else { a.number_rows };
        let arrays: Vec<ArrayRef> = a
            .args
            .into_iter()
            .map(|v| v.into_array(n))
            .collect::<Result<_>>()?;
        let out = (self.runs)(&arrays, a.return_field.data_type())?;
        if scalar {
            let v = datafusion::scalar::ScalarValue::try_from_array(&out, 0)?;
            return Ok(ColumnarValue::Scalar(v));
        }
        Ok(ColumnarValue::Array(out))
    }
}

fn function(name: &'static str, returns: Returns, runs: Runs) -> ScalarUDF {
    ScalarUDF::new_from_impl(Function {
        name,
        signature: Signature::variadic_any(Volatility::Immutable),
        returns,
        runs,
    })
}

/// An error a user reads: what failed, in one line.
fn fail<T>(what: impl Into<String>) -> Result<T> {
    Err(DataFusionError::Execution(what.into()))
}

/// An argument type a function does not take, found while planning.
fn untyped<T>(what: impl Into<String>) -> Result<T> {
    Err(DataFusionError::Plan(what.into()))
}

pub fn register(ctx: &SessionContext) {
    for f in arithmetic::functions()
        .into_iter()
        .chain(convert::functions())
        .chain(dates::functions())
    {
        ctx.register_udf(f);
    }
    for f in aggregates::functions() {
        ctx.register_udaf(f);
    }
}

/// `ekos_text`: a value as the text every engine writes for it.
pub fn text_of() -> ScalarUDF {
    let f = convert::functions();
    f.into_iter()
        .find(|f| f.name() == "ekos_text")
        .expect("ekos_text is one of the conversions")
}
