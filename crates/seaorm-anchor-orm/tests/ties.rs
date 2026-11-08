//! Ties against a real database: link, unlink, navigation and eager loading.
//! Run with `just test-integration`.
use chrono::{DateTime, Duration, TimeZone, Utc};
use rust_decimal::Decimal;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;
use seaorm_anchor_orm::{Catalog, Filter, ReadError, Row, Value, WriteError};
use seaorm_anchor_testing::TestDb;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn day(n: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap() + Duration::days(n)
}

async fn setup(model: AnchorModel) -> (TestDb, Catalog) {
    let db = TestDb::new().await;
    let catalog = Catalog::new(db.rehome(model), AnchorNaming).unwrap();
    db.run(&catalog.plan().statements()).await.unwrap();
    (db, catalog)
}

async fn harbour(db: &TestDb, c: &Catalog, name: &str) -> i64 {
    c.entity("Harbour")
        .unwrap()
        .insert()
        .set("name", name)
        .exec(&db.conn)
        .await
        .unwrap()
}

async fn vessel(db: &TestDb, c: &Catalog, name: &str) -> i64 {
    c.entity("Vessel")
        .unwrap()
        .insert()
        .set("name", name)
        .set("vessel_type", "Trawler")
        .exec(&db.conn)
        .await
        .unwrap()
}

async fn ports(
    db: &TestDb,
    home: &seaorm_anchor_orm::Navigation<'_>,
    q: seaorm_anchor_orm::Select<'_>,
) -> Vec<String> {
    names(&q.with_related(home).all(&db.conn).await.unwrap()[0].1)
}

fn names(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|r| r.value::<String>("name").unwrap().unwrap_or_default())
        .collect()
}

fn ids(rows: &[Row]) -> Vec<i64> {
    rows.iter().map(Row::id).collect()
}

#[tokio::test]
#[ignore = "needs database"]
async fn home_port_over_time() {
    let (db, c) = setup(maritime()).await;
    let grimsby = harbour(&db, &c, "Grimsby").await;
    let peterhead = harbour(&db, &c, "Peterhead").await;
    let kestrel = vessel(&db, &c, "Kestrel").await;
    let vessel_e = c.entity("Vessel").unwrap();
    let home = vessel_e.navigation("home_port").unwrap();
    let fleet = c
        .entity("Harbour")
        .unwrap()
        .navigation("home_fleet")
        .unwrap();

    assert!(home.is_to_one() && !fleet.is_to_one());
    assert_eq!(home.partner().name(), "Harbour");

    assert!(
        home.link(kestrel, grimsby)
            .valid_from(day(0))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert!(
        home.link(kestrel, peterhead)
            .valid_from(day(5000))
            .exec(&db.conn)
            .await
            .unwrap()
    );

    // Now: Peterhead. In the past: Grimsby. Both through the navigation, no tie table named.
    let now = home.find_related(kestrel).all(&db.conn).await.unwrap();
    assert_eq!(names(&now), ["Peterhead"]);
    let then = home
        .find_related(kestrel)
        .linked_at(day(100))
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(names(&then), ["Grimsby"]);
    assert!(
        home.find_related(kestrel)
            .linked_at(day(-1))
            .all(&db.conn)
            .await
            .unwrap()
            .is_empty()
    );

    // The other direction is to-many.
    assert_eq!(
        names(&fleet.find_related(peterhead).all(&db.conn).await.unwrap()),
        ["Kestrel"]
    );
    assert!(
        fleet
            .find_related(grimsby)
            .all(&db.conn)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        names(
            &fleet
                .find_related(grimsby)
                .linked_at(day(100))
                .all(&db.conn)
                .await
                .unwrap()
        ),
        ["Kestrel"]
    );

    // The vessel's own field agrees, and the full history is available.
    let row = vessel_e
        .find_by_id(kestrel)
        .select(["home_port_id"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.value::<i64>("home_port_id").unwrap(), Some(peterhead));
    let history = c
        .tie("isHomePortOf")
        .unwrap()
        .find()
        .role("vessel", kestrel)
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].get("harbour"), Some(&Value::BigInt(grimsby)));
    assert_eq!(
        (history[0].from, history[0].to),
        (Some(day(0)), Some(day(5000)))
    );
    assert_eq!(history[1].to, None);
}

#[tokio::test]
#[ignore = "needs database"]
async fn link_unlink_rules_for_a_historized_tie() {
    let (db, c) = setup(maritime()).await;
    let (a, b) = (harbour(&db, &c, "A").await, harbour(&db, &c, "B").await);
    let v = vessel(&db, &c, "V").await;
    let home = c.entity("Vessel").unwrap().navigation("home_port").unwrap();

    assert!(
        home.link(v, a)
            .valid_from(day(0))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert!(
        !home
            .link(v, a)
            .valid_from(day(50))
            .exec(&db.conn)
            .await
            .unwrap(),
        "linking what holds is a no-op"
    );

    // Unlinking a different partner is an error, nothing linked is a no-op.
    let err = home
        .unlink(v, b)
        .valid_from(day(60))
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::NotLinked { .. }), "{err}");
    assert!(
        !home
            .unlink(v, a)
            .valid_from(day(-10))
            .exec(&db.conn)
            .await
            .unwrap()
    );

    assert!(
        home.unlink(v, a)
            .valid_from(day(100))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert!(home.find_related(v).all(&db.conn).await.unwrap().is_empty());
    assert_eq!(
        names(
            &home
                .find_related(v)
                .linked_at(day(99))
                .all(&db.conn)
                .await
                .unwrap()
        ),
        ["A"]
    );
    // Linking again after the gap starts a new interval.
    home.link(v, b)
        .valid_from(day(200))
        .exec(&db.conn)
        .await
        .unwrap();
    let h = c
        .tie("isHomePortOf")
        .unwrap()
        .find()
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        h.iter().map(|r| (r.from, r.to)).collect::<Vec<_>>(),
        [(Some(day(0)), Some(day(100))), (Some(day(200)), None)]
    );

    // Missing partners and unknown ids are reported in logical terms.
    let err = home.link(v, 9999).exec(&db.conn).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "isHomePortOf.harbour refers to something that does not exist"
    );
    let err = home.link(9999, a).exec(&db.conn).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "isHomePortOf.vessel refers to something that does not exist"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn trips_and_catches_with_static_ties() {
    let (db, c) = setup(maritime()).await;
    let grimsby = harbour(&db, &c, "Grimsby").await;
    let kestrel = vessel(&db, &c, "Kestrel").await;
    let species = c.entity("Species").unwrap();
    let cod = species
        .insert()
        .set("common_name", "Atlantic cod")
        .exec(&db.conn)
        .await
        .unwrap();
    let haddock = species
        .insert()
        .set("common_name", "Haddock")
        .exec(&db.conn)
        .await
        .unwrap();
    let trip_e = c.entity("Trip").unwrap();
    let catch_e = c.entity("Catch").unwrap();
    let mk_trip = |gear: &'static str| {
        let (db, trip_e) = (&db, trip_e);
        async move {
            trip_e
                .insert()
                .set("departed_at", day(10))
                .set("gear", gear)
                .exec(&db.conn)
                .await
                .unwrap()
        }
    };
    let (t1, t2) = (mk_trip("Trawl").await, mk_trip("Pot").await);
    for t in [t1, t2] {
        trip_e
            .navigation("vessel")
            .unwrap()
            .link(t, kestrel)
            .exec(&db.conn)
            .await
            .unwrap();
        trip_e
            .navigation("landing_harbour")
            .unwrap()
            .link(t, grimsby)
            .exec(&db.conn)
            .await
            .unwrap();
    }
    let weights = [(t1, cod, 18400), (t1, haddock, 6200), (t2, cod, 900)];
    for (t, s, kg) in weights {
        let ct = catch_e
            .insert()
            .set("weight_kg", Decimal::from(kg))
            .exec(&db.conn)
            .await
            .unwrap();
        catch_e
            .navigation("trip")
            .unwrap()
            .link(ct, t)
            .exec(&db.conn)
            .await
            .unwrap();
        catch_e
            .navigation("species")
            .unwrap()
            .link(ct, s)
            .exec(&db.conn)
            .await
            .unwrap();
    }

    // To-one navigations are fields, to-many go through find_related.
    let catches = trip_e.navigation("catches").unwrap();
    assert!(!catches.is_to_one());
    let of_t1 = catches
        .find_related(t1)
        .order_by_desc("weight_kg")
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        of_t1
            .iter()
            .map(|r| r.value::<Decimal>("weight_kg").unwrap().unwrap())
            .collect::<Vec<_>>(),
        [Decimal::from(18400), Decimal::from(6200)]
    );
    let row = catch_e
        .find_by_id(of_t1[0].id())
        .select(["trip_id", "species_id"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            row.value::<i64>("trip_id").unwrap(),
            row.value::<i64>("species_id").unwrap()
        ),
        (Some(t1), Some(cod))
    );
    // Filters, paging and count compose with a relation.
    assert_eq!(
        catches
            .find_related(t1)
            .filter(Filter::gt("weight_kg", Decimal::from(10000)))
            .count(&db.conn)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        catches
            .find_related(t1)
            .limit(1)
            .all(&db.conn)
            .await
            .unwrap()
            .len(),
        1
    );
    // The vessel's trips, the harbour's landings.
    let trips = c.entity("Vessel").unwrap().navigation("trips").unwrap();
    assert_eq!(
        ids(&trips.find_related(kestrel).all(&db.conn).await.unwrap()),
        [t1, t2]
    );
    assert_eq!(
        ids(&c
            .entity("Harbour")
            .unwrap()
            .navigation("landings")
            .unwrap()
            .find_related(grimsby)
            .filter(Filter::eq("gear", "Pot"))
            .all(&db.conn)
            .await
            .unwrap()),
        [t2]
    );

    // A static tie is written once.
    assert!(
        !trip_e
            .navigation("vessel")
            .unwrap()
            .link(t1, kestrel)
            .exec(&db.conn)
            .await
            .unwrap()
    );
    let other = vessel(&db, &c, "Other").await;
    let err = trip_e
        .navigation("vessel")
        .unwrap()
        .link(t1, other)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "tie wasMadeBy is static: a link cannot change or be removed"
    );
    let err = trip_e
        .navigation("vessel")
        .unwrap()
        .unlink(t1, kestrel)
        .exec(&db.conn)
        .await
        .unwrap_err();
    assert!(matches!(err, WriteError::StaticTie { .. }));
}

#[tokio::test]
#[ignore = "needs database"]
async fn eager_loading_uses_one_extra_query() {
    let (db, c) = setup(maritime()).await;
    let g = harbour(&db, &c, "Grimsby").await;
    let trip_e = c.entity("Trip").unwrap();
    let catch_e = c.entity("Catch").unwrap();
    let mut trips = Vec::new();
    for i in 0..5 {
        let t = trip_e
            .insert()
            .set("departed_at", day(i))
            .exec(&db.conn)
            .await
            .unwrap();
        trip_e
            .navigation("landing_harbour")
            .unwrap()
            .link(t, g)
            .exec(&db.conn)
            .await
            .unwrap();
        for k in 0..=i {
            let ct = catch_e
                .insert()
                .set("weight_kg", Decimal::from(k + 1))
                .exec(&db.conn)
                .await
                .unwrap();
            catch_e
                .navigation("trip")
                .unwrap()
                .link(ct, t)
                .exec(&db.conn)
                .await
                .unwrap();
        }
        trips.push(t);
    }

    let queries = Arc::new(AtomicUsize::new(0));
    let mut counted = db.conn.clone();
    let counter = Arc::clone(&queries);
    counted.set_metric_callback(move |_| {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    let nav = trip_e.navigation("catches").unwrap();
    let loaded = trip_e
        .find()
        .select(["departed_at"])
        .with_related(&nav)
        .select_related(["weight_kg"])
        .all(&counted)
        .await
        .unwrap();
    assert_eq!(
        queries.load(Ordering::Relaxed),
        2,
        "one query for the trips, one for all their catches"
    );
    assert_eq!(loaded.len(), 5);
    assert_eq!(
        loaded.iter().map(|(_, c)| c.len()).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
    assert_eq!(
        ids(&loaded.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>()),
        trips
    );
    // Partners come with the selected fields and nothing else.
    assert!(loaded[0].1[0].get("weight_kg").is_some());
    assert!(loaded[0].1[0].get("trip_id").is_none());

    // No instances: no second query.
    queries.store(0, Ordering::Relaxed);
    let none = trip_e
        .find()
        .filter(Filter::eq("id", 999_999i64))
        .with_related(&nav)
        .all(&counted)
        .await
        .unwrap();
    assert!(none.is_empty());
    assert_eq!(queries.load(Ordering::Relaxed), 1);

    // To-one navigations also load in one query, and unlinked owners get an empty list.
    let harbour_nav = trip_e.navigation("landing_harbour").unwrap();
    let with_harbour = trip_e
        .find()
        .with_related(&harbour_nav)
        .select_related(["name"])
        .all(&db.conn)
        .await
        .unwrap();
    assert!(with_harbour.iter().all(|(_, h)| h.len() == 1));
    let orphan = trip_e
        .insert()
        .set("departed_at", day(99))
        .exec(&db.conn)
        .await
        .unwrap();
    let again = trip_e
        .find_by_id(orphan)
        .with_related(&harbour_nav)
        .all(&db.conn)
        .await
        .unwrap();
    assert!(again[0].1.is_empty());
}

#[tokio::test]
#[ignore = "needs database"]
async fn eager_loading_follows_a_point_in_time() {
    let (db, c) = setup(maritime()).await;
    let (a, b) = (harbour(&db, &c, "A").await, harbour(&db, &c, "B").await);
    let v = vessel(&db, &c, "V").await;
    let home = c.entity("Vessel").unwrap().navigation("home_port").unwrap();
    home.link(v, a)
        .valid_from(day(0))
        .exec(&db.conn)
        .await
        .unwrap();
    home.link(v, b)
        .valid_from(day(100))
        .exec(&db.conn)
        .await
        .unwrap();
    let find = || c.entity("Vessel").unwrap().find_by_id(v);
    assert_eq!(ports(&db, &home, find()).await, ["B"]);
    assert_eq!(ports(&db, &home, find().linked_at(day(50))).await, ["A"]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn navigation_errors_and_listing() {
    let (_db, c) = setup(maritime()).await;
    let vessel = c.entity("Vessel").unwrap();
    let nav: Vec<_> = vessel.navigations().iter().map(|n| n.name()).collect();
    assert_eq!(nav, ["home_port", "trips"]);
    let err = vessel.navigation("harbour").unwrap_err();
    assert_eq!(
        err.to_string(),
        "Vessel has no navigation \"harbour\", its navigations are: home_port, trips"
    );
    assert!(vessel.navigation("home_port").is_ok());
    let err = c.tie("sails").unwrap_err();
    assert!(err.to_string().contains("isHomePortOf"), "{err}");
    assert!(
        c.tie("is_home_port_of").is_ok(),
        "the snake_case form works too"
    );
    let tie = c.tie("isHomePortOf").unwrap();
    assert_eq!(
        tie.roles()
            .iter()
            .map(|r| (r.name, r.identifier))
            .collect::<Vec<_>>(),
        [("vessel", true), ("harbour", false)]
    );
    let err = tie
        .link()
        .role("vessel", 1i64)
        .role("port", 2i64)
        .exec(&_db.conn)
        .await
        .unwrap_err();
    assert!(
        matches!(err, WriteError::Field(ReadError::UnknownRole { .. })),
        "{err}"
    );
    let err = tie
        .link()
        .role("vessel", 1i64)
        .exec(&_db.conn)
        .await
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "tie isHomePortOf needs a value for each role, missing: harbour"
    );
}

fn film() -> AnchorModel {
    AnchorModel::builder("film")
        .knot(Knot::builder("RAT", "Rating").values(["good", "bad"]))
        .anchor(Anchor::builder("AC", "Actor").attribute(Attribute::stat(
            "NAM",
            "name",
            DataType::Text,
        )))
        .anchor(
            Anchor::builder("PR", "Production").attribute(Attribute::stat(
                "NAM",
                "name",
                DataType::Text,
            )),
        )
        .anchor(
            Anchor::builder("CH", "Character").attribute(Attribute::stat(
                "NAM",
                "name",
                DataType::Text,
            )),
        )
        .tie(
            Tie::builder("wasCast")
                .historized()
                .role(Role::anchor("AC").identifier())
                .role(Role::anchor("PR").identifier())
                .role(Role::anchor("CH"))
                .role(Role::knot("RAT")),
        )
        .build()
        .unwrap()
}

#[tokio::test]
#[ignore = "needs database"]
async fn n_ary_tie_with_knotted_role_and_composite_identifier() {
    let (db, c) = setup(film()).await;
    let mk = |e: &'static str, name: &'static str| {
        let (db, c) = (&db, &c);
        async move {
            c.entity(e)
                .unwrap()
                .insert()
                .set("name", name)
                .exec(&db.conn)
                .await
                .unwrap()
        }
    };
    let (ac, pr1, pr2) = (
        mk("Actor", "A").await,
        mk("Production", "P1").await,
        mk("Production", "P2").await,
    );
    let (ch1, ch2) = (mk("Character", "C1").await, mk("Character", "C2").await);
    let cast = c.tie("wasCast").unwrap();
    let link = |pr: i64, ch: i64, rating: &'static str, at: i64| {
        let conn = db.conn.clone();
        async move {
            cast.link()
                .role("actor", ac)
                .role("production", pr)
                .role("character", ch)
                .role("rating", rating)
                .valid_from(day(at))
                .exec(&conn)
                .await
        }
    };
    assert!(link(pr1, ch1, "good", 0).await.unwrap());
    assert!(
        link(pr2, ch1, "bad", 0).await.unwrap(),
        "another production is another link"
    );
    assert!(!link(pr1, ch1, "good", 10).await.unwrap());
    // Same actor and production, new character: replaces the earlier one from then on.
    assert!(link(pr1, ch2, "good", 100).await.unwrap());

    let now = cast
        .find()
        .role("production", pr1)
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].get("character"), Some(&Value::BigInt(ch2)));
    assert_eq!(
        now[0].get("rating"),
        Some(&Value::Text("good".into())),
        "knot roles read as labels"
    );
    let then = cast
        .find()
        .role("production", pr1)
        .linked_at(day(50))
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(then[0].get("character"), Some(&Value::BigInt(ch1)));
    assert_eq!(cast.find().history().all(&db.conn).await.unwrap().len(), 3);
    assert_eq!(
        cast.find()
            .role("rating", "bad")
            .all(&db.conn)
            .await
            .unwrap()
            .len(),
        1
    );

    let err = link(pr1, ch1, "mediocre", 0).await.unwrap_err();
    assert!(
        err.to_string()
            .contains("tie wasCast.rating has no value \"mediocre\"")
            || err.to_string().contains("rating has no value"),
        "{err}"
    );
    // Unlinking needs the whole tuple.
    let ok = cast
        .unlink()
        .role("actor", ac)
        .role("production", pr1)
        .role("character", ch2)
        .role("rating", "good")
        .valid_from(day(200))
        .exec(&db.conn)
        .await
        .unwrap();
    assert!(ok);
    assert!(
        cast.find()
            .role("production", pr1)
            .all(&db.conn)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn pure_links_and_self_referencing_ties() {
    let model = AnchorModel::builder("org")
        .anchor(Anchor::builder("PE", "Person").attribute(Attribute::stat(
            "NAM",
            "name",
            DataType::Text,
        )))
        .tie(
            Tie::builder("isParentOf")
                .role(Role::anchor("PE").named("parent").navigates("children"))
                .role(
                    Role::anchor("PE")
                        .named("child")
                        .identifier()
                        .navigates("parent"),
                ),
        )
        .tie(
            Tie::builder("knows")
                .historized()
                .role(
                    Role::anchor("PE")
                        .named("who")
                        .identifier()
                        .navigates("acquaintances"),
                )
                .role(
                    Role::anchor("PE")
                        .named("whom")
                        .identifier()
                        .navigates("known_by"),
                ),
        )
        .build()
        .unwrap();
    let (db, c) = setup(model).await;
    let person = c.entity("Person").unwrap();
    let mk = |n: &'static str| {
        let (db, person) = (&db, person);
        async move { person.insert().set("name", n).exec(&db.conn).await.unwrap() }
    };
    let (ann, bob, cid) = (mk("Ann").await, mk("Bob").await, mk("Cid").await);

    // Self ties have distinct navigations per role.
    let children = person.navigation("children").unwrap();
    let parent = person.navigation("parent").unwrap();
    assert!(!children.is_to_one() && parent.is_to_one());
    children.link(ann, bob).exec(&db.conn).await.unwrap();
    children.link(ann, cid).exec(&db.conn).await.unwrap();
    assert_eq!(
        names(&children.find_related(ann).all(&db.conn).await.unwrap()),
        ["Bob", "Cid"]
    );
    assert_eq!(
        names(&parent.find_related(bob).all(&db.conn).await.unwrap()),
        ["Ann"]
    );
    // A child has one parent: a second parent for Bob is a conflicting static link.
    let err = children.link(cid, bob).exec(&db.conn).await.unwrap_err();
    assert!(matches!(err, WriteError::StaticTie { .. }), "{err}");

    // A tie whose roles are all identifiers has no value: link and unlink are plain.
    let knows = person.navigation("acquaintances").unwrap();
    assert!(!knows.is_to_one());
    assert!(
        knows
            .link(ann, bob)
            .valid_from(day(0))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert!(
        knows
            .link(ann, cid)
            .valid_from(day(0))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert!(
        !knows
            .link(ann, bob)
            .valid_from(day(5))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert_eq!(
        names(&knows.find_related(ann).all(&db.conn).await.unwrap()),
        ["Bob", "Cid"]
    );
    assert!(
        knows
            .unlink(ann, bob)
            .valid_from(day(10))
            .exec(&db.conn)
            .await
            .unwrap()
    );
    assert_eq!(
        names(&knows.find_related(ann).all(&db.conn).await.unwrap()),
        ["Cid"]
    );
    assert_eq!(
        names(
            &knows
                .find_related(ann)
                .linked_at(day(9))
                .all(&db.conn)
                .await
                .unwrap()
        ),
        ["Bob", "Cid"]
    );
    let back = person.navigation("known_by").unwrap();
    assert_eq!(
        names(&back.find_related(cid).all(&db.conn).await.unwrap()),
        ["Ann"]
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn concurrent_relinking_never_loses_a_writer() {
    let (db, c) = setup(maritime()).await;
    let mut hs = Vec::new();
    for i in 0..8 {
        hs.push(harbour(&db, &c, &format!("H{i}")).await);
    }
    let v = vessel(&db, &c, "V").await;
    let catalog = Arc::new(c);
    let mut tasks = Vec::new();
    for (i, h) in hs.iter().copied().enumerate() {
        let (catalog, conn) = (Arc::clone(&catalog), db.conn.clone());
        tasks.push(tokio::spawn(async move {
            let nav = catalog
                .entity("Vessel")
                .unwrap()
                .navigation("home_port")
                .unwrap();
            nav.link(v, h)
                .valid_from(day(i64::try_from(i).unwrap() * 10))
                .exec(&conn)
                .await
        }));
    }
    for t in tasks {
        t.await.unwrap().expect("a locked writer never loses");
    }
    let h = catalog
        .tie("isHomePortOf")
        .unwrap()
        .find()
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(h.len(), 8);
    for w in h.windows(2) {
        assert_eq!(w[0].to, w[1].from, "no gaps or overlaps");
    }
    assert_eq!(h.last().unwrap().to, None);
}
