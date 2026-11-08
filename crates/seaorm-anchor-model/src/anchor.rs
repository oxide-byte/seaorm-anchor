use crate::attribute::{Attribute, AttributeBuilder};
use crate::ident::{Descriptor, Mnemonic};
use serde::{Deserialize, Serialize};

/// One logical entity: an identity plus its attributes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    /// Anchor mnemonic, unique among all anchors and knots.
    pub mnemonic: Mnemonic,
    /// Anchor descriptor, unique among anchors.
    pub descriptor: Descriptor,
    /// Attributes in declaration order.
    pub attributes: Vec<Attribute>,
}

impl Anchor {
    /// Start building an anchor.
    pub fn builder(mnemonic: &str, descriptor: &str) -> AnchorBuilder {
        AnchorBuilder {
            mnemonic: mnemonic.into(),
            descriptor: descriptor.into(),
            attributes: Vec::new(),
        }
    }
}

/// Builder for an [`Anchor`]. Errors are reported by [`ModelBuilder::build`](crate::ModelBuilder::build).
#[derive(Clone, Debug)]
pub struct AnchorBuilder {
    pub(crate) mnemonic: String,
    pub(crate) descriptor: String,
    pub(crate) attributes: Vec<AttributeBuilder>,
}

impl AnchorBuilder {
    /// Add an attribute.
    pub fn attribute(mut self, attribute: AttributeBuilder) -> Self {
        self.attributes.push(attribute);
        self
    }
}
