//! The read path against the maritime dataset. Run with `just test-integration`.
//!
//! The application half (the `Vessel` type and every query) names only entities and logical
//! fields. The `seed` function is the only place with table names: there is no write path yet.
use rust_decimal::Decimal;
use seaorm_anchor_model::AnchorNaming;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_orm::{Catalog, Filter, FromRow, KnotEnum, ReadError, Row, Value};
use seaorm_anchor_testing::TestDb;
use std::str::FromStr;

// ---- Application code: no physical names below this line until `seed` ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VesselType {
    Trawler,
    Longliner,
    PurseSeiner,
}

impl KnotEnum for VesselType {
    fn from_label(label: &str) -> Option<Self> {
        match label {
            "Trawler" => Some(Self::Trawler),
            "Longliner" => Some(Self::Longliner),
            "Purse seiner" => Some(Self::PurseSeiner),
            _ => None,
        }
    }
    fn label(&self) -> &'static str {
        match self {
            Self::Trawler => "Trawler",
            Self::Longliner => "Longliner",
            Self::PurseSeiner => "Purse seiner",
        }
    }
}

#[derive(Debug, PartialEq)]
struct Vessel {
    id: i64,
    name: Option<String>,
    vessel_type: Option<VesselType>,
    year_built: Option<i16>,
    length_m: Option<Decimal>,
    home_port_id: Option<i64>,
}

impl FromRow for Vessel {
    const FIELDS: &'static [&'static str] = &[
        "name",
        "vessel_type",
        "year_built",
        "length_m",
        "home_port_id",
    ];

    fn from_row(row: &Row) -> Result<Self, ReadError> {
        Ok(Self {
            id: row.id(),
            name: row.value("name")?,
            vessel_type: row.knot("vessel_type")?,
            year_built: row.value("year_built")?,
            length_m: row.value("length_m")?,
            home_port_id: row.value("home_port_id")?,
        })
    }
}

/// Just a name: only one attribute table is read for this.
#[derive(Debug, PartialEq)]
struct VesselName {
    id: i64,
    name: Option<String>,
}

impl FromRow for VesselName {
    const FIELDS: &'static [&'static str] = &["name"];
    fn from_row(row: &Row) -> Result<Self, ReadError> {
        Ok(Self {
            id: row.id(),
            name: row.value("name")?,
        })
    }
}

// ---- Test setup: the only code that knows the physical schema ----

async fn dataset() -> (TestDb, Catalog) {
    let db = TestDb::new().await;
    let catalog = Catalog::new(db.rehome(maritime()), AnchorNaming).unwrap();
    db.run(&catalog.plan().statements()).await.unwrap();
    seed(&db).await;
    (db, catalog)
}

async fn seed(db: &TestDb) {
    let s = db.schema();
    let open = |from: &str| format!("tstzrange('{from} 00:00+00', null)");
    let closed = |a: &str, b: &str| format!("tstzrange('{a} 00:00+00', '{b} 00:00+00')");
    let ty = |v: &str| format!("(select vty_id from {s}.vty_vessel_type where value = '{v}')");
    for _ in 0..4 {
        db.exec(&format!("insert into {s}.vs_vessel default values"))
            .await
            .unwrap();
    }
    for _ in 0..3 {
        db.exec(&format!("insert into {s}.hb_harbour default values"))
            .await
            .unwrap();
    }
    let statements = [
        // Vessel 1 was renamed: only the open name is current. Vessel 4 has nothing recorded.
        format!(
            "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) values \
                 (1, 'Kestrel', {}), (1, 'Silver Dawn', {}), (2, 'Aurora', {}), (3, 'Zephyr', {})",
            closed("1958-06-14", "1974-03-01"),
            open("1974-03-01"),
            open("1971-01-01"),
            open("1990-01-01")
        ),
        format!(
            "insert into {s}.vs_typ_vessel_vessel_type (vs_id, vty_id, valid_during) values \
                 (1, {}, {}), (1, {}, {}), (2, {}, {})",
            ty("Trawler"),
            closed("1958-06-14", "1981-09-20"),
            ty("Purse seiner"),
            open("1981-09-20"),
            ty("Trawler"),
            open("1971-01-01")
        ),
        format!(
            "insert into {s}.vs_len_vessel_length_m (vs_id, value, valid_during) values (1, 54.0, {})",
            open("1981-09-20")
        ),
        format!(
            "insert into {s}.vs_blt_vessel_year_built (vs_id, value) values (1, 1958), (2, 1971), (3, 1990)"
        ),
        format!(
            "insert into {s}.vs_is_home_port_of_hb (vs_id, hb_id, valid_during) values \
                 (1, 1, {}), (1, 2, {}), (2, 1, {})",
            closed("1958-06-14", "1979-05-02"),
            open("1979-05-02"),
            open("1971-01-01")
        ),
        format!(
            "insert into {s}.hb_nam_harbour_name (hb_id, value, valid_during) values (1, 'Grimsby', {}), (2, 'Peterhead', {})",
            open("1900-01-01"),
            open("1900-01-01")
        ),
        format!(
            "insert into {s}.hb_pos_harbour_position (hb_id, value) values (1, point(-0.07, 53.57))"
        ),
        format!(
            "insert into {s}.hb_dep_harbour_depth_m (hb_id, value, valid_during) values (1, 8.5, {})",
            open("1990-01-01")
        ),
    ];
    for sql in statements {
        db.exec(&sql).await.unwrap();
    }
}

async fn ids(db: &TestDb, q: seaorm_anchor_orm::Select<'_>) -> Vec<i64> {
    q.all(&db.conn).await.unwrap().iter().map(Row::id).collect()
}

fn names(rows: &[Row]) -> Vec<Option<String>> {
    rows.iter().map(|r| r.value("name").unwrap()).collect()
}

fn some(s: &str) -> Option<String> {
    Some(s.to_owned())
}

#[tokio::test]
#[ignore = "needs database"]
async fn reads_every_instance_with_missing_values_as_none() {
    let (db, c) = dataset().await;
    let vessels: Vec<Vessel> = c
        .entity("Vessel")
        .unwrap()
        .find()
        .all_as(&db.conn)
        .await
        .unwrap();
    assert_eq!(vessels.len(), 4);
    assert_eq!(
        vessels[0],
        Vessel {
            id: 1,
            name: some("Silver Dawn"),
            vessel_type: Some(VesselType::PurseSeiner),
            year_built: Some(1958),
            length_m: Some(Decimal::from_str("54.0").unwrap()),
            home_port_id: Some(2),
        }
    );
    // Vessel 2 has no length, 3 no type and port, 4 nothing at all.
    assert_eq!(vessels[1].length_m, None);
    assert_eq!(
        (vessels[2].vessel_type, vessels[2].home_port_id),
        (None, None)
    );
    assert_eq!(
        vessels[3],
        Vessel {
            id: 4,
            name: None,
            vessel_type: None,
            year_built: None,
            length_m: None,
            home_port_id: None
        }
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn only_the_current_value_is_read() {
    let (db, c) = dataset().await;
    let vessel = c.entity("Vessel").unwrap();
    let old = vessel
        .find()
        .filter(Filter::eq("name", "Kestrel"))
        .all(&db.conn)
        .await
        .unwrap();
    assert!(old.is_empty(), "a former name does not match");
    let now = vessel
        .find()
        .filter(Filter::eq("name", "Silver Dawn"))
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(now.id(), 1);
}

#[tokio::test]
#[ignore = "needs database"]
async fn filters_on_every_kind_of_field() {
    let (db, c) = dataset().await;
    let vessel = c.entity("Vessel").unwrap();
    // Knot label, range on a static attribute, set membership, pattern, null checks.
    assert_eq!(
        ids(
            &db,
            vessel.find().filter(Filter::eq("vessel_type", "Trawler"))
        )
        .await,
        [2]
    );
    assert_eq!(
        ids(
            &db,
            vessel
                .find()
                .filter(Filter::between("year_built", 1960i16, 1995i16))
        )
        .await,
        [2, 3]
    );
    assert_eq!(
        ids(
            &db,
            vessel
                .find()
                .filter(Filter::is_in("name", ["Aurora", "Zephyr", "Nobody"]))
        )
        .await,
        [2, 3]
    );
    assert_eq!(
        ids(&db, vessel.find().filter(Filter::like("name", "Z%"))).await,
        [3]
    );
    assert_eq!(
        ids(&db, vessel.find().filter(Filter::is_null("vessel_type"))).await,
        [3, 4]
    );
    assert_eq!(
        ids(
            &db,
            vessel.find().filter(Filter::is_not_null("home_port_id"))
        )
        .await,
        [1, 2]
    );
    assert_eq!(
        ids(&db, vessel.find().filter(Filter::eq("home_port_id", 1i64))).await,
        [2]
    );
    assert_eq!(
        ids(
            &db,
            vessel
                .find()
                .filter(Filter::eq("length_m", Decimal::from(54)))
        )
        .await,
        [1]
    );
    assert_eq!(
        ids(
            &db,
            vessel
                .find()
                .filter(Filter::is_in("name", Vec::<String>::new()))
        )
        .await,
        Vec::<i64>::new()
    );
    // Boolean logic.
    let f = Filter::eq("vessel_type", "Trawler").or(Filter::eq("name", "Zephyr"));
    assert_eq!(ids(&db, vessel.find().filter(f)).await, [2, 3]);
    let f = Filter::gte("year_built", 1950i16).and(Filter::eq("vessel_type", "Trawler").negate());
    // Comparisons follow SQL: a vessel with no type is neither a trawler nor "not a trawler".
    assert_eq!(ids(&db, vessel.find().filter(f)).await, [1]);
    let f = Filter::ne("vessel_type", "Trawler").or(Filter::is_null("vessel_type"));
    assert_eq!(ids(&db, vessel.find().filter(f)).await, [1, 3, 4]);
    // The key is a field too, and repeated filters combine with and.
    assert_eq!(
        ids(
            &db,
            vessel
                .find()
                .filter(Filter::gt("id", 2i64))
                .filter(Filter::lt("id", 4i64))
        )
        .await,
        [3]
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn orders_with_missing_values_last_and_pages() {
    let (db, c) = dataset().await;
    let vessel = c.entity("Vessel").unwrap();
    let asc = vessel
        .find()
        .select(["name"])
        .order_by_asc("name")
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        names(&asc),
        [some("Aurora"), some("Silver Dawn"), some("Zephyr"), None]
    );
    let desc = vessel
        .find()
        .select(["name"])
        .order_by_desc("name")
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        names(&desc),
        [None, some("Zephyr"), some("Silver Dawn"), some("Aurora")]
    );

    let page = vessel
        .find()
        .select(["name"])
        .order_by_asc("name")
        .limit(2)
        .offset(1)
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(names(&page), [some("Silver Dawn"), some("Zephyr")]);
    // Ordering by a knot label sorts by the text.
    let by_type = vessel
        .find()
        .select(["vessel_type"])
        .order_by_asc("vessel_type")
        .limit(2)
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(by_type.iter().map(Row::id).collect::<Vec<_>>(), [1, 2]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn partial_selection_reads_only_what_was_asked() {
    let (db, c) = dataset().await;
    let vessel = c.entity("Vessel").unwrap();
    let names_only: Vec<VesselName> = vessel.find().all_as(&db.conn).await.unwrap();
    assert_eq!(
        names_only[0],
        VesselName {
            id: 1,
            name: some("Silver Dawn")
        }
    );

    let rows = vessel
        .find()
        .select(["year_built"])
        .all(&db.conn)
        .await
        .unwrap();
    assert!(
        rows[0].get("name").is_none(),
        "unselected fields are absent, not null"
    );
    assert!(matches!(
        rows[0].value::<String>("name"),
        Err(ReadError::NotSelected { .. })
    ));
    // The plain row exposes only what was selected.
    assert_eq!(
        rows[0].fields().map(|(n, _)| n).collect::<Vec<_>>(),
        ["year_built"]
    );
    // `VesselName` needs one join. `Vessel` needs six: name, year, length, port and type with its knot.
    assert_eq!(
        vessel
            .find()
            .select(VesselName::FIELDS.iter().copied())
            .join_count()
            .unwrap(),
        1
    );
    assert_eq!(
        vessel
            .find()
            .select(Vessel::FIELDS.iter().copied())
            .join_count()
            .unwrap(),
        6
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn find_by_id_count_and_one() {
    let (db, c) = dataset().await;
    let vessel = c.entity("Vessel").unwrap();
    let v: Vessel = vessel
        .find_by_id(2)
        .one_as(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v.name, some("Aurora"));
    assert!(vessel.find_by_id(99).one(&db.conn).await.unwrap().is_none());
    assert_eq!(vessel.find().count(&db.conn).await.unwrap(), 4);
    assert_eq!(
        vessel
            .find()
            .filter(Filter::is_not_null("name"))
            .count(&db.conn)
            .await
            .unwrap(),
        3
    );
    // Count ignores paging.
    assert_eq!(
        vessel
            .find()
            .limit(1)
            .offset(2)
            .count(&db.conn)
            .await
            .unwrap(),
        4
    );
    // The first by name is deterministic.
    let first = vessel
        .find()
        .order_by_asc("name")
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.id(), 2);
}

#[tokio::test]
#[ignore = "needs database"]
async fn knots_come_back_as_labels_and_enums() {
    let (db, c) = dataset().await;
    let rows = c
        .entity("Vessel")
        .unwrap()
        .find()
        .select(["vessel_type"])
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        rows[0].get("vessel_type"),
        Some(&Value::Text("Purse seiner".into()))
    );
    assert_eq!(
        rows[0].knot::<VesselType>("vessel_type").unwrap(),
        Some(VesselType::PurseSeiner)
    );
    assert_eq!(rows[2].knot::<VesselType>("vessel_type").unwrap(), None);
    assert_eq!(VesselType::Longliner.label(), "Longliner");

    // A Rust enum that is behind the database is reported by field and label.
    struct Narrow;
    impl KnotEnum for Narrow {
        fn from_label(l: &str) -> Option<Self> {
            (l == "Trawler").then_some(Self)
        }
        fn label(&self) -> &'static str {
            "Trawler"
        }
    }
    let err = rows[0].knot::<Narrow>("vessel_type").err().unwrap();
    assert!(
        err.to_string()
            .contains("Vessel.vessel_type holds \"Purse seiner\""),
        "{err}"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn other_entities_and_types() {
    let (db, c) = dataset().await;
    let harbours = c
        .entity("Harbour")
        .unwrap()
        .find()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(harbours.len(), 3);
    let grimsby = &harbours[0];
    assert_eq!(grimsby.value::<String>("name").unwrap(), some("Grimsby"));
    assert_eq!(
        grimsby.value::<Decimal>("depth_m").unwrap(),
        Some(Decimal::from_str("8.5").unwrap())
    );
    // A custom type is read in its text form.
    assert_eq!(
        grimsby.value::<String>("position").unwrap(),
        some("(-0.07,53.57)")
    );
    assert_eq!(harbours[2].value::<String>("name").unwrap(), None);
}

#[tokio::test]
#[ignore = "needs database"]
async fn read_errors_speak_the_logical_model() {
    let (db, c) = dataset().await;
    let vessel = c.entity("Vessel").unwrap();
    let err = vessel
        .find()
        .filter(Filter::eq("nme", "x"))
        .all(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, ReadError::UnknownField { .. }));
    let err = vessel
        .find()
        .filter(Filter::eq("vessel_type", "Submarine"))
        .all(&db.conn)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("Vessel.vessel_type has no value"),
        "{err}"
    );
    // A database failure still reports the entity, not a table.
    db.exec(&format!(
        "drop table {}.vs_nam_vessel_name cascade",
        db.schema()
    ))
    .await
    .unwrap();
    let err = vessel
        .find()
        .select(["name"])
        .all(&db.conn)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ReadError::Database { ref entity, .. } if entity == "Vessel"),
        "{err}"
    );
    assert!(
        err.to_string().starts_with("reading Vessel failed"),
        "{err}"
    );
}
