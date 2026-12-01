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
    /// No tie has this name.
    #[error("unknown tie {name:?}, known ties: {}", known.join(", "))]
    UnknownTie {
        /// What was asked for.
        name: String,
        /// The ties that exist.
        known: Vec<String>,
    },
    /// The tie has no role with this name.
    #[error("tie {tie} has no role {role:?}, its roles are: {}", known.join(", "))]
    UnknownRole {
        /// The tie.
        tie: String,
        /// What was asked for.
        role: String,
        /// The roles the tie has.
        known: Vec<String>,
    },
    /// The entity has no navigation with this name.
    #[error("{entity} has no navigation {name:?}, its navigations are: {}", known.join(", "))]
    UnknownNavigation {
        /// The entity.
        entity: String,
        /// What was asked for.
        name: String,
        /// The navigations the entity has.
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
    /// A history query that reads no historized field.
    #[error("{entity}: no historized field is read, so there is no history to reconstruct")]
    NoHistory {
        /// The entity.
        entity: String,
    },
    /// A strict `as_of` for an instant before the instance has any recorded history.
    #[error("{entity} {id} has no recorded history before {earliest}, asked for {at}")]
    BeforeHistory {
        /// The entity.
        entity: String,
        /// The instance key.
        id: i64,
        /// The instant that was asked for.
        at: String,
        /// The earliest recorded instant and the field that has it, or `nothing recorded`.
        earliest: String,
    },
    /// A struct field that is not an `Option` has no stored value.
    #[error("{entity}.{field} has no value, but the Rust field is not an Option")]
    MissingValue {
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

/// Why a write failed. Messages name entities and fields, never tables. A failed write leaves
/// no change behind: every operation runs in one transaction.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum WriteError {
    /// A field, value or knot label is not valid for the entity.
    #[error(transparent)]
    Field(#[from] ReadError),
    /// The entity key is generated, it cannot be set.
    #[error("{entity}.id is generated and cannot be set")]
    KeyIsGenerated {
        /// The entity.
        entity: String,
    },
    /// An insert without values for required fields.
    #[error("{entity} needs a value for: {}", fields.join(", "))]
    MissingRequired {
        /// The entity.
        entity: String,
        /// The required fields that were not given.
        fields: Vec<String>,
    },
    /// Removing the value of a required field.
    #[error("{entity}.{field} is required and cannot be cleared")]
    ClearRequired {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
    },
    /// A static field already has a different value, or its value was cleared. Static values
    /// are written once.
    #[error(
        "{entity}.{field} is static: it already holds {current} and cannot change to {attempted}"
    )]
    StaticChange {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
        /// The value it holds.
        current: String,
        /// The value that was attempted, `nothing` for a clear.
        attempted: String,
    },
    /// No instance with this key.
    #[error("{entity} {id} does not exist")]
    NotFound {
        /// The entity.
        entity: String,
        /// The key.
        id: i64,
    },
    /// A reference field points at an instance that does not exist.
    #[error("{entity}.{field} refers to something that does not exist")]
    ReferenceNotFound {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
    },
    /// Another writer changed the same history at the same time and this write lost. Retry.
    #[error("{entity}.{field} was changed concurrently, retry the write")]
    Conflict {
        /// The entity.
        entity: String,
        /// The field.
        field: String,
    },
    /// A link or unlink without a value for every role.
    #[error("tie {tie} needs a value for each role, missing: {}", roles.join(", "))]
    MissingRole {
        /// The tie.
        tie: String,
        /// The roles that were not given.
        roles: Vec<String>,
    },
    /// An unlink where the stored partner differs from the one given.
    #[error("tie {tie}: these are not linked at that time: {detail}")]
    NotLinked {
        /// The tie.
        tie: String,
        /// What was found instead.
        detail: String,
    },
    /// A static tie is written once, like a static field. It cannot change or be unlinked.
    #[error("tie {tie} is static: a link cannot change or be removed")]
    StaticTie {
        /// The tie.
        tie: String,
    },
    /// The database failed.
    #[error("writing {entity} failed: {source}")]
    Database {
        /// The entity.
        entity: String,
        /// The underlying error.
        source: DbErr,
    },
}
