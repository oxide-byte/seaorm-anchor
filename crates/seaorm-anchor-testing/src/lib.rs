//! Real-database test support: one isolated Postgres schema per test.
//!
//! [`TestDb::new`] connects to `DATABASE_URL` (default
//! `postgres://anchor:anchor@localhost:$PGPORT/maritime` with `PGPORT` defaulting to 5432, see
//! `just db-up`), reserves a schema
//! name that no other test uses, and drops that schema when the value is dropped. Tests
//! need no shared state and can run in parallel.
//!
//! This crate does not depend on the DDL generator, so the crate under test can use it as a
//! dev-dependency. Typical use:
//!
//! ```ignore
//! let db = TestDb::new().await;
//! let model = db.rehome(maritime());
//! db.run(&plan(&model, AnchorNaming)?.statements()).await?;
//! ```
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbErr, RuntimeErr};
use seaorm_anchor_model::{AnchorModel, Descriptor};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::OnceCell;

/// Schema names of test databases start with this.
pub const SCHEMA_PREFIX: &str = "it_";

static COUNTER: AtomicU64 = AtomicU64::new(0);
static EXTENSIONS: OnceCell<()> = OnceCell::const_new();

/// The connection string of the test database: `DATABASE_URL`, or the default described in
/// the crate documentation.
pub fn database_url() -> String {
    std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        let port = std::env::var("PGPORT").unwrap_or_else(|_| "5432".into());
        format!("postgres://anchor:anchor@localhost:{port}/maritime")
    })
}

async fn connect() -> DatabaseConnection {
    let mut opts = ConnectOptions::new(database_url());
    opts.max_connections(2).sqlx_logging(false);
    Database::connect(opts)
        .await
        .expect("cannot connect to the test database (run `just db-up`)")
}

/// An isolated schema in the test database, dropped on `Drop`.
#[derive(Debug)]
pub struct TestDb {
    /// A connection owned by the test's runtime.
    pub conn: DatabaseConnection,
    schema: String,
}

impl TestDb {
    /// Connect and reserve a fresh schema name. The schema itself is created by the first
    /// statement that needs it, which for generated DDL is `create schema if not exists`.
    pub async fn new() -> Self {
        let conn = connect().await;
        // Created once per process so parallel tests do not race on `create extension`.
        EXTENSIONS
            .get_or_init(|| async {
                conn.execute_unprepared("create extension if not exists btree_gist")
                    .await
                    .expect("btree_gist is available");
            })
            .await;
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self {
            conn,
            schema: format!("{SCHEMA_PREFIX}{}_{n}", std::process::id()),
        }
    }

    /// The reserved schema name.
    pub fn schema(&self) -> &str {
        &self.schema
    }

    /// `model` with its schema replaced by this database's schema.
    pub fn rehome(&self, mut model: AnchorModel) -> AnchorModel {
        model.schema = Descriptor::new(&self.schema).expect("test schema names are valid");
        model
    }

    /// Run statements in order, stopping at the first error.
    pub async fn run(&self, statements: &[String]) -> Result<(), DbErr> {
        for s in statements {
            self.conn.execute_unprepared(s).await?;
        }
        Ok(())
    }

    /// Run one statement. The schema is not on the `search_path`; qualify names with
    /// [`schema`](Self::schema).
    pub async fn exec(&self, sql: &str) -> Result<(), DbErr> {
        self.conn.execute_unprepared(sql).await.map(|_| ())
    }

    /// The first column of the first row as `i64`.
    pub async fn scalar_i64(&self, sql: &str) -> i64 {
        self.conn
            .query_one_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Postgres,
                sql,
            ))
            .await
            .expect("query runs")
            .expect("query returns a row")
            .try_get_by_index(0)
            .expect("first column is an integer")
    }

    /// The first column of every row as text.
    pub async fn strings(&self, sql: &str) -> Vec<String> {
        self.conn
            .query_all_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Postgres,
                sql,
            ))
            .await
            .expect("query runs")
            .iter()
            .map(|r| r.try_get_by_index(0).expect("first column is text"))
            .collect()
    }

    /// Whether a schema exists, asked over a new connection.
    pub async fn schema_exists(name: &str) -> bool {
        let conn = connect().await;
        let row = conn
            .query_one_raw(sea_orm::Statement::from_string(
                sea_orm::DbBackend::Postgres,
                format!("select count(*) from pg_namespace where nspname = '{name}'"),
            ))
            .await
            .unwrap()
            .unwrap();
        row.try_get_by_index::<i64>(0).unwrap() > 0
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        // The test's runtime may be shutting down, so clean up on a thread with its own.
        let sql = format!("drop schema if exists {} cascade", self.schema);
        let _ = std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime");
            rt.block_on(async {
                if let Ok(conn) = Database::connect(ConnectOptions::new(database_url())).await {
                    let _ = conn.execute_unprepared(&sql).await;
                }
            });
        })
        .join();
    }
}

/// The SQLSTATE of a database error, for example `23P01` (exclusion violation), `23505`
/// (unique), `23503` (foreign key), `23514` (check) and `42P07` (duplicate table).
pub fn sqlstate(err: &DbErr) -> Option<String> {
    match err {
        DbErr::Exec(RuntimeErr::SqlxError(e)) | DbErr::Query(RuntimeErr::SqlxError(e)) => e
            .as_database_error()
            .and_then(|d| d.code().map(|c| c.to_string())),
        _ => None,
    }
}
