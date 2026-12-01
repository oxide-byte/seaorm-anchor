//! Runtime layer over SeaORM for logical anchor entities.
//!
//! Application code reads an entity (`Vessel`) with its fields, filters and ordering. It never
//! names an attribute, knot or tie table, and never writes a join. A [`Catalog`] holds the
//! model and its physical plan, an [`Entity`] starts a [`Select`], and each query joins only
//! the attribute tables behind the fields it uses.
//!
//! Missing values are [`Value::Null`] (`None` through the typed getters), knot values are
//! read as labels and map to Rust enums through [`KnotEnum`], and errors name entities and
//! fields ([`ReadError`], [`WriteError`]). Reads return the latest state, time travel arrives in
//! Step 13.
//!
//! Writes ([`Insert`], [`Update`], [`Close`], [`Purge`]) are one transaction each. Historized
//! fields keep a validity interval per value, and [`history`] holds the rules for backdated
//! writes as pure functions.
//!
//! Ties are navigation ([`Navigation`], [`Select::with_related`]) or handled by role name
//! ([`Tie`], [`Link`], [`Unlink`], [`TieQuery`]).
//!
//! ```ignore
//! let catalog = Catalog::new(model, AnchorNaming)?;
//! let vessels = catalog
//!     .entity("Vessel")?
//!     .find()
//!     .filter(Filter::eq("vessel_type", "Trawler"))
//!     .order_by_asc("name")
//!     .limit(20)
//!     .all(&db)
//!     .await?;
//! ```
mod catalog;
mod coerce;
mod error;
mod filter;
pub mod history;
mod navigate;
mod row;
mod select;
mod temporal;
mod tie;
mod typed;
mod value;
mod write;

pub use catalog::{Catalog, Entity, Field, ID_FIELD};
pub use error::{CatalogError, ReadError, WriteError};
pub use filter::{Filter, Op};
pub use navigate::{Navigation, WithRelated};
pub use row::{FromRow, KnotEnum, Row};
pub use select::Select;
pub use temporal::{Change, Changes, History, Versioned};
pub use tie::{Link, LinkRow, RoleInfo, Tie, TieQuery, Unlink};
pub use typed::{AnchorId, Column, LogicalEntity, TypedChanges, TypedHistory, TypedSelect};
pub use value::{FromValue, Value};
pub use write::{Close, Insert, Purge, PurgeReport, Update, WriteReport};
