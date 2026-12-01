use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

/// A field value. `Null` means no row exists for the field.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
    /// No value.
    Null,
    /// Boolean.
    Bool(bool),
    /// 16-bit integer.
    SmallInt(i16),
    /// 32-bit integer.
    Int(i32),
    /// 64-bit integer.
    BigInt(i64),
    /// Exact decimal.
    Decimal(Decimal),
    /// 32-bit float.
    Float(f32),
    /// 64-bit float.
    Double(f64),
    /// Text. Knot values and custom types are read as text.
    Text(String),
    /// Calendar date.
    Date(NaiveDate),
    /// Point in time.
    Timestamp(DateTime<Utc>),
    /// UUID.
    Uuid(Uuid),
    /// JSON document.
    Json(serde_json::Value),
    /// Binary data.
    Bytes(Vec<u8>),
}

impl Value {
    /// A short name of the value's type for messages.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "NULL",
            Self::Bool(_) => "a boolean",
            Self::SmallInt(_) => "a smallint",
            Self::Int(_) => "an integer",
            Self::BigInt(_) => "a bigint",
            Self::Decimal(_) => "a decimal",
            Self::Float(_) => "a float",
            Self::Double(_) => "a double",
            Self::Text(_) => "text",
            Self::Date(_) => "a date",
            Self::Timestamp(_) => "a timestamp",
            Self::Uuid(_) => "a uuid",
            Self::Json(_) => "json",
            Self::Bytes(_) => "bytes",
        }
    }

    /// Whether this is `Null`.
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    pub(crate) fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::SmallInt(v) => Some(v.into()),
            Self::Int(v) => Some(v.into()),
            Self::BigInt(v) => Some(v),
            _ => None,
        }
    }
}

impl Value {
    /// The value as a bound query parameter. `Null` becomes an untyped text `NULL`.
    pub(crate) fn to_sea(&self) -> sea_orm::Value {
        match self {
            Self::Null => sea_orm::Value::String(None),
            Self::Bool(v) => (*v).into(),
            Self::SmallInt(v) => (*v).into(),
            Self::Int(v) => (*v).into(),
            Self::BigInt(v) => (*v).into(),
            Self::Decimal(v) => (*v).into(),
            Self::Float(v) => (*v).into(),
            Self::Double(v) => (*v).into(),
            Self::Text(v) => v.clone().into(),
            Self::Date(v) => (*v).into(),
            Self::Timestamp(v) => (*v).into(),
            Self::Uuid(v) => (*v).into(),
            Self::Json(v) => v.clone().into(),
            Self::Bytes(v) => v.clone().into(),
        }
    }
}

macro_rules! from_value {
    ($($ty:ty => $variant:ident),* $(,)?) => {
        $(impl From<$ty> for Value {
            fn from(v: $ty) -> Self {
                Self::$variant(v)
            }
        })*
    };
}

from_value! {
    bool => Bool, i16 => SmallInt, i32 => Int, i64 => BigInt, Decimal => Decimal,
    f32 => Float, f64 => Double, String => Text, NaiveDate => Date,
    DateTime<Utc> => Timestamp, Uuid => Uuid, serde_json::Value => Json, Vec<u8> => Bytes,
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Self::Text(v.to_owned())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Self::Null, Into::into)
    }
}

/// A Rust type a non-null [`Value`] converts to.
pub trait FromValue: Sized {
    /// `None` if the value has a different type.
    fn from_value(value: &Value) -> Option<Self>;
}

macro_rules! from_value_back {
    ($($ty:ty => $variant:ident),* $(,)?) => {
        $(impl FromValue for $ty {
            fn from_value(value: &Value) -> Option<Self> {
                match value {
                    Value::$variant(v) => Some(v.clone()),
                    _ => None,
                }
            }
        })*
    };
}

from_value_back! {
    bool => Bool, i16 => SmallInt, i32 => Int, i64 => BigInt, Decimal => Decimal,
    f32 => Float, f64 => Double, String => Text, NaiveDate => Date,
    DateTime<Utc> => Timestamp, Uuid => Uuid, serde_json::Value => Json, Vec<u8> => Bytes,
}
