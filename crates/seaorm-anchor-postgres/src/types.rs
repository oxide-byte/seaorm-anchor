use seaorm_anchor_model::DataType;

/// Postgres type of an anchor key (ADR 0004).
pub const ANCHOR_KEY_TYPE: &str = "bigint";
/// Postgres type of a knot key (ADR 0004).
pub const KNOT_KEY_TYPE: &str = "smallint";
/// Postgres type of the valid-time column (ADR 0001).
pub const VALID_TIME_TYPE: &str = "tstzrange";

/// The Postgres type for a model type.
///
/// | Model | Postgres |
/// |---|---|
/// | `Text` | `text` |
/// | `Bool` | `boolean` |
/// | `SmallInt`, `Int`, `BigInt` | `smallint`, `integer`, `bigint` |
/// | `Decimal` | `numeric`, `numeric(p)`, `numeric(p,s)` |
/// | `Float`, `Double` | `real`, `double precision` |
/// | `Date` | `date` |
/// | `Timestamp` | `timestamptz` |
/// | `Uuid` | `uuid` |
/// | `Json` | `jsonb` |
/// | `Bytes` | `bytea` |
/// | `Custom(t)` | `t`, verbatim |
pub fn pg_type(ty: &DataType) -> String {
    match ty {
        DataType::Text => "text".into(),
        DataType::Bool => "boolean".into(),
        DataType::SmallInt => "smallint".into(),
        DataType::Int => "integer".into(),
        DataType::BigInt => "bigint".into(),
        DataType::Decimal { precision, scale } => match (precision, scale) {
            (Some(p), Some(s)) => format!("numeric({p},{s})"),
            (Some(p), None) => format!("numeric({p})"),
            _ => "numeric".into(),
        },
        DataType::Float => "real".into(),
        DataType::Double => "double precision".into(),
        DataType::Date => "date".into(),
        DataType::Timestamp => "timestamptz".into(),
        DataType::Uuid => "uuid".into(),
        DataType::Json => "jsonb".into(),
        DataType::Bytes => "bytea".into(),
        DataType::Custom(t) => t.trim().to_owned(),
        // `DataType` can grow. The crates of this workspace are released together, so a new
        // variant is mapped here before it can reach a user.
        other => unreachable!("no Postgres type for {other:?}"),
    }
}

/// Whether a plain B-tree index on a value of this type is useful and safe.
///
/// Large or opaque values (`jsonb`, `bytea`, custom types such as `point`) are not indexed:
/// they may have no B-tree operator class or exceed the index row size limit.
pub fn is_indexable(ty: &DataType) -> bool {
    !matches!(ty, DataType::Json | DataType::Bytes | DataType::Custom(_))
}

/// A custom type is copied into DDL, so it is limited to what a type name can contain.
pub(crate) fn custom_type_is_safe(t: &str) -> bool {
    !t.is_empty()
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || " _(),.[]\"".contains(c))
}
