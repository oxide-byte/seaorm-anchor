//! The maritime example: a model, its migrations, historical data and the scenarios.
//!
//! Run it with `just run` (see `examples/justfile`), or step by step: `just migrate`,
//! `just seed`, then `cargo run -p maritime`.
#![allow(missing_docs)]
pub mod migrator;
pub mod model;
pub mod physical;
pub mod scenarios;
pub mod seed;

use sea_orm::{ConnectOptions, Database, DatabaseConnection, DbErr};

/// The database URL: `DATABASE_URL`, or the example database on `PGPORT` (default 5432).
pub fn database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        let port = std::env::var("PGPORT").unwrap_or_else(|_| "5432".into());
        format!("postgres://anchor:anchor@localhost:{port}/maritime")
    })
}

/// Connect with `schema` on the `search_path`, which the physical entities rely on. `public`
/// stays on it, so the migration bookkeeping works before the schema exists.
pub async fn connect(url: &str, schema: &str) -> Result<DatabaseConnection, DbErr> {
    let mut options = ConnectOptions::new(url);
    options
        .set_schema_search_path(format!("{schema},public"))
        .sqlx_logging(false);
    Database::connect(options).await
}
