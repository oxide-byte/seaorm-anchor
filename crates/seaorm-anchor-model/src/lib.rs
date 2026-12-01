//! Backend-agnostic Anchor Model metamodel and validation.
//!
//! A model is built with the builders ([`AnchorModel::builder`]), which validate on
//! [`ModelBuilder::build`]. Nothing here depends on a database or on SeaORM.
//!
//! ```
//! use seaorm_anchor_model::*;
//!
//! let model = AnchorModel::builder("shop")
//!     .anchor(
//!         Anchor::builder("CU", "Customer")
//!             .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
//!             .attribute(Attribute::stat("BRN", "born_on", DataType::Date)),
//!     )
//!     .build()
//!     .unwrap();
//! assert_eq!(model.anchors.len(), 1);
//! ```
mod anchor;
mod attribute;
mod datatype;
mod defs;
mod ident;
mod knot;
mod model;
mod naming;
mod tie;
mod validate;
mod version;

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;

pub use anchor::{Anchor, AnchorBuilder};
pub use attribute::{Attribute, AttributeBuilder, AttributeKind, AttributeValue};
pub use datatype::DataType;
pub use defs::{AnchorDef, KnotDef, TieDef};
pub use ident::{Descriptor, IdentError, Mnemonic};
pub use knot::{Knot, KnotBuilder, KnotValue};
pub use model::{AnchorModel, ModelBuilder, ModelJsonError};
pub use naming::{
    AnchorNaming, MAX_IDENTIFIER_BYTES, METADATA_COLUMNS, NamedObject, Namer, NamingError,
    NamingErrors, NamingStrategy, ObjectKind, ReadableNaming, shorten,
};
pub use tie::{Role, RoleBuilder, RoleTarget, Tie, TieBuilder};
pub use validate::{ValidationError, ValidationErrors};
pub use version::Fingerprint;
