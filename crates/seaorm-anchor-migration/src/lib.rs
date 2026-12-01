//! `sea-orm-migration` integration for seaorm-anchor.
//!
//! Evolution is add-only, as in Anchor Modeling: a new model version adds anchors, attributes,
//! knots, knot values and ties as new tables, and existing tables are never altered. The
//! generated views and functions of an anchor are replaced when its attributes or navigations
//! change, which touches no data.
//!
//! - [`diff`] compares two [`AnchorModel`](seaorm_anchor_model::AnchorModel)s and classifies
//!   each [`Change`].
//! - [`evolve`] and [`initial`] plan a migration as an [`Evolution`] of SQL [`Step`]s.
//!   Destructive or lossy changes need an explicit [`Force`], and renames, type changes and
//!   changed tie roles are always rejected, with an explanation.
//! - [`AnchorMigration`] and [`migrations`] plug evolutions into a `sea-orm-migration`
//!   `Migrator`.
//! - Every migration records the model and naming it deploys, see [`recorded`] and [`verify`].
mod diff;
mod evolve;
mod migration;
mod registry;

pub use diff::{Change, ChangeKind, Class, ForceKind, Target, diff};
pub use evolve::{Evolution, EvolveError, Force, Irreversible, Step, evolve, initial};
pub use migration::{
    AnchorMigration, DriftError, EvolveFromDatabaseError, ModelVersion, evolve_from_database,
    migrations, verify,
};
pub use registry::{REGISTRY_TABLE, Recorded, recorded};
