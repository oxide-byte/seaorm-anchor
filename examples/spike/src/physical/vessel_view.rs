use sea_orm::entity::prelude::*;

/// Read-only entity over the generated latest view `lvs_vessel`.
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(schema_name = "spike", table_name = "lvs_vessel")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub vs_id: i64,
    pub name: Option<String>,
    pub year_built: Option<i32>,
    pub vessel_type: Option<String>,
    pub home_port_id: Option<i64>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
