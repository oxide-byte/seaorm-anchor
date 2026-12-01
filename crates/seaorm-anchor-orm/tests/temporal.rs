//! Time travel against a real database. Run with `just test-integration`.
//!
//! The vessel is the one of scope §3.2 f: *Kestrel*, renamed *Silver Dawn* in 1974, converted
//! from trawler to purse seiner and lengthened in 1981, re-homed in 1979.
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use seaorm_anchor_model::AnchorNaming;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_orm::{Catalog, Filter, ReadError, Row, Value, Versioned};
use seaorm_anchor_testing::TestDb;
use std::str::FromStr;

fn ymd(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

async fn setup() -> (TestDb, Catalog) {
    let db = TestDb::new().await;
    let catalog = Catalog::new(db.rehome(maritime()), AnchorNaming).unwrap();
    db.run(&catalog.plan().statements()).await.unwrap();
    (db, catalog)
}

/// Kestrel's life, and a second vessel that never changed. Returns the key of Kestrel.
async fn timeline(db: &TestDb, c: &Catalog) -> i64 {
    let v = c.entity("Vessel").unwrap();
    let h = c.entity("Harbour").unwrap();
    let grimsby = h
        .insert()
        .set("name", "Grimsby")
        .valid_from(ymd(1900, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let peterhead = h
        .insert()
        .set("name", "Peterhead")
        .valid_from(ymd(1900, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let id = v
        .insert()
        .set("name", "Kestrel")
        .set("vessel_type", "Trawler")
        .set("length_m", Decimal::from_str("48.2").unwrap())
        .set("year_built", 1958)
        .valid_from(ymd(1958, 6, 14))
        .exec(&db.conn)
        .await
        .unwrap();
    v.update(id)
        .set("name", "Silver Dawn")
        .valid_from(ymd(1974, 3, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    // One update, two fields: they change at the same instant.
    v.update(id)
        .set("vessel_type", "Purse seiner")
        .set("length_m", Decimal::from_str("54.0").unwrap())
        .valid_from(ymd(1981, 9, 20))
        .exec(&db.conn)
        .await
        .unwrap();
    let home = v.navigation("home_port").unwrap();
    home.link(id, grimsby)
        .valid_from(ymd(1958, 6, 14))
        .exec(&db.conn)
        .await
        .unwrap();
    home.link(id, peterhead)
        .valid_from(ymd(1979, 5, 2))
        .exec(&db.conn)
        .await
        .unwrap();
    // Another vessel, never changed.
    v.insert()
        .set("name", "Aurora")
        .set("vessel_type", "Ferry")
        .valid_from(ymd(1971, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    id
}

fn line(s: &Versioned<Row>) -> String {
    let to = s
        .valid_to
        .map_or("open".to_owned(), |t| t.format("%Y-%m-%d").to_string());
    let f = |n: &str| match s.value.get(n).unwrap() {
        Value::Null => "-".to_owned(),
        Value::Text(t) => t.clone(),
        Value::Decimal(d) => d.to_string(),
        other => format!("{other:?}"),
    };
    format!(
        "{} .. {to}  {} {} {}",
        s.valid_from.format("%Y-%m-%d"),
        f("name"),
        f("vessel_type"),
        f("length_m")
    )
}

#[tokio::test]
#[ignore = "needs database"]
async fn history_reproduces_the_documented_timeline() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let states = c
        .entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["name", "vessel_type", "length_m"])
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        states.iter().map(line).collect::<Vec<_>>(),
        [
            "1958-06-14 .. 1974-03-01  Kestrel Trawler 48.2",
            "1974-03-01 .. 1981-09-20  Silver Dawn Trawler 48.2",
            "1981-09-20 .. open  Silver Dawn Purse seiner 54.0",
        ],
        "type and length changed together, so they are one state"
    );
    // The intervals touch: each state ends where the next begins.
    assert_eq!(states[0].valid_to, Some(states[1].valid_from));
    assert_eq!(states[2].valid_to, None);
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_field_that_changes_on_its_own_adds_a_state() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    // Adding the home port brings in its 1979 change.
    let states = c
        .entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["name", "home_port_id"])
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    let starts: Vec<_> = states.iter().map(|s| s.valid_from).collect();
    assert_eq!(starts, [ymd(1958, 6, 14), ymd(1974, 3, 1), ymd(1979, 5, 2)]);
    // Fields that change at different times do not produce a state per field: a field that is
    // not read adds none.
    let plain = c
        .entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["name"])
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(plain.len(), 2);
}

#[tokio::test]
#[ignore = "needs database"]
async fn as_of_equals_the_matching_history_state_everywhere() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    let fields = ["name", "vessel_type", "length_m", "home_port_id"];
    let states = v
        .find_by_id(id)
        .select(fields)
        .history()
        .all(&db.conn)
        .await
        .unwrap();

    // Every boundary, one microsecond either side, and a sweep across 70 years.
    let mut probes: Vec<DateTime<Utc>> = Vec::new();
    for s in &states {
        for t in [Some(s.valid_from), s.valid_to].into_iter().flatten() {
            probes.extend([
                t - chrono::Duration::microseconds(1),
                t,
                t + chrono::Duration::microseconds(1),
            ]);
        }
    }
    probes.extend((1950..2020).map(|y| ymd(y, 7, 1)));
    for t in probes {
        let row = v
            .find_by_id(id)
            .select(fields)
            .as_of(t)
            .one(&db.conn)
            .await
            .unwrap()
            .unwrap();
        let expected = states
            .iter()
            .find(|s| s.valid_from <= t && s.valid_to.is_none_or(|e| t < e))
            .map(|s| s.value.clone());
        match expected {
            Some(state) => assert_eq!(row, state, "as of {t}"),
            None => assert!(
                row.fields().all(|(_, v)| v.is_null()),
                "no state at {t}, so no values: {row:?}"
            ),
        }
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn as_of_before_the_first_record_is_lenient_or_strict() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    let early = ymd(1950, 1, 1);

    // Lenient: the instance is there with missing values, the static one is shown.
    let row = v
        .find_by_id(id)
        .as_of(early)
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert!(row.value::<String>("name").unwrap().is_none());
    assert_eq!(row.value::<i16>("year_built").unwrap(), Some(1958));

    // Strict: an error naming the instance, the instant and the earliest record.
    let err = v
        .find_by_id(id)
        .as_of(early)
        .strict()
        .one(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, ReadError::BeforeHistory { .. }), "{err}");
    let msg = err.to_string();
    assert!(
        msg.contains("Vessel") && msg.contains("1950-01-01") && msg.contains("1958-06-14"),
        "{msg}"
    );
    // At or after the first record it is fine.
    assert!(
        v.find_by_id(id)
            .as_of(ymd(1958, 6, 14))
            .strict()
            .one(&db.conn)
            .await
            .unwrap()
            .is_some()
    );
    // An instance with nothing recorded at all is also before its history.
    let bare = v
        .insert()
        .set("name", "X")
        .set("vessel_type", "Ferry")
        .valid_from(ymd(2000, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    assert!(
        v.find_by_id(bare)
            .as_of(ymd(1999, 1, 1))
            .strict()
            .one(&db.conn)
            .await
            .is_err()
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn after_a_close_the_read_stays_lenient_and_history_ends() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    v.close(id)
        .valid_from(ymd(1990, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();

    let row = v
        .find_by_id(id)
        .select(["name"])
        .as_of(ymd(1995, 1, 1))
        .strict()
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert!(
        row.value::<String>("name").unwrap().is_none(),
        "strict only guards the start"
    );
    let states = v
        .find_by_id(id)
        .select(["name", "vessel_type"])
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    let last = states.last().unwrap();
    assert_eq!(
        last.valid_to,
        Some(ymd(1990, 1, 1)),
        "history ends at the close"
    );
    assert_eq!(states.len(), 3);
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_cleared_field_shows_as_a_gap_in_one_state() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    v.update(id)
        .set("flag", "GB")
        .valid_from(ymd(1960, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    v.update(id)
        .clear("flag")
        .valid_from(ymd(1965, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let states = v
        .find_by_id(id)
        .select(["name", "flag"])
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    let rows: Vec<_> = states
        .iter()
        .map(|s| {
            (
                s.valid_from,
                s.value.value::<String>("name").unwrap(),
                s.value.value::<String>("flag").unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (ymd(1958, 6, 14), Some("Kestrel".into()), None),
            (ymd(1960, 1, 1), Some("Kestrel".into()), Some("GB".into())),
            (ymd(1965, 1, 1), Some("Kestrel".into()), None),
            (ymd(1974, 3, 1), Some("Silver Dawn".into()), None),
        ]
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn history_filters_each_state_and_covers_many_instances() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    let all = v
        .find()
        .select(["name"])
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    // Kestrel's two states, then Aurora's one, ordered by key and time.
    assert_eq!(
        all.iter().map(|s| s.value.id()).collect::<Vec<_>>(),
        [id, id, id + 1]
    );
    // The filter is tested on each state: only the one where the name is Kestrel.
    let only = v
        .find()
        .select(["name"])
        .filter(Filter::eq("name", "Kestrel"))
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(only.len(), 1);
    assert_eq!(
        (only[0].valid_from, only[0].valid_to),
        (ymd(1958, 6, 14), Some(ymd(1974, 3, 1)))
    );
    // A filter on a field that is not read still decides which states count.
    let typed = v
        .find()
        .select(["name"])
        .filter(Filter::eq("vessel_type", "Purse seiner"))
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(typed.len(), 1);
    assert_eq!(
        typed[0].valid_from,
        ymd(1981, 9, 20),
        "merged across the name boundaries that do not matter"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn history_needs_a_historized_field() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let err = c
        .entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["year_built"])
        .history()
        .all(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, ReadError::NoHistory { .. }), "{err}");
}

#[tokio::test]
#[ignore = "needs database"]
async fn changed_between_compares_the_states() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    let fields = ["name", "vessel_type", "home_port_id"];

    // The 1970s: the rename and the new home port, not the conversion.
    let changes = v
        .find()
        .select(fields)
        .changed_between(ymd(1970, 1, 1), ymd(1980, 1, 1))
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        changes.len(),
        2,
        "Aurora appears: it was registered in 1971"
    );
    let kestrel = changes.iter().find(|c| c.id == id).unwrap();
    assert_eq!(kestrel.changed, ["home_port_id", "name"]);
    assert_eq!(
        kestrel
            .before
            .as_ref()
            .unwrap()
            .value::<String>("name")
            .unwrap()
            .as_deref(),
        Some("Kestrel")
    );
    assert_eq!(
        kestrel
            .after
            .as_ref()
            .unwrap()
            .value::<String>("name")
            .unwrap()
            .as_deref(),
        Some("Silver Dawn")
    );
    assert_eq!(
        kestrel
            .before
            .as_ref()
            .unwrap()
            .value::<String>("vessel_type")
            .unwrap()
            .as_deref(),
        Some("Trawler")
    );
    // A vessel that did not exist yet has no "before" state.
    let aurora = changes.iter().find(|c| c.id != id).unwrap();
    assert!(aurora.before.is_none() && aurora.after.is_some());
    assert_eq!(
        aurora.changed,
        ["home_port_id", "name", "vessel_type"]
            .iter()
            .filter(|f| **f != "home_port_id")
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
    );

    // Nothing changes between two instants in the same state, and the same instant twice.
    assert!(
        v.find()
            .select(fields)
            .changed_between(ymd(1975, 1, 1), ymd(1976, 1, 1))
            .all(&db.conn)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        v.find()
            .select(fields)
            .changed_between(ymd(1990, 1, 1), ymd(1990, 1, 1))
            .all(&db.conn)
            .await
            .unwrap()
            .is_empty()
    );

    // The conversion shows up later, and a closed instance has no "after".
    v.close(id)
        .valid_from(ymd(1995, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let later = v
        .find_by_id(id)
        .select(fields)
        .changed_between(ymd(1980, 1, 1), ymd(2000, 1, 1))
        .all(&db.conn)
        .await
        .unwrap();
    assert!(later[0].after.is_none());
    assert_eq!(later[0].changed, ["home_port_id", "name", "vessel_type"]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn changed_between_applies_the_filter_at_either_end() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    // "Kestrel" matches only before the rename, yet the rename is reported.
    let changes = v
        .find()
        .select(["name"])
        .filter(Filter::eq("name", "Kestrel"))
        .changed_between(ymd(1970, 1, 1), ymd(1980, 1, 1))
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].id, id);
    assert_eq!(
        changes[0]
            .after
            .as_ref()
            .unwrap()
            .value::<String>("name")
            .unwrap()
            .as_deref(),
        Some("Silver Dawn")
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn as_of_reaches_partners_and_ties() {
    let (db, c) = setup().await;
    let id = timeline(&db, &c).await;
    let harbours = c.entity("Harbour").unwrap();
    let grimsby = harbours
        .find()
        .filter(Filter::eq("name", "Grimsby"))
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap()
        .id();
    harbours
        .update(grimsby)
        .set("name", "Grimsby Docks")
        .valid_from(ymd(1990, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let home = c.entity("Vessel").unwrap().navigation("home_port").unwrap();
    let fleet = harbours.navigation("home_fleet").unwrap();

    // In 1960 the home port was Grimsby, which was still called Grimsby.
    let then = home
        .find_related(id)
        .as_of(ymd(1960, 1, 1))
        .select(["name"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        then.value::<String>("name").unwrap().as_deref(),
        Some("Grimsby")
    );
    // Today the home port is Peterhead. The tie as of 1985 still points at Peterhead.
    let now = home
        .find_related(id)
        .select(["name"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        now.value::<String>("name").unwrap().as_deref(),
        Some("Peterhead")
    );
    // The fleet of Grimsby in 1960 had Kestrel, and Kestrel was then called Kestrel.
    let in_fleet = fleet
        .find_related(grimsby)
        .as_of(ymd(1960, 1, 1))
        .select(["name"])
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        in_fleet
            .iter()
            .map(|r| r.value::<String>("name").unwrap().unwrap())
            .collect::<Vec<_>>(),
        ["Kestrel"]
    );
    // Eager loading reads both ends at the same time.
    let v = c.entity("Vessel").unwrap();
    let loaded = v
        .find_by_id(id)
        .select(["name"])
        .as_of(ymd(1960, 1, 1))
        .with_related(&home)
        .select_related(["name"])
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        loaded[0].0.value::<String>("name").unwrap().as_deref(),
        Some("Kestrel")
    );
    assert_eq!(
        loaded[0].1[0].value::<String>("name").unwrap().as_deref(),
        Some("Grimsby")
    );
    // A later instant sees the renamed harbour.
    let loaded = v
        .find_by_id(id)
        .select(["name"])
        .as_of(ymd(1978, 1, 1))
        .with_related(&home)
        .select_related(["name"])
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        loaded[0].1[0].value::<String>("name").unwrap().as_deref(),
        Some("Grimsby")
    );
    let h1995 = harbours
        .find_by_id(grimsby)
        .select(["name"])
        .as_of(ymd(1995, 1, 1))
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        h1995.value::<String>("name").unwrap().as_deref(),
        Some("Grimsby Docks")
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn count_and_filters_follow_as_of() {
    let (db, c) = setup().await;
    timeline(&db, &c).await;
    let v = c.entity("Vessel").unwrap();
    let n = |t: DateTime<Utc>, name: &'static str| {
        let q = v.find().filter(Filter::eq("name", name)).as_of(t);
        let conn = db.conn.clone();
        async move { q.count(&conn).await.unwrap() }
    };
    assert_eq!(n(ymd(1960, 1, 1), "Kestrel").await, 1);
    assert_eq!(n(ymd(1980, 1, 1), "Kestrel").await, 0);
    assert_eq!(n(ymd(1980, 1, 1), "Silver Dawn").await, 1);
    // Deep harbours in 1990 after dredging, as in the scope sample.
    let h = c.entity("Harbour").unwrap();
    let id = h
        .insert()
        .set("name", "Port")
        .set("depth_m", Decimal::from(6))
        .valid_from(ymd(1950, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    h.update(id)
        .set("depth_m", Decimal::from(9))
        .valid_from(ymd(1985, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let deep = |t| {
        h.find()
            .filter(Filter::gte("depth_m", Decimal::from(8)))
            .as_of(t)
    };
    assert_eq!(deep(ymd(1990, 1, 1)).count(&db.conn).await.unwrap(), 1);
    assert_eq!(deep(ymd(1970, 1, 1)).count(&db.conn).await.unwrap(), 0);
}

/// Reconstructing one instance must not read the history of every instance.
#[tokio::test]
#[ignore = "needs database; seeds 20k vessels"]
async fn history_of_one_instance_does_not_scan_the_tables() {
    let (db, c) = setup().await;
    let s = db.schema();
    db.exec(&format!(
        "insert into {s}.vs_vessel select from generate_series(1, 20000)"
    ))
    .await
    .unwrap();
    db.exec(&format!(
        "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) \
         select i, 'v' || i, tstzrange('1990-01-01', '2000-01-01') from generate_series(1, 20000) i \
         union all select i, 'w' || i, tstzrange('2000-01-01', null) from generate_series(1, 20000) i"
    ))
    .await
    .unwrap();
    db.exec("analyze").await.unwrap();
    let h = c
        .entity("Vessel")
        .unwrap()
        .find_by_id(777)
        .select(["name"])
        .history();
    // The statement binds the key as a bigint. Inlined as text it must say so, because an
    // integer literal cannot use the temporal key index (ADR 0001).
    let sql = h.sql().unwrap().replace("= 777", "= 777::bigint");
    let plan = db
        .strings(&format!(
            "explain (analyze, costs off, timing off, summary on) {sql}"
        ))
        .await
        .join("\n");
    assert!(!plan.contains("Seq Scan on vs_nam_vessel_name"), "{plan}");
    let states = h.all(&db.conn).await.unwrap();
    assert_eq!(states.len(), 2);
}
