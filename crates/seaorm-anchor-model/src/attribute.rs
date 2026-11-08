use crate::datatype::DataType;
use crate::ident::{Descriptor, Mnemonic};
use serde::{Deserialize, Serialize};

/// Whether an attribute keeps history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttributeKind {
    /// One value, never changes after it is written.
    Static,
    /// Every change is kept with a valid-time interval.
    Historized,
}

/// What an attribute stores.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttributeValue {
    /// A plain value of this type.
    Data(DataType),
    /// A reference to a knot by mnemonic.
    Knot(Mnemonic),
}

/// One property of an anchor, stored in its own table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attribute {
    /// Mnemonic, unique within its anchor.
    pub mnemonic: Mnemonic,
    /// Descriptor, unique within its anchor. Also the logical field name.
    pub descriptor: Descriptor,
    /// Static or historized.
    pub kind: AttributeKind,
    /// Plain value or knot reference.
    pub value: AttributeValue,
    /// `true` if the logical field is not an `Option`.
    pub required: bool,
}

impl Attribute {
    /// A static attribute holding a plain value.
    pub fn stat(mnemonic: &str, descriptor: &str, ty: DataType) -> AttributeBuilder {
        AttributeBuilder::new(
            mnemonic,
            descriptor,
            AttributeKind::Static,
            BuilderValue::Data(ty),
        )
    }

    /// A historized attribute holding a plain value.
    pub fn historized(mnemonic: &str, descriptor: &str, ty: DataType) -> AttributeBuilder {
        AttributeBuilder::new(
            mnemonic,
            descriptor,
            AttributeKind::Historized,
            BuilderValue::Data(ty),
        )
    }

    /// A static attribute that references a knot.
    pub fn stat_knot(mnemonic: &str, descriptor: &str, knot: &str) -> AttributeBuilder {
        AttributeBuilder::new(
            mnemonic,
            descriptor,
            AttributeKind::Static,
            BuilderValue::Knot(knot.into()),
        )
    }

    /// A historized attribute that references a knot.
    pub fn historized_knot(mnemonic: &str, descriptor: &str, knot: &str) -> AttributeBuilder {
        AttributeBuilder::new(
            mnemonic,
            descriptor,
            AttributeKind::Historized,
            BuilderValue::Knot(knot.into()),
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) enum BuilderValue {
    Data(DataType),
    Knot(String),
}

/// Builder for an [`Attribute`]. Optional by default, call [`required`](Self::required) otherwise.
#[derive(Clone, Debug)]
pub struct AttributeBuilder {
    pub(crate) mnemonic: String,
    pub(crate) descriptor: String,
    pub(crate) kind: AttributeKind,
    pub(crate) value: BuilderValue,
    pub(crate) required: bool,
}

impl AttributeBuilder {
    fn new(mnemonic: &str, descriptor: &str, kind: AttributeKind, value: BuilderValue) -> Self {
        Self {
            mnemonic: mnemonic.into(),
            descriptor: descriptor.into(),
            kind,
            value,
            required: false,
        }
    }

    /// The logical field is not an `Option`.
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
}
