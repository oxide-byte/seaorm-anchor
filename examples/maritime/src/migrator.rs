//! The migrations: one version of the model so far. A later version would be added to the
//! list, and the migrator would evolve the schema by adding tables (see the migrations guide).
use crate::model::model;
use sea_orm_migration::prelude::*;
use seaorm_anchor::migration::{ModelVersion, migrations};
use seaorm_anchor::prelude::AnchorNaming;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        migrations(
            &AnchorNaming,
            vec![ModelVersion::new("m20261201_000001_maritime_v1", model())],
        )
        .expect("the model versions are valid")
    }

    fn migration_table_name() -> DynIden {
        Alias::new("seaql_migrations_maritime").into_iden()
    }
}
