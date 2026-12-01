//! Physical planning and DDL generation for PostgreSQL.
//!
//! [`plan`] turns a validated [`AnchorModel`](seaorm_anchor_model::AnchorModel) into a
//! [`Plan`], a list of tables with their columns, constraints and indexes. [`Plan::to_sql`]
//! renders it. The plan is data, so later steps can diff and evolve it without parsing SQL.
//!
//! ```
//! use seaorm_anchor_model::*;
//!
//! let model = AnchorModel::builder("shop")
//!     .anchor(Anchor::builder("CU", "Customer").attribute(Attribute::stat("BRN", "born_on", DataType::Date)))
//!     .build()
//!     .unwrap();
//! let sql = seaorm_anchor_postgres::plan(&model, AnchorNaming).unwrap().to_sql();
//! assert!(sql.contains("create table shop.cu_customer"));
//! ```
mod build;
mod plan;
mod render;
mod types;

pub use build::{PlanError, plan};
pub use plan::{
    Check, Column, ForeignKey, Index, KnotLookup, NameClash, Plan, PrimaryKey, ReadColumn,
    ReadSource, ReadSurface, ReadType, Table, TableKind, TieRoleSurface, TieSurface, Unique,
};
pub use render::sql_literal;
pub use types::{ANCHOR_KEY_TYPE, KNOT_KEY_TYPE, VALID_TIME_TYPE, is_indexable, pg_type};
