//! Anchor Modeling (6NF, temporal) for SeaORM: facade crate.
//!
//! Describe the domain with derive macros, build the model, plan the schema, then read and
//! write logical entities. Most code needs only [`prelude`].
//!
//! ```
//! use seaorm_anchor::prelude::*;
//!
//! #[derive(Knot, Clone, Copy, Debug, PartialEq)]
//! #[knot(mnemonic = "VTY", descriptor = "VesselType")]
//! enum VesselType {
//!     Trawler,
//!     PurseSeiner,
//! }
//!
//! #[derive(Anchor, Clone, Debug)]
//! #[anchor(mnemonic = "VS", descriptor = "Vessel")]
//! struct Vessel {
//!     id: AnchorId,
//!     #[attr(mnemonic = "NAM", historized)]
//!     name: String,
//!     #[attr(mnemonic = "TYP", knot = VesselType, historized)]
//!     vessel_type: VesselType,
//!     #[attr(mnemonic = "BLT", static)]
//!     year_built: Option<i16>,
//! }
//!
//! let model = AnchorModel::builder("maritime")
//!     .with_knot::<VesselType>()
//!     .with_anchor::<Vessel>()
//!     .build()
//!     .unwrap();
//! assert_eq!(model.anchors.len(), 1);
//! ```
pub use seaorm_anchor_macros::{Anchor, Knot, Tie};
pub use seaorm_anchor_migration as migration;
pub use seaorm_anchor_model as model;
pub use seaorm_anchor_orm as orm;
pub use seaorm_anchor_postgres as postgres;

/// What most applications import.
pub mod prelude {
    pub use crate::{Anchor, Knot, Tie};
    pub use seaorm_anchor_model::{
        AnchorDef, AnchorModel, AnchorNaming, DataType, KnotDef, NamingStrategy, ReadableNaming,
        TieDef,
    };
    pub use seaorm_anchor_orm::{
        AnchorId, Catalog, Column, Filter, FromRow, KnotEnum, LogicalEntity, ReadError, Row, Value,
        WriteError,
    };
}
