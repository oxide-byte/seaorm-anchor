use crate::error::ReadError;
use crate::value::{FromValue, Value};

/// A Rust enum for the values of a knot.
///
/// Implement it by hand for now. The derive macro arrives with Step 12.
pub trait KnotEnum: Sized {
    /// The enum value for a label stored in the knot, or `None` if it has none.
    fn from_label(label: &str) -> Option<Self>;
    /// The label stored in the knot.
    fn label(&self) -> &'static str;
}

/// A Rust struct that is built from a logical row.
///
/// [`FIELDS`](FromRow::FIELDS) names the fields it needs. `Select::all_as` selects exactly
/// those, so only the attribute tables behind them are read.
pub trait FromRow: Sized {
    /// Logical field names this type reads. The key is always available as [`Row::id`].
    const FIELDS: &'static [&'static str];
    /// Build the value from a row that has at least [`FIELDS`](FromRow::FIELDS).
    fn from_row(row: &Row) -> Result<Self, ReadError>;
}

/// One entity instance: its key and the selected fields.
///
/// A field with no stored value is [`Value::Null`], which the typed getters return as `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub(crate) entity: String,
    pub(crate) id: i64,
    pub(crate) fields: Vec<(String, Value)>,
}

impl Row {
    /// The entity's name.
    pub fn entity(&self) -> &str {
        &self.entity
    }

    /// The anchor key.
    pub fn id(&self) -> i64 {
        self.id
    }

    /// The selected fields in selection order.
    pub fn fields(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.fields.iter().map(|(n, v)| (n.as_str(), v))
    }

    /// The value of a selected field, or `None` if the query did not select it.
    pub fn get(&self, field: &str) -> Option<&Value> {
        self.fields.iter().find(|(n, _)| n == field).map(|(_, v)| v)
    }

    fn selected(&self, field: &str) -> Result<&Value, ReadError> {
        self.get(field).ok_or_else(|| ReadError::NotSelected {
            entity: self.entity.clone(),
            field: field.to_owned(),
        })
    }

    /// A field as a Rust type. `None` means no value is stored.
    pub fn value<T: FromValue>(&self, field: &str) -> Result<Option<T>, ReadError> {
        let v = self.selected(field)?;
        if v.is_null() {
            return Ok(None);
        }
        T::from_value(v)
            .map(Some)
            .ok_or_else(|| ReadError::TypeMismatch {
                entity: self.entity.clone(),
                field: field.to_owned(),
                expected: "a different type".into(),
                found: v.type_name(),
            })
    }

    /// A knotted field as a Rust enum. `None` means no value is stored.
    pub fn knot<T: KnotEnum>(&self, field: &str) -> Result<Option<T>, ReadError> {
        let Some(label) = self.value::<String>(field)? else {
            return Ok(None);
        };
        T::from_label(&label)
            .map(Some)
            .ok_or_else(|| ReadError::UnknownLabel {
                entity: self.entity.clone(),
                field: field.to_owned(),
                label,
            })
    }
}
