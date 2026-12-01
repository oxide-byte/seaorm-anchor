//! The escape hatch: a generated table used as a plain SeaORM entity.
//!
//! This is opt-in and advanced. The normal API never needs it. The table and column names are
//! the ones the naming strategy produces (`vs_nam_vessel_name`: vessel, attribute `NAM`, name).
//! Unqualified names resolve through the connection's `search_path`, see [`crate::connect`].
use sea_orm::entity::prelude::*;

/// Every name a vessel has had, one row each.
pub mod vessel_name {
    use super::*;

    /// `valid_during` is carried as the text form of the range (`[from,to)`): `sea-query-sqlx`
    /// 0.9.1 cannot bind range values, so the column is cast on select and on save.
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
    #[sea_orm(table_name = "vs_nam_vessel_name")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub vs_id: i64,
        pub value: String,
        #[sea_orm(
            primary_key,
            auto_increment = false,
            column_type = "custom(\"tstzrange\")",
            select_as = "text",
            save_as = "tstzrange"
        )]
        pub valid_during: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}
