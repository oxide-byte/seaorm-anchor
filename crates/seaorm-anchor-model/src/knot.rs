use crate::ident::{Descriptor, Mnemonic};
use serde::{Deserialize, Serialize};

/// One value of a knot, stored as a row of the knot table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnotValue {
    /// Key stored in referencing attributes and ties (a `smallint`, ADR 0004).
    pub id: i16,
    /// The value, for example `Trawler`.
    pub value: String,
}

/// A small, immutable lookup type referenced by attributes and tie roles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Knot {
    /// Knot mnemonic, unique among all anchors and knots.
    pub mnemonic: Mnemonic,
    /// Knot descriptor, unique among knots.
    pub descriptor: Descriptor,
    /// The seeded values. At least one, with unique ids and values.
    pub values: Vec<KnotValue>,
}

impl Knot {
    /// Start building a knot.
    pub fn builder(mnemonic: &str, descriptor: &str) -> KnotBuilder {
        KnotBuilder {
            mnemonic: mnemonic.into(),
            descriptor: descriptor.into(),
            values: Vec::new(),
        }
    }
}

/// Builder for a [`Knot`]. Errors are reported by [`ModelBuilder::build`](crate::ModelBuilder::build).
#[derive(Clone, Debug)]
pub struct KnotBuilder {
    pub(crate) mnemonic: String,
    pub(crate) descriptor: String,
    pub(crate) values: Vec<(i16, String)>,
}

impl KnotBuilder {
    /// Add a value with an explicit id.
    pub fn value(mut self, id: i16, value: &str) -> Self {
        self.values.push((id, value.into()));
        self
    }

    /// Add values numbered from 1 in the given order, continuing after existing ids.
    pub fn values<'a>(mut self, values: impl IntoIterator<Item = &'a str>) -> Self {
        let mut next = self
            .values
            .iter()
            .map(|(id, _)| *id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        for v in values {
            self.values.push((next, v.into()));
            next = next.saturating_add(1);
        }
        self
    }
}
