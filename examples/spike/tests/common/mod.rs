//! Test infrastructure (not application code): connection and one-time schema reset.
#![allow(dead_code)]
use chrono::{DateTime, TimeZone, Utc};
use sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement};
use tokio::sync::OnceCell;

static SCHEMA_READY: OnceCell<()> = OnceCell::const_new();

fn url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://anchor:anchor@localhost:5432/maritime".into())
}

/// A connection owned by the calling test's runtime. The schema is reset once per test binary.
pub async fn db() -> DatabaseConnection {
    SCHEMA_READY
        .get_or_init(|| async {
            let db = Database::connect(&url())
                .await
                .expect("database (run `just db-up`)");
            db.execute_unprepared(include_str!("../../sql/schema.sql"))
                .await
                .expect("schema");
        })
        .await;
    Database::connect(&url()).await.expect("database")
}

pub fn year(y: i32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, 1, 1, 0, 0, 0).unwrap()
}

pub fn unique(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{prefix}-{nanos}-{}", N.fetch_add(1, Ordering::Relaxed))
}

/// `(open_rows, gaps, rows)` of a vessel's name history.
pub async fn name_history_invariants(db: &DatabaseConnection, id: i64) -> (i64, i64, i64) {
    let r = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "select count(*) filter (where upper_inf(valid_during)) as open, \
                    count(*) filter (where nxt is not null and upper(valid_during) is distinct from nxt) as gaps, \
                    count(*) as n \
             from (select valid_during, lead(lower(valid_during)) over (order by lower(valid_during)) as nxt \
                   from spike.vs_nam_vessel_name where vs_id = $1) s",
            [id.into()],
        ))
        .await
        .unwrap()
        .unwrap();
    (
        r.try_get("", "open").unwrap(),
        r.try_get("", "gaps").unwrap(),
        r.try_get("", "n").unwrap(),
    )
}

/// The name history as `(value, from_year, to_year_or_0_for_open)`, oldest first.
pub async fn name_history(db: &DatabaseConnection, id: i64) -> Vec<(String, i32, i32)> {
    db.query_all_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "select value, extract(year from lower(valid_during))::int as f, \
                coalesce(extract(year from upper(valid_during))::int, 0) as t \
         from spike.vs_nam_vessel_name where vs_id = $1 order by lower(valid_during)",
        [id.into()],
    ))
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.try_get("", "value").unwrap(),
            r.try_get("", "f").unwrap(),
            r.try_get("", "t").unwrap(),
        )
    })
    .collect()
}
