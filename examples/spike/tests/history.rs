//! Write path and historization rules against the real database.
mod common;
use common::*;
use sea_orm::{ConnectionTrait, TransactionTrait};
use spike::write::{self, NewVessel, Outcome};

fn named(n: &str) -> NewVessel {
    NewVessel {
        name: Some(n.into()),
        ..Default::default()
    }
}

async fn vessel(db: &sea_orm::DatabaseConnection, name: &str, from: i32) -> i64 {
    write::create_vessel(db, &named(name), year(from))
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "needs database"]
async fn rename_closes_open_row_and_opens_new_one() {
    let db = db().await;
    let id = vessel(&db, "Kestrel", 1958).await;
    assert_eq!(
        write::rename(&db, id, "Silver Dawn", year(1974), true)
            .await
            .unwrap(),
        Outcome::Written
    );
    assert_eq!(
        name_history(&db, id).await,
        vec![
            ("Kestrel".into(), 1958, 1974),
            ("Silver Dawn".into(), 1974, 0)
        ]
    );
    assert_eq!(name_history_invariants(&db, id).await, (1, 0, 2));
}

#[tokio::test]
#[ignore = "needs database"]
async fn backdated_write_between_intervals_ends_where_next_starts() {
    let db = db().await;
    let id = vessel(&db, "A", 1960).await;
    write::rename(&db, id, "C", year(1980), true).await.unwrap();
    write::rename(&db, id, "B", year(1970), true).await.unwrap();
    assert_eq!(
        name_history(&db, id).await,
        vec![
            ("A".into(), 1960, 1970),
            ("B".into(), 1970, 1980),
            ("C".into(), 1980, 0)
        ]
    );
    assert_eq!(name_history_invariants(&db, id).await, (1, 0, 3));
}

#[tokio::test]
#[ignore = "needs database"]
async fn backdated_write_before_first_interval() {
    let db = db().await;
    let id = vessel(&db, "B", 1970).await;
    write::rename(&db, id, "A", year(1960), true).await.unwrap();
    assert_eq!(
        name_history(&db, id).await,
        vec![("A".into(), 1960, 1970), ("B".into(), 1970, 0)]
    );
    assert_eq!(name_history_invariants(&db, id).await, (1, 0, 2));
}

#[tokio::test]
#[ignore = "needs database"]
async fn write_at_interval_start_replaces_that_interval() {
    let db = db().await;
    let id = vessel(&db, "A", 1960).await;
    write::rename(&db, id, "B", year(1970), true).await.unwrap();
    write::rename(&db, id, "B2", year(1970), true)
        .await
        .unwrap();
    assert_eq!(
        name_history(&db, id).await,
        vec![("A".into(), 1960, 1970), ("B2".into(), 1970, 0)]
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn identical_value_is_a_noop() {
    let db = db().await;
    let id = vessel(&db, "A", 1960).await;
    assert_eq!(
        write::rename(&db, id, "A", year(1990), true).await.unwrap(),
        Outcome::Noop
    );
    assert_eq!(name_history(&db, id).await, vec![("A".into(), 1960, 0)]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn database_rejects_overlapping_rows() {
    let db = db().await;
    let id = vessel(&db, "A", 1960).await;
    let err = db
        .execute_unprepared(&format!(
            "insert into spike.vs_nam_vessel_name (vs_id, value, valid_during) values ({id}, 'X', '[1965-01-01,1966-01-01)')"
        ))
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("pk_vs_nam_vessel_name"), "{err}");
    let err = db
        .execute_unprepared(&format!(
            "insert into spike.vs_nam_vessel_name (vs_id, value, valid_during) values ({id}, 'X', '[1990-01-01,)')"
        ))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("pk_vs_nam_vessel_name") || err.contains("ux_vs_nam_vessel_name_open"),
        "{err}"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn failed_create_rolls_back_everything() {
    use sea_orm::{DbBackend, Statement};
    let db = db().await;
    let txn = db.begin().await.unwrap();
    let id = write::create_vessel(&txn, &named("Ghost"), year(2000))
        .await
        .unwrap();
    // An unknown home port violates the foreign key after the anchor and name rows exist.
    assert!(
        write::rehome(&txn, id, -1, year(2000), false)
            .await
            .is_err()
    );
    drop(txn); // rollback
    let count = |table: &'static str| {
        let db = db.clone();
        async move {
            let sql = format!("select count(*) as n from spike.{table} where vs_id = $1");
            let row = db
                .query_one_raw(Statement::from_sql_and_values(
                    DbBackend::Postgres,
                    sql,
                    [id.into()],
                ))
                .await
                .unwrap()
                .unwrap();
            row.try_get::<i64>("", "n").unwrap()
        }
    };
    assert_eq!(count("vs_vessel").await, 0, "anchor row rolled back");
    assert_eq!(count("vs_nam_vessel_name").await, 0, "name row rolled back");
}

const WRITERS: i32 = 12;

async fn hammer(lock: bool) -> (usize, usize, (i64, i64, i64)) {
    let db = db().await;
    let id = vessel(&db, "start", 1900).await;
    let mut tasks = Vec::new();
    for i in 0..WRITERS {
        let db = db.clone();
        tasks.push(tokio::spawn(async move {
            let txn = db.begin().await.unwrap();
            let r = write::rename(&txn, id, &format!("n{i}"), year(1901 + i), lock).await;
            match r {
                Ok(_) => txn.commit().await.map(|_| ()).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            }
        }));
    }
    let (mut ok, mut failed) = (0, 0);
    for t in tasks {
        match t.await.unwrap() {
            Ok(()) => ok += 1,
            Err(e) => {
                assert!(
                    e.contains("pk_vs_nam_vessel_name") || e.contains("ux_vs_nam_vessel_name_open"),
                    "unexpected error: {e}"
                );
                failed += 1;
            }
        }
    }
    (ok, failed, name_history_invariants(&db, id).await)
}

#[tokio::test]
#[ignore = "needs database"]
async fn concurrent_writers_with_anchor_lock_all_succeed() {
    let (ok, failed, (open, gaps, rows)) = hammer(true).await;
    println!("with lock: ok={ok} failed={failed} open={open} gaps={gaps} rows={rows}");
    assert_eq!((ok, failed), (WRITERS as usize, 0));
    assert_eq!((open, gaps, rows), (1, 0, 1 + WRITERS as i64));
}

#[tokio::test]
#[ignore = "needs database"]
async fn concurrent_writers_without_lock_never_corrupt_history() {
    let (ok, failed, (open, gaps, rows)) = hammer(false).await;
    println!("without lock: ok={ok} failed={failed} open={open} gaps={gaps} rows={rows}");
    assert_eq!(open, 1, "exactly one open row");
    assert_eq!(gaps, 0, "no gaps");
    assert_eq!(rows as usize, 1 + ok);
}

#[tokio::test]
#[ignore = "needs database"]
async fn historized_tie_follows_the_same_rules() {
    use spike::logical::{Field, find_rewritten};
    let db = db().await;
    let grimsby = write::create_harbour(&db, &unique("Grimsby"), year(1900))
        .await
        .unwrap();
    let peterhead = write::create_harbour(&db, &unique("Peterhead"), year(1900))
        .await
        .unwrap();
    let new = NewVessel {
        name: Some(unique("Tie")),
        home_port: Some(grimsby),
        ..Default::default()
    };
    let id = write::create_vessel(&db, &new, year(1958)).await.unwrap();
    write::rehome(&db, id, peterhead, year(1979), true)
        .await
        .unwrap();
    assert_eq!(
        write::rehome(&db, id, peterhead, year(1990), true)
            .await
            .unwrap(),
        Outcome::Noop
    );
    let latest = find_rewritten(
        &db,
        &[Field::Name, Field::HomePort],
        Some(&spike::logical::Filter::NameEq(new.name.clone().unwrap())),
        false,
        5,
    )
    .await
    .unwrap();
    assert_eq!(latest[0].home_port_id, Some(peterhead));
    // A vessel has one home port at a time: a second open tie row is rejected by the database.
    let err = db
        .execute_unprepared(&format!("insert into spike.vs_is_home_port_of_hb (vs_id, hb_id, valid_during) values ({id}, {grimsby}, '[2000-01-01,)')"))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("pk_vs_is_home_port_of_hb") || err.contains("ux_vs_is_home_port_of_hb_open"),
        "{err}"
    );
}
