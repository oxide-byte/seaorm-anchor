use serde::{Deserialize, Serialize};

/// A backend-agnostic value type for an attribute.
///
/// The Postgres mapping lives in `seaorm-anchor-postgres` (Step 6).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum DataType {
    /// Variable-length text.
    Text,
    /// Boolean.
    Bool,
    /// 16-bit integer.
    SmallInt,
    /// 32-bit integer.
    Int,
    /// 64-bit integer.
    BigInt,
    /// Exact decimal. `scale` requires `precision`, and `scale <= precision`.
    Decimal {
        /// Total digits, 1 to 38.
        precision: Option<u8>,
        /// Digits after the decimal point.
        scale: Option<u8>,
    },
    /// 32-bit float.
    Float,
    /// 64-bit float.
    Double,
    /// Calendar date.
    Date,
    /// Point in time with time zone.
    Timestamp,
    /// UUID.
    Uuid,
    /// JSON document.
    Json,
    /// Binary data.
    Bytes,
    /// A backend type name that the model does not interpret (for example `point`).
    /// Cannot be empty.
    Custom(String),
}

impl DataType {
    /// Unconstrained exact decimal.
    pub const fn decimal() -> Self {
        Self::Decimal {
            precision: None,
            scale: None,
        }
    }

    /// Exact decimal with precision and scale.
    pub const fn decimal_ps(precision: u8, scale: u8) -> Self {
        Self::Decimal {
            precision: Some(precision),
            scale: Some(scale),
        }
    }

    /// Stable name used in the canonical encoding.
    pub(crate) fn canonical(&self) -> String {
        match self {
            Self::Text => "text".into(),
            Self::Bool => "bool".into(),
            Self::SmallInt => "smallint".into(),
            Self::Int => "int".into(),
            Self::BigInt => "bigint".into(),
            Self::Decimal { precision, scale } => {
                let f = |v: &Option<u8>| v.map_or("-".to_owned(), |v| v.to_string());
                format!("decimal({},{})", f(precision), f(scale))
            }
            Self::Float => "float".into(),
            Self::Double => "double".into(),
            Self::Date => "date".into(),
            Self::Timestamp => "timestamp".into(),
            Self::Uuid => "uuid".into(),
            Self::Json => "json".into(),
            Self::Bytes => "bytes".into(),
            Self::Custom(s) => format!("custom({}:{s})", s.len()),
        }
    }
}
