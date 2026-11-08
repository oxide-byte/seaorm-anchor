//! The write path against a real database. Run with `just test-integration`.
//!
//! Writes use the logical API only. Assertions that look at stored history read the physical
//! tables or the generated functions, because that is what is being verified.
use chrono::{DateTime, Duration, TimeZone, Utc};
use rust_decimal::Decimal;
use seaorm_anchor_model::AnchorNaming;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_orm::history::{self, Interval};
use seaorm_anchor_orm::{Catalog, Filter, ReadError, Value, WriteError};
use seaorm_anchor_testing::TestDb;
use std::sync::Arc;

fn day(n: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap() + Duration::days(n)
}

async fn setup() -> (TestDb, Catalog) {
    let db = TestDb::new().await;
    let catalog = Catalog::new(db.rehome(maritime()), AnchorNaming).unwrap();
    db.run(&catalog.plan().statements()).await.unwrap();
    (db, catalog)
}

/// A vessel with the two required fields.
async fn vessel(db: &TestDb, c: &Catalog, name: &str, from: i64) -> i64 {
    c.entity("Vessel")
        .unwrap()
        .insert()
        .set("name", name)
        .set("vessel_type", "Trawler")
        .valid_from(day(from))
        .exec(&db.conn)
        .await
        .unwrap()
}

/// Stored intervals of one table for a key, as `(value, from_day, to_day or None)`.
async fn rows(db: &TestDb, table: &str, key: &str, id: i64) -> Vec<(String, i64, Option<i64>)> {
    rows_of(db, table, key, "value", id).await
}

async fn rows_of(
    db: &TestDb,
    table: &str,
    key: &str,
    value: &str,
    id: i64,
) -> Vec<(String, i64, Option<i64>)> {
    let s = db.schema();
    let rows = db
        .conn
        .query_all_raw(sea_orm::Statement::from_string(
            sea_orm::DbBackend::Postgres,
            format!(
                "select {value}::text as v, lower(valid_during) as lo, upper(valid_during) as hi \
                 from {s}.{table} where {key} = {id} order by lo"
            ),
        ))
        .await
        .unwrap();
    let to_day = |t: DateTime<Utc>| (t - day(0)).num_days();
    use sea_orm::ConnectionTrait as _;
    rows.iter()
        .map(|r| {
            (
                r.try_get::<String>("", "v").unwrap(),
                to_day(r.try_get("", "lo").unwrap()),
                r.try_get::<Option<DateTime<Utc>>>("", "hi")
                    .unwrap()
                    .map(to_day),
            )
        })
        .collect()
}

async fn names(db: &TestDb, id: i64) -> Vec<(String, i64, Option<i64>)> {
    rows(db, "vs_nam_vessel_name", "vs_id", id).await
}

fn s(v: &str, from: i64, to: Option<i64>) -> (String, i64, Option<i64>) {
    (v.to_owned(), from, to)
}

async fn name_now(db: &TestDb, c: &Catalog, id: i64) -> Option<String> {
    c.entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["name"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap()
        .value("name")
        .unwrap()
}

#[tokio::test]
#[ignore = "needs database"]
async fn insert_creates_the_instance_and_its_values() {
    let (db, c) = setup().await;
    let harbour = c
        .entity("Harbour")
        .unwrap()
        .insert()
        .set("name", "Grimsby")
        .set("locode", "GBGRY")
        .set("depth_m", Decimal::new(85, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let id = c
        .entity("Vessel")
        .unwrap()
        .insert()
        .set("name", "Kestrel")
        .set("vessel_type", "Purse seiner")
        .set("year_built", 1958)
        .set("length_m", 48)
        .set("home_port_id", harbour)
        .exec(&db.conn)
        .await
        .unwrap();

    let row = c
        .entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.value::<String>("name").unwrap().as_deref(),
        Some("Kestrel")
    );
    assert_eq!(
        row.value::<String>("vessel_type").unwrap().as_deref(),
        Some("Purse seiner")
    );
    assert_eq!(row.value::<i16>("year_built").unwrap(), Some(1958));
    assert_eq!(
        row.value::<Decimal>("length_m").unwrap(),
        Some(Decimal::from(48))
    );
    assert_eq!(row.value::<i64>("home_port_id").unwrap(), Some(harbour));
    assert_eq!(
        row.value::<String>("flag").unwrap(),
        None,
        "no row for a field that was not given"
    );
    // Optional fields that were not given create no rows at all.
    assert!(
        rows(&db, "vs_flg_vessel_flag", "vs_id", id)
            .await
            .is_empty()
    );
    assert_eq!(names(&db, id).await.len(), 1);
}

#[tokio::test]
#[ignore = "needs database"]
async fn insert_validates_before_writing() {
    let (db, c) = setup().await;
    let vessel = c.entity("Vessel").unwrap();
    let count = || async { vessel.find().count(&db.conn).await.unwrap() };

    let err = vessel
        .insert()
        .set("name", "X")
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, WriteError::MissingRequired { fields, .. } if fields == &["name".to_owned(), "vessel_type".to_owned()][1..]),
        "{err}"
    );
    assert!(
        err.to_string()
            .contains("Vessel needs a value for: vessel_type"),
        "{err}"
    );
    let err = vessel.insert().exec(&db.conn).await.unwrap_err();
    assert!(err.to_string().contains("name, vessel_type"), "{err}");

    let err = vessel
        .insert()
        .set("name", "X")
        .set("vessel_type", "Submarine")
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("no value \"Submarine\""), "{err}");
    let err = vessel
        .insert()
        .set("nme", "X")
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(
        matches!(err, WriteError::Field(ReadError::UnknownField { .. })),
        "{err}"
    );
    let err = vessel
        .insert()
        .set("name", 5)
        .set("vessel_type", "Trawler")
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Vessel.name holds text"), "{err}");
    let err = vessel
        .insert()
        .set("id", 5i64)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::KeyIsGenerated { .. }), "{err}");
    assert_eq!(count().await, 0, "nothing was written");
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_failure_midway_rolls_everything_back() {
    let (db, c) = setup().await;
    let vessel = c.entity("Vessel").unwrap();
    let err = vessel
        .insert()
        .set("name", "Ghost")
        .set("vessel_type", "Trawler")
        .set("year_built", 1900)
        .set("home_port_id", 999i64)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(
        matches!(&err, WriteError::ReferenceNotFound { field, .. } if field == "home_port_id"),
        "{err}"
    );
    assert_eq!(
        err.to_string(),
        "Vessel.home_port_id refers to something that does not exist"
    );
    assert_eq!(vessel.find().count(&db.conn).await.unwrap(), 0);
    assert!(rows(&db, "vs_nam_vessel_name", "vs_id", 1).await.is_empty());
}

#[tokio::test]
#[ignore = "needs database"]
async fn update_closes_the_open_row_and_opens_a_new_one() {
    let (db, c) = setup().await;
    let id = vessel(&db, &c, "Kestrel", 0).await;
    let report = c
        .entity("Vessel")
        .unwrap()
        .update(id)
        .set("name", "Silver Dawn")
        .valid_from(day(100))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(report.written, ["name"]);
    assert_eq!(
        names(&db, id).await,
        [s("Kestrel", 0, Some(100)), s("Silver Dawn", 100, None)]
    );
    assert_eq!(name_now(&db, &c, id).await.as_deref(), Some("Silver Dawn"));
}

#[tokio::test]
#[ignore = "needs database"]
async fn an_unchanged_value_writes_nothing() {
    let (db, c) = setup().await;
    let id = vessel(&db, &c, "Kestrel", 0).await;
    let report = c
        .entity("Vessel")
        .unwrap()
        .update(id)
        .set("name", "Kestrel")
        .set("vessel_type", "Trawler")
        .set("flag", Value::Null)
        .valid_from(day(50))
        .exec(&db.conn)
        .await
        .unwrap();
    assert!(report.written.is_empty(), "{report:?}");
    assert_eq!(report.unchanged, ["name", "vessel_type", "flag"]);
    assert_eq!(names(&db, id).await, [s("Kestrel", 0, None)]);
    // Mentioning nothing is also fine.
    let report = c
        .entity("Vessel")
        .unwrap()
        .update(id)
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(report, seaorm_anchor_orm::WriteReport::default());
}

#[tokio::test]
#[ignore = "needs database"]
async fn backdated_writes_follow_the_interval_rules() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "B", 100).await;
    let set = |name: &'static str, at: i64| {
        let (db, v) = (&db, v);
        async move {
            v.update(id)
                .set("name", name)
                .valid_from(day(at))
                .exec(&db.conn)
                .await
                .unwrap()
        }
    };
    // Before the first interval: ends where the first starts.
    set("A", 10).await;
    assert_eq!(
        names(&db, id).await,
        [s("A", 10, Some(100)), s("B", 100, None)]
    );
    // Inside an interval: splits it, new one ends where the next starts.
    set("C", 50).await;
    assert_eq!(
        names(&db, id).await,
        [
            s("A", 10, Some(50)),
            s("C", 50, Some(100)),
            s("B", 100, None)
        ]
    );
    // At an interval's start: replaces it.
    set("D", 50).await;
    assert_eq!(
        names(&db, id).await,
        [
            s("A", 10, Some(50)),
            s("D", 50, Some(100)),
            s("B", 100, None)
        ]
    );
    // Equal to the next neighbour: merged, history records no change that is not one.
    set("B", 70).await;
    assert_eq!(
        names(&db, id).await,
        [s("A", 10, Some(50)), s("D", 50, Some(70)), s("B", 70, None)]
    );
    // Equal to the previous neighbour at the boundary: absorbed.
    set("D", 70).await;
    assert_eq!(
        names(&db, id).await,
        [s("A", 10, Some(50)), s("D", 50, None)]
    );
    // The value that already holds at the instant: nothing.
    assert!(set("D", 500).await.written.is_empty());
}

#[tokio::test]
#[ignore = "needs database"]
async fn the_generated_functions_agree_with_the_written_history() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    v.update(id)
        .set("name", "Silver Dawn")
        .valid_from(day(100))
        .exec(&db.conn)
        .await
        .unwrap();
    let s_ = db.schema();
    let at = |d: i64| {
        let ts = day(d).to_rfc3339();
        format!("select name from {s_}.pvs_vessel('{ts}') where vs_id = {id}")
    };
    assert_eq!(db.strings(&at(99)).await, ["Kestrel"]);
    assert_eq!(db.strings(&at(100)).await, ["Silver Dawn"]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn clearing_leaves_a_gap_and_required_fields_cannot_be_cleared() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    v.update(id)
        .set("flag", "GB")
        .valid_from(day(0))
        .exec(&db.conn)
        .await
        .unwrap();
    let report = v
        .update(id)
        .clear("flag")
        .valid_from(day(30))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(report.written, ["flag"]);
    assert_eq!(
        rows(&db, "vs_flg_vessel_flag", "vs_id", id).await,
        [s("GB", 0, Some(30))]
    );
    let row = v
        .find_by_id(id)
        .select(["flag"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert!(row.value::<String>("flag").unwrap().is_none());
    // A later value starts a new interval after the gap.
    v.update(id)
        .set("flag", "NO")
        .valid_from(day(60))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        rows(&db, "vs_flg_vessel_flag", "vs_id", id).await,
        [s("GB", 0, Some(30)), s("NO", 60, None)]
    );
    let err = v.update(id).clear("name").exec(&db.conn).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "Vessel.name is required and cannot be cleared"
    );
    // Setting a required field to NULL is the same as clearing it.
    let err = v
        .update(id)
        .set("name", Value::Null)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::ClearRequired { .. }));
}

#[tokio::test]
#[ignore = "needs database"]
async fn static_fields_are_written_once() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    // First value of a static field that has none: fine.
    let r = v
        .update(id)
        .set("year_built", 1958)
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(r.written, ["year_built"]);
    // The same value again: nothing.
    let r = v
        .update(id)
        .set("year_built", 1958i64)
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(r.unchanged, ["year_built"]);
    // A different value, or removing it: rejected with the logical names.
    let err = v
        .update(id)
        .set("year_built", 1960)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Vessel.year_built is static: it already holds 1958 and cannot change to 1960"
    );
    let err = v
        .update(id)
        .clear("year_built")
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("cannot change to nothing"),
        "{err}"
    );
    // A rejected field rolls back the others in the same update.
    let err = v
        .update(id)
        .set("name", "Other")
        .set("year_built", 1)
        .valid_from(day(5))
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::StaticChange { .. }));
    assert_eq!(names(&db, id).await, [s("Kestrel", 0, None)]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn to_one_ties_are_written_like_historized_fields() {
    let (db, c) = setup().await;
    let h = c.entity("Harbour").unwrap();
    let grimsby = h
        .insert()
        .set("name", "Grimsby")
        .exec(&db.conn)
        .await
        .unwrap();
    let peterhead = h
        .insert()
        .set("name", "Peterhead")
        .exec(&db.conn)
        .await
        .unwrap();
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    v.update(id)
        .set("home_port_id", grimsby)
        .valid_from(day(0))
        .exec(&db.conn)
        .await
        .unwrap();
    v.update(id)
        .set("home_port_id", peterhead)
        .valid_from(day(200))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        rows_of(&db, "vs_is_home_port_of_hb", "vs_id", "hb_id", id)
            .await
            .iter()
            .map(|r| (r.1, r.2))
            .collect::<Vec<_>>(),
        [(0, Some(200)), (200, None)]
    );
    let err = v
        .update(id)
        .set("home_port_id", 12345i64)
        .valid_from(day(300))
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::ReferenceNotFound { .. }), "{err}");
    let latest = v
        .find_by_id(id)
        .select(["home_port_id"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        latest.value::<i64>("home_port_id").unwrap(),
        Some(peterhead)
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn updating_a_missing_instance_is_reported() {
    let (db, c) = setup().await;
    let err = c
        .entity("Vessel")
        .unwrap()
        .update(77)
        .set("name", "X")
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert_eq!(err.to_string(), "Vessel 77 does not exist");
    let err = c
        .entity("Vessel")
        .unwrap()
        .close(77)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::NotFound { id: 77, .. }));
}

#[tokio::test]
#[ignore = "needs database"]
async fn close_ends_history_but_keeps_the_instance_and_its_past() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    v.update(id)
        .set("year_built", 1958)
        .set("flag", "GB")
        .valid_from(day(0))
        .exec(&db.conn)
        .await
        .unwrap();
    let report = v
        .close(id)
        .valid_from(day(500))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(report.written, ["flag", "name", "vessel_type"]);
    assert_eq!(names(&db, id).await, [s("Kestrel", 0, Some(500))]);
    // Static values and the instance remain, historized fields are gone from now on.
    let row = v.find_by_id(id).one(&db.conn).await.unwrap().unwrap();
    assert_eq!(row.value::<i16>("year_built").unwrap(), Some(1958));
    assert_eq!(row.value::<String>("name").unwrap(), None);
    // The past is still there.
    let ts = day(499).to_rfc3339();
    let sch = db.schema();
    assert_eq!(
        db.strings(&format!(
            "select name from {sch}.pvs_vessel('{ts}') where vs_id = {id}"
        ))
        .await,
        ["Kestrel"]
    );
    // Closing again changes nothing.
    assert!(
        v.close(id)
            .valid_from(day(600))
            .exec(&db.conn)
            .await
            .unwrap()
            .written
            .is_empty()
    );
    // A later write reopens the field.
    v.update(id)
        .set("name", "Phoenix")
        .valid_from(day(700))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        names(&db, id).await,
        [s("Kestrel", 0, Some(500)), s("Phoenix", 700, None)]
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn purge_removes_the_instance_and_everything_about_it() {
    let (db, c) = setup().await;
    let h = c.entity("Harbour").unwrap();
    let harbour = h
        .insert()
        .set("name", "Grimsby")
        .exec(&db.conn)
        .await
        .unwrap();
    let v = c.entity("Vessel").unwrap();
    let a = vessel(&db, &c, "Kestrel", 0).await;
    let b = vessel(&db, &c, "Aurora", 0).await;
    for id in [a, b] {
        v.update(id)
            .set("home_port_id", harbour)
            .set("year_built", 1970)
            .valid_from(day(0))
            .exec(&db.conn)
            .await
            .unwrap();
    }
    v.update(a)
        .set("name", "Silver Dawn")
        .valid_from(day(50))
        .exec(&db.conn)
        .await
        .unwrap();

    let report = v.purge(a).exec(&db.conn).await.unwrap();
    // Two names, the type, the year and the home port.
    assert_eq!(report.rows, 5);
    assert!(v.find_by_id(a).one(&db.conn).await.unwrap().is_none());
    assert!(names(&db, a).await.is_empty());
    assert_eq!(
        v.find().count(&db.conn).await.unwrap(),
        1,
        "the other vessel is untouched"
    );
    assert!(matches!(
        v.purge(a).exec(&db.conn).await.unwrap_err(),
        WriteError::NotFound { .. }
    ));

    // Purging a harbour also removes the home-port history that points at it.
    let report = h.purge(harbour).exec(&db.conn).await.unwrap();
    assert!(report.rows >= 2, "{report:?}");
    let row = v
        .find_by_id(b)
        .select(["home_port_id"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.value::<i64>("home_port_id").unwrap(), None);
}

#[tokio::test]
#[ignore = "needs database"]
async fn writes_join_a_surrounding_transaction() {
    use sea_orm::TransactionTrait;
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    let tx = db.conn.begin().await.unwrap();
    v.update(id)
        .set("name", "Rolled back")
        .valid_from(day(10))
        .exec(&tx)
        .await
        .unwrap();
    let during = v
        .find_by_id(id)
        .select(["name"])
        .one(&tx)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        during.value::<String>("name").unwrap().as_deref(),
        Some("Rolled back")
    );
    tx.rollback().await.unwrap();
    assert_eq!(name_now(&db, &c, id).await.as_deref(), Some("Kestrel"));
}

#[tokio::test]
#[ignore = "needs database"]
async fn insert_defaults_to_now() {
    let (db, c) = setup().await;
    let before = Utc::now() - Duration::seconds(1);
    let id = c
        .entity("Vessel")
        .unwrap()
        .insert()
        .set("name", "N")
        .set("vessel_type", "Ferry")
        .exec(&db.conn)
        .await
        .unwrap();
    let sch = db.schema();
    let n = db
        .scalar_i64(&format!(
            "select count(*) from {sch}.vs_nam_vessel_name where vs_id = {id} and lower(valid_during) between '{}' and now() and upper_inf(valid_during)",
            before.to_rfc3339()
        ))
        .await;
    assert_eq!(n, 1);
}

#[tokio::test]
#[ignore = "needs database"]
async fn concurrent_writers_to_one_instance_all_succeed() {
    let (db, c) = setup().await;
    let id = vessel(&db, &c, "Start", 0).await;
    let catalog = Arc::new(c);
    for round in 0..3i64 {
        let mut tasks = Vec::new();
        for i in 1..=12i64 {
            let (catalog, conn) = (Arc::clone(&catalog), db.conn.clone());
            tasks.push(tokio::spawn(async move {
                let at = day(1000 * (round + 1) + i * 10);
                catalog
                    .entity("Vessel")
                    .unwrap()
                    .update(id)
                    .set("name", format!("r{round}w{i}"))
                    .valid_from(at)
                    .exec(&conn)
                    .await
            }));
        }
        for t in tasks {
            t.await.unwrap().expect("a locked writer never loses");
        }
    }
    let history = names(&db, id).await;
    assert_eq!(history.len(), 1 + 36);
    assert_eq!(history.iter().filter(|r| r.2.is_none()).count(), 1);
    for w in history.windows(2) {
        assert_eq!(w[0].2, Some(w[1].1), "no gaps or overlaps");
    }
}

/// Random backdated writes against the database must leave exactly the history the pure
/// planner predicts. The database enforces no overlaps and one open row on the way.
#[tokio::test]
#[ignore = "needs database"]
async fn random_writes_match_the_interval_model() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let ids = [vessel(&db, &c, "a", 0).await, vessel(&db, &c, "b", 0).await];
    let mut oracle: [Vec<Interval<Value>>; 2] = [Vec::new(), Vec::new()];
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for step in 0..200 {
        let which = usize::try_from(next(2)).unwrap();
        let at = i64::try_from(next(40)).unwrap();
        let value = match next(5) {
            0 => None,
            n => Some(Value::Text(format!("f{}", n % 3))),
        };
        let update = match &value {
            None => v.update(ids[which]).clear("flag"),
            Some(Value::Text(l)) => v.update(ids[which]).set("flag", l.as_str()),
            Some(_) => unreachable!(),
        };
        update.valid_from(day(at)).exec(&db.conn).await.unwrap();

        let ops = history::plan_set(&oracle[which], day(at), value.as_ref());
        oracle[which] = history::apply(&oracle[which], &ops);
        let expected: Vec<_> = oracle[which]
            .iter()
            .map(|i| {
                let Value::Text(t) = &i.value else {
                    unreachable!()
                };
                (
                    t.clone(),
                    (i.from - day(0)).num_days(),
                    i.to.map(|t| (t - day(0)).num_days()),
                )
            })
            .collect();
        assert_eq!(
            rows(&db, "vs_flg_vessel_flag", "vs_id", ids[which]).await,
            expected,
            "step {step}"
        );
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn filters_see_the_new_value_after_a_write() {
    let (db, c) = setup().await;
    let v = c.entity("Vessel").unwrap();
    let id = vessel(&db, &c, "Kestrel", 0).await;
    v.update(id)
        .set("name", "Silver Dawn")
        .valid_from(day(10))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        v.find()
            .filter(Filter::eq("name", "Kestrel"))
            .count(&db.conn)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        v.find()
            .filter(Filter::eq("name", "Silver Dawn"))
            .count(&db.conn)
            .await
            .unwrap(),
        1
    );
}
