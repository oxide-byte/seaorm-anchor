//! Integration with `sea-orm-migration`.
use crate::evolve::{Evolution, EvolveError, Force, evolve, initial};
use crate::registry::recorded;
use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::ConnectionTrait;
use seaorm_anchor_model::{AnchorModel, Namer, NamingStrategy};

/// One migration of a `sea-orm-migration` `Migrator`: a planned [`Evolution`].
///
/// `up` runs its statements, `down` runs the inverse and fails with a clear message if a step
/// destroyed data. On Postgres the migrator wraps it in a transaction.
#[derive(Clone, Debug)]
pub struct AnchorMigration {
    name: String,
    evolution: Evolution,
}

impl AnchorMigration {
    /// A migration with this name (the migrator runs them in name order).
    pub fn new(name: impl Into<String>, evolution: Evolution) -> Self {
        Self {
            name: name.into(),
            evolution,
        }
    }

    /// The planned evolution, to inspect or print.
    pub fn evolution(&self) -> &Evolution {
        &self.evolution
    }
}

impl MigrationName for AnchorMigration {
    fn name(&self) -> &str {
        &self.name
    }
}

#[async_trait::async_trait]
impl MigrationTrait for AnchorMigration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        for stmt in self.evolution.up_sql() {
            db.execute_unprepared(&stmt).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let statements = self
            .evolution
            .down_sql()
            .map_err(|e| DbErr::Migration(e.to_string()))?;
        let db = manager.get_connection();
        for stmt in statements {
            db.execute_unprepared(&stmt).await?;
        }
        Ok(())
    }
}

/// One version of the model in a list of migrations.
#[derive(Clone, Debug)]
pub struct ModelVersion {
    /// The migration name, for example `m20261201_000002_maritime_v2`.
    pub name: String,
    /// The model at this version. Versions must increase.
    pub model: AnchorModel,
    /// Which destructive changes this version may contain.
    pub force: Force,
}

impl ModelVersion {
    /// A version that may only add things.
    pub fn new(name: impl Into<String>, model: AnchorModel) -> Self {
        Self {
            name: name.into(),
            model,
            force: Force::none(),
        }
    }

    /// Allow destructive changes in this version.
    #[must_use]
    pub fn force(mut self, force: Force) -> Self {
        self.force = force;
        self
    }
}

/// The migrations for a list of model versions: the first creates everything, each next one
/// evolves the previous model. Plug the result into `MigratorTrait::migrations`.
pub fn migrations(
    strategy: &dyn NamingStrategy,
    versions: Vec<ModelVersion>,
) -> Result<Vec<Box<dyn MigrationTrait>>, EvolveError> {
    let mut out: Vec<Box<dyn MigrationTrait>> = Vec::new();
    let mut previous: Option<&AnchorModel> = None;
    for v in &versions {
        let evolution = match previous {
            None => initial(&v.model, strategy)?,
            Some(old) => evolve(old, strategy, &v.model, strategy, &v.force)?,
        };
        out.push(Box::new(AnchorMigration::new(v.name.clone(), evolution)));
        previous = Some(&v.model);
    }
    Ok(out)
}

/// Why a database does not match a model.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DriftError {
    /// The database failed.
    #[error(transparent)]
    Database(#[from] DbErr),
    /// Nothing is deployed in the schema.
    #[error("no model is recorded in schema {0}, run the migrations first")]
    NotDeployed(String),
    /// The deployed model is not the one given.
    #[error(
        "the database holds model version {recorded} ({recorded_fingerprint}) but the code has version {code} ({code_fingerprint})"
    )]
    ModelDiffers {
        /// The recorded version.
        recorded: u32,
        /// The recorded fingerprint.
        recorded_fingerprint: String,
        /// The version in code.
        code: u32,
        /// The fingerprint in code.
        code_fingerprint: String,
    },
    /// The deployed naming is not the one given.
    #[error(
        "the database was created with naming {recorded:?}, but the code uses {code:?}, which would rename objects"
    )]
    NamingDiffers {
        /// The recorded strategy id.
        recorded: String,
        /// The strategy id in code.
        code: String,
    },
}

/// Check that the database holds exactly this model with this naming. Call it at startup to
/// catch a deployment that is behind or ahead of the code.
pub async fn verify(
    db: &impl ConnectionTrait,
    model: &AnchorModel,
    strategy: &dyn NamingStrategy,
) -> Result<(), DriftError> {
    let schema = model.schema.snake_case();
    let Some(r) = recorded(db, &schema).await? else {
        return Err(DriftError::NotDeployed(schema));
    };
    let code_naming = Namer::new(model, strategy)
        .map(|n| n.fingerprint().to_hex())
        .unwrap_or_default();
    let same_model = r.model_fingerprint == model.fingerprint().to_hex();
    if r.naming != strategy.id() || (same_model && r.naming_fingerprint != code_naming) {
        return Err(DriftError::NamingDiffers {
            recorded: r.naming,
            code: strategy.id().to_owned(),
        });
    }
    if !same_model {
        return Err(DriftError::ModelDiffers {
            recorded: r.version,
            recorded_fingerprint: r.model_fingerprint,
            code: model.version,
            code_fingerprint: model.fingerprint().to_hex(),
        });
    }
    Ok(())
}

/// Plan the migration from what the database holds to `new`, for tools that generate
/// migrations. The strategy is assumed to be the one the database was created with, and a
/// different one is reported as a naming change.
pub async fn evolve_from_database(
    db: &impl ConnectionTrait,
    new: &AnchorModel,
    strategy: &dyn NamingStrategy,
    force: &Force,
) -> Result<Evolution, EvolveFromDatabaseError> {
    let schema = new.schema.snake_case();
    let Some(r) = recorded(db, &schema).await? else {
        return Err(EvolveFromDatabaseError::Drift(DriftError::NotDeployed(
            schema,
        )));
    };
    let fp = Namer::new(&r.model, strategy)
        .map(|n| n.fingerprint().to_hex())
        .unwrap_or_default();
    if r.naming != strategy.id() || r.naming_fingerprint != fp {
        return Err(EvolveFromDatabaseError::Evolve(EvolveError::NamingChanged(
            format!(
                "the database was created with naming {:?}, the code uses {:?}",
                r.naming,
                strategy.id()
            ),
        )));
    }
    Ok(evolve(&r.model, strategy, new, strategy, force)?)
}

/// Why a migration could not be planned from the database.
#[derive(Debug, thiserror::Error)]
pub enum EvolveFromDatabaseError {
    /// The database could not be read, or holds nothing.
    #[error(transparent)]
    Drift(#[from] DriftError),
    /// The change cannot be migrated.
    #[error(transparent)]
    Evolve(#[from] EvolveError),
}

impl From<DbErr> for EvolveFromDatabaseError {
    fn from(e: DbErr) -> Self {
        Self::Drift(DriftError::Database(e))
    }
}
