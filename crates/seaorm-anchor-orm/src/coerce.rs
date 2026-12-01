use crate::catalog::Entity;
use crate::error::ReadError;
use crate::value::Value;
use rust_decimal::Decimal;
use seaorm_anchor_model::{DataType, RoleTarget};
use seaorm_anchor_postgres::{ReadColumn, ReadType};

fn mismatch(entity: &str, field: &str, expected: &str, v: &Value) -> ReadError {
    ReadError::TypeMismatch {
        entity: entity.to_owned(),
        field: field.to_owned(),
        expected: expected.to_owned(),
        found: v.type_name(),
    }
}

fn int(
    entity: &str,
    field: &str,
    v: &Value,
    lo: i64,
    hi: i64,
    name: &str,
) -> Result<i64, ReadError> {
    match v.as_i64() {
        Some(n) if (lo..=hi).contains(&n) => Ok(n),
        _ => Err(mismatch(entity, field, name, v)),
    }
}

/// The entity key: any integer.
pub(crate) fn coerce_key(entity: &str, field: &str, v: &Value) -> Result<Value, ReadError> {
    Ok(int(
        entity,
        field,
        v,
        i64::MIN,
        i64::MAX,
        "the entity key (a bigint)",
    )?
    .into())
}

/// Check a non-null `v` against a field's type and convert it for binding. Knot fields take
/// their text label and are checked against the knot's labels. Integers fit any integer
/// field if they are in range.
pub(crate) fn coerce_column(
    entity: &Entity<'_>,
    field: &str,
    c: &ReadColumn,
    v: &Value,
) -> Result<Value, ReadError> {
    let name = entity.name();
    match &c.read_type {
        ReadType::Knot(m) => {
            let Value::Text(label) = v else {
                return Err(mismatch(name, field, "a knot label (text)", v));
            };
            let allowed = entity.catalog_knot(m);
            if !allowed.contains(label) {
                return Err(ReadError::UnknownKnotValue {
                    entity: name.to_owned(),
                    field: field.to_owned(),
                    value: label.clone(),
                    allowed,
                });
            }
            Ok(Value::Text(label.clone()))
        }
        ReadType::Reference(RoleTarget::Anchor(_)) => Ok(Value::BigInt(int(
            name,
            field,
            v,
            i64::MIN,
            i64::MAX,
            "a reference (bigint)",
        )?)),
        ReadType::Reference(RoleTarget::Knot(_)) => Ok(Value::SmallInt(
            i16::try_from(int(
                name,
                field,
                v,
                i16::MIN.into(),
                i16::MAX.into(),
                "a knot key (smallint)",
            )?)
            .expect("range checked"),
        )),
        ReadType::Data(t) => coerce_data(name, field, t, v),
        _ => Err(mismatch(name, field, "a supported field type", v)),
    }
}

fn coerce_data(entity: &str, field: &str, t: &DataType, v: &Value) -> Result<Value, ReadError> {
    let bad = |expected: &str| mismatch(entity, field, expected, v);
    let range = |lo: i64, hi: i64, name: &str| int(entity, field, v, lo, hi, name);
    Ok(match (t, v) {
        (DataType::Text | DataType::Custom(_), Value::Text(s)) => Value::Text(s.clone()),
        (DataType::Bool, Value::Bool(b)) => Value::Bool(*b),
        (DataType::SmallInt, _) => Value::SmallInt(
            i16::try_from(range(i16::MIN.into(), i16::MAX.into(), "a smallint")?)
                .expect("range checked"),
        ),
        (DataType::Int, _) => Value::Int(
            i32::try_from(range(i32::MIN.into(), i32::MAX.into(), "an integer")?)
                .expect("range checked"),
        ),
        (DataType::BigInt, _) => Value::BigInt(range(i64::MIN, i64::MAX, "a bigint")?),
        (DataType::Decimal { .. }, Value::Decimal(d)) => Value::Decimal(*d),
        (DataType::Decimal { .. }, _) => {
            Value::Decimal(Decimal::from(range(i64::MIN, i64::MAX, "a decimal")?))
        }
        (DataType::Float, Value::Float(f)) => Value::Float(*f),
        (DataType::Double, Value::Double(f)) => Value::Double(*f),
        (DataType::Double, Value::Float(f)) => Value::Double(f64::from(*f)),
        (DataType::Date, Value::Date(d)) => Value::Date(*d),
        (DataType::Timestamp, Value::Timestamp(t)) => Value::Timestamp(*t),
        (DataType::Uuid, Value::Uuid(u)) => Value::Uuid(*u),
        (DataType::Json, Value::Json(j)) => Value::Json(j.clone()),
        (DataType::Bytes, Value::Bytes(b)) => Value::Bytes(b.clone()),
        _ => return Err(bad(type_label(t))),
    })
}

fn type_label(t: &DataType) -> &'static str {
    match t {
        DataType::Text | DataType::Custom(_) => "text",
        DataType::Bool => "a boolean",
        DataType::SmallInt => "a smallint",
        DataType::Int => "an integer",
        DataType::BigInt => "a bigint",
        DataType::Decimal { .. } => "a decimal",
        DataType::Float => "a float",
        DataType::Double => "a double",
        DataType::Date => "a date",
        DataType::Timestamp => "a timestamp",
        DataType::Uuid => "a uuid",
        DataType::Json => "json",
        DataType::Bytes => "bytes",
        _ => "a supported type",
    }
}
