use sea_orm::DbErr;
use seaorm_anchor_postgres::PlanError;

/// Why a [`Catalog`](crate::Catalog) could not be built.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CatalogError {
    /// The model could not be planned.
    #[error(transparent)]
    Plan(#[from] PlanError),
    /// An attribute uses a name the runtime reserves for the entity key.
    #[error("{entity}: the field name {field:?} is reserved for the entity key")]
    ReservedField {
        /// The entity.
        entity: String,
        /// The field name.
        field: String,
    },
}

/// Why a read failed. Messages name entities and fields, never tables.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReadError {
    /// No entity has this name or mnemonic.
    #[error("unknown entity {name:?}, known entities: {}", known.join(", "))]
    UnknownEntity {
        /// What was asked for.
        name: String,
        /// The entities that exist.
        known: Vec<String>,
    },
    /// The entity has no such field.
    #[error("{entity} has no field {field:?}, its fields are: {}", known.join(", "))]
    UnknownField {
        /// The entity.
        entity: String,
        /// What was asked for.
        field: String,
        /// The fields that exist.
        known: Vec<String>,
    },
    /// A value does not fit the field's type.
    #[error("{entity}.{field} holds {expected}, but the value is {found}")]
    TypeMismatch {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
        /// The field's type.
        expected: String,
        /// The value's type.
        found: &'static str,
    },
    /// A filter compares a field with a knot label the knot does not have.
    #[error("{entity}.{field} has no value {value:?}, its values are: {}", allowed.join(", "))]
    UnknownKnotValue {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
        /// The label that was used.
        value: String,
        /// The labels the knot has.
        allowed: Vec<String>,
    },
    /// A comparison with `NULL`, which never matches. Use `is_null`.
    #[error("{entity}.{field}: comparing with NULL never matches, use is_null or is_not_null")]
    NullComparison {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
    },
    /// `like` on a field that is not text.
    #[error("{entity}.{field} is not text, so it cannot be matched with like")]
    NotText {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
    },
    /// A row value was read that the query did not select.
    #[error("{entity}.{field} was not selected")]
    NotSelected {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
    },
    /// A knotted field holds a label that the Rust enum does not know.
    #[error("{entity}.{field} holds {label:?}, which the Rust type does not have")]
    UnknownLabel {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
        /// The label read from the database.
        label: String,
    },
    /// The database failed.
    #[error("reading {entity} failed: {source}")]
    Database {
        /// The entity.
        entity: String,
        /// The underlying error.
        source: DbErr,
    },
    /// A column could not be decoded as the field's type.
    #[error("{entity}.{field} could not be read: {source}")]
    Decode {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
        /// The underlying error.
        source: DbErr,
    },
}
