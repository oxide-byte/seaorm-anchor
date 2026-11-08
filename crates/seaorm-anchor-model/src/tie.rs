use crate::ident::{Descriptor, Mnemonic};
use serde::{Deserialize, Serialize};

/// What a tie role points at.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoleTarget {
    /// An anchor, by mnemonic.
    Anchor(Mnemonic),
    /// A knot, by mnemonic (a knotted role).
    Knot(Mnemonic),
}

impl RoleTarget {
    /// The mnemonic of the target.
    pub fn mnemonic(&self) -> &Mnemonic {
        match self {
            Self::Anchor(m) | Self::Knot(m) => m,
        }
    }
}

/// One participant of a tie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    /// The anchor or knot playing the role.
    pub target: RoleTarget,
    /// Role name. Required when the same target plays more than one role in the tie.
    pub name: Option<Descriptor>,
    /// Identifier roles together make a tie row unique (the "at most one" side).
    pub identifier: bool,
    /// Logical navigation created on the role's anchor (`vessel.home_port()`).
    /// Only allowed on anchor roles.
    pub navigates: Option<Descriptor>,
}

/// A relationship between anchors (and optionally knots).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tie {
    /// Tie descriptor, unique among ties (`isHomePortOf`).
    pub descriptor: Descriptor,
    /// Whether the relationship keeps history.
    pub historized: bool,
    /// Roles in declared order. The order is significant for naming.
    pub roles: Vec<Role>,
}

impl Tie {
    /// Start building a static tie.
    pub fn builder(descriptor: &str) -> TieBuilder {
        TieBuilder {
            descriptor: descriptor.into(),
            historized: false,
            roles: Vec::new(),
        }
    }
}

/// Builder for a [`Tie`]. Errors are reported by [`ModelBuilder::build`](crate::ModelBuilder::build).
#[derive(Clone, Debug)]
pub struct TieBuilder {
    pub(crate) descriptor: String,
    pub(crate) historized: bool,
    pub(crate) roles: Vec<RoleBuilder>,
}

impl TieBuilder {
    /// Keep history for this tie.
    pub fn historized(mut self) -> Self {
        self.historized = true;
        self
    }

    /// Add a role.
    pub fn role(mut self, role: RoleBuilder) -> Self {
        self.roles.push(role);
        self
    }
}

/// Builder for a [`Role`].
#[derive(Clone, Debug)]
pub struct RoleBuilder {
    pub(crate) knot: bool,
    pub(crate) target: String,
    pub(crate) name: Option<String>,
    pub(crate) identifier: bool,
    pub(crate) navigates: Option<String>,
}

impl Role {
    /// A role played by an anchor.
    pub fn anchor(mnemonic: &str) -> RoleBuilder {
        RoleBuilder {
            knot: false,
            target: mnemonic.into(),
            name: None,
            identifier: false,
            navigates: None,
        }
    }

    /// A role played by a knot.
    pub fn knot(mnemonic: &str) -> RoleBuilder {
        RoleBuilder {
            knot: true,
            target: mnemonic.into(),
            name: None,
            identifier: false,
            navigates: None,
        }
    }
}

impl RoleBuilder {
    /// Name the role, needed when a target plays two roles in one tie.
    pub fn named(mut self, name: &str) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Mark the role as part of the tie's identifier.
    pub fn identifier(mut self) -> Self {
        self.identifier = true;
        self
    }

    /// Create a navigation with this name on the role's anchor.
    pub fn navigates(mut self, name: &str) -> Self {
        self.navigates = Some(name.into());
        self
    }
}
