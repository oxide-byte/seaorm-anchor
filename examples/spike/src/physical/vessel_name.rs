use sea_orm::entity::prelude::*;

/// `valid_during` is carried as the Postgres text form of the range (`[from,to)`), cast on
/// select and on save, because `sea-query-sqlx` 0.9.1 cannot bind `Value::Range`.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(schema_name = "spike", table_name = "vs_nam_vessel_name")]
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
