//! Evolution against a real database. Run with `just test-integration`.
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use sea_orm_migration::prelude::*;
use seaorm_anchor_migration::{
    DriftError, Evolution, EvolveError, EvolveFromDatabaseError, Force, ModelVersion, evolve,
    evolve_from_database, initial, migrations, recorded, verify,
};
use seaorm_anchor_model::fixtures::maritime_version;
use seaorm_anchor_model::{AnchorModel, AnchorNaming, Descriptor, ReadableNaming};
use seaorm_anchor_orm::{Catalog, Filter};
use seaorm_anchor_testing::TestDb;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::str::FromStr;

fn ymd(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

fn at(db: &TestDb, version: u8) -> AnchorModel {
    db.rehome(maritime_version(version))
}

fn step(old: &AnchorModel, new: &AnchorModel) -> Evolution {
    evolve(old, &AnchorNaming, new, &AnchorNaming, &Force::none()).unwrap()
}

async fn apply(db: &TestDb, evo: &Evolution) {
    db.run(&evo.up_sql()).await.unwrap();
}

async fn roll_back(db: &TestDb, evo: &Evolution) {
    db.run(&evo.down_sql().unwrap()).await.unwrap();
}

fn catalog(model: &AnchorModel) -> Catalog {
    Catalog::new(model.clone(), AnchorNaming).unwrap()
}

/// Row counts of every base table of the schema except the model history.
async fn counts(db: &TestDb) -> BTreeMap<String, i64> {
    let s = db.schema();
    let mut out = BTreeMap::new();
    for t in db
        .strings(&format!(
            "select table_name::text from information_schema.tables where table_schema = '{s}' \
             and table_type = 'BASE TABLE' and table_name <> 'anchor_model_history'"
        ))
        .await
    {
        out.insert(
            t.clone(),
            db.scalar_i64(&format!("select count(*) from {s}.{t}"))
                .await,
        );
    }
    out
}

async fn columns_of(db: &TestDb, table: &str) -> Vec<String> {
    db.strings(&format!(
        "select column_name::text from information_schema.columns where table_schema = '{}' \
         and table_name = '{table}' order by ordinal_position",
        db.schema()
    ))
    .await
}

/// A model edited through its JSON form, with a new version.
fn edit(model: &AnchorModel, version: u32, f: impl FnOnce(&mut Value)) -> AnchorModel {
    let mut v = serde_json::to_value(model).unwrap();
    v["version"] = json!(version);
    f(&mut v);
    serde_json::from_value(v).unwrap()
}

fn attr<'a>(v: &'a mut Value, anchor: &str, mnemonic: &str) -> &'a mut Value {
    v["anchors"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["mnemonic"] == anchor)
        .unwrap()["attributes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["mnemonic"] == mnemonic)
        .unwrap()
}

/// Kestrel with its history, a harbour, a trip and a catch, through the version 1 runtime.
async fn seed_v1(db: &TestDb, c: &Catalog) -> i64 {
    let h = c.entity("Harbour").unwrap();
    let grimsby = h
        .insert()
        .set("name", "Grimsby")
        .valid_from(ymd(1900, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let v = c.entity("Vessel").unwrap();
    let id = v
        .insert()
        .set("name", "Kestrel")
        .set("vessel_type", "Trawler")
        .set("length_m", Decimal::from_str("48.2").unwrap())
        .set("flag", "GB")
        .set("year_built", 1958)
        .set("imo_number", "IMO-1")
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
    v.navigation("home_port")
        .unwrap()
        .link(id, grimsby)
        .valid_from(ymd(1958, 6, 14))
        .exec(&db.conn)
        .await
        .unwrap();
    let trip = c
        .entity("Trip")
        .unwrap()
        .insert()
        .set("departed_at", ymd(1965, 2, 3))
        .set("gear", "Trawl")
        .exec(&db.conn)
        .await
        .unwrap();
    c.entity("Trip")
        .unwrap()
        .navigation("vessel")
        .unwrap()
        .link(trip, id)
        .exec(&db.conn)
        .await
        .unwrap();
    let catch = c
        .entity("Catch")
        .unwrap()
        .insert()
        .set("weight_kg", Decimal::from(900))
        .exec(&db.conn)
        .await
        .unwrap();
    c.entity("Catch")
        .unwrap()
        .navigation("trip")
        .unwrap()
        .link(catch, trip)
        .exec(&db.conn)
        .await
        .unwrap();
    id
}

async fn name_in(c: &Catalog, db: &TestDb, id: i64, t: DateTime<Utc>) -> Option<String> {
    c.entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["name"])
        .as_of(t)
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap()
        .value("name")
        .unwrap()
}

#[tokio::test]
#[ignore = "needs database"]
async fn three_versions_keep_existing_data_and_views_correct() {
    let db = TestDb::new().await;
    let (m1, m2, m3) = (at(&db, 1), at(&db, 2), at(&db, 3));
    apply(&db, &initial(&m1, &AnchorNaming).unwrap()).await;
    let c1 = catalog(&m1);
    let id = seed_v1(&db, &c1).await;
    let before = counts(&db).await;

    // Version 2: new attributes, a knot value, an anchor and a tie.
    let to_v2 = step(&m1, &m2);
    apply(&db, &to_v2).await;
    let after = counts(&db).await;
    for (table, n) in &before {
        // The knot gets its new value, every other table keeps its rows.
        let expected = if table == "vty_vessel_type" {
            n + 1
        } else {
            *n
        };
        assert_eq!(after[table], expected, "existing table {table}");
    }
    let c2 = catalog(&m2);
    assert_eq!(
        name_in(&c2, &db, id, ymd(1960, 1, 1)).await.as_deref(),
        Some("Kestrel"),
        "history is intact"
    );
    assert_eq!(
        name_in(&c2, &db, id, ymd(2000, 1, 1)).await.as_deref(),
        Some("Silver Dawn")
    );
    let v = c2.entity("Vessel").unwrap();
    v.update(id)
        .set("speed_kn", Decimal::from_str("12.5").unwrap())
        .set("call_sign", "GKFR")
        .set("vessel_type", "Ferry")
        .valid_from(ymd(1990, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let crew = c2
        .entity("Crew")
        .unwrap()
        .insert()
        .set("name", "Ann")
        .valid_from(ymd(1975, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    c2.entity("Crew")
        .unwrap()
        .navigation("ship")
        .unwrap()
        .link(crew, id)
        .valid_from(ymd(1975, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let row = v
        .find_by_id(id)
        .select(["call_sign", "speed_kn", "vessel_type", "name"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.value::<String>("call_sign").unwrap().as_deref(),
        Some("GKFR")
    );
    assert_eq!(
        row.value::<String>("vessel_type").unwrap().as_deref(),
        Some("Ferry")
    );
    // The generated view and functions follow the new attributes.
    let s = db.schema();
    assert!(
        columns_of(&db, "lvs_vessel")
            .await
            .contains(&"speed_kn".to_owned())
    );
    assert_eq!(
        db.strings(&format!(
            "select call_sign from {s}.lvs_vessel where vs_id = {id}"
        ))
        .await,
        ["GKFR"]
    );
    assert_eq!(
        db.strings(&format!(
            "select name from {s}.pvs_vessel('1960-01-01') where vs_id = {id}"
        ))
        .await,
        ["Kestrel"]
    );
    assert_eq!(recorded(&db.conn, s).await.unwrap().unwrap().version, 2);
    verify(&db.conn, &m2, &AnchorNaming).await.unwrap();

    // Version 3: a knot, a knotted attribute, another tie, and a navigation renamed.
    let to_v3 = step(&m2, &m3);
    apply(&db, &to_v3).await;
    let c3 = catalog(&m3);
    assert_eq!(
        name_in(&c3, &db, id, ymd(1960, 1, 1)).await.as_deref(),
        Some("Kestrel")
    );
    let columns = columns_of(&db, "lvs_vessel").await;
    assert!(
        columns.contains(&"port_id".to_owned()) && !columns.contains(&"home_port_id".to_owned()),
        "{columns:?}"
    );
    assert!(
        db.scalar_i64(&format!(
            "select port_id from {s}.lvs_vessel where vs_id = {id}"
        ))
        .await
            > 0
    );
    let crew_e = c3.entity("Crew").unwrap();
    crew_e
        .update(crew)
        .set("rank", "Mate")
        .valid_from(ymd(1980, 1, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let rank = crew_e
        .find_by_id(crew)
        .select(["rank"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        rank.value::<String>("rank").unwrap().as_deref(),
        Some("Mate")
    );
    let port = c3.entity("Vessel").unwrap().navigation("port").unwrap();
    assert_eq!(
        port.find_related(id)
            .select(["name"])
            .all(&db.conn)
            .await
            .unwrap()
            .len(),
        1
    );
    verify(&db.conn, &m3, &AnchorNaming).await.unwrap();

    // Rolling back restores the earlier schema and keeps the data that is still modelled.
    roll_back(&db, &to_v3).await;
    verify(&db.conn, &m2, &AnchorNaming).await.unwrap();
    assert!(
        columns_of(&db, "lvs_vessel")
            .await
            .contains(&"home_port_id".to_owned())
    );
    assert_eq!(db.scalar_i64(&format!("select count(*) from pg_class where relname = 'rnk_rank' and relnamespace = '{s}'::regnamespace")).await, 0);
    assert_eq!(
        name_in(&c2, &db, id, ymd(1960, 1, 1)).await.as_deref(),
        Some("Kestrel")
    );
    roll_back(&db, &to_v2).await;
    verify(&db.conn, &m1, &AnchorNaming).await.unwrap();
    assert_eq!(
        name_in(&c1, &db, id, ymd(1960, 1, 1)).await.as_deref(),
        Some("Kestrel")
    );
    // The tables are the ones version 1 had again. Rows written in version 2 stay where they
    // still fit: the vessel's type history now has the row for the conversion.
    let now = counts(&db).await;
    assert_eq!(
        now.keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>()
    );
    assert_eq!(
        now["vs_typ_vessel_vessel_type"],
        before["vs_typ_vessel_vessel_type"] + 1
    );
    assert_eq!(now["vs_nam_vessel_name"], before["vs_nam_vessel_name"]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_rollback_refuses_to_remove_a_knot_value_that_data_uses() {
    let db = TestDb::new().await;
    let (m1, m2) = (at(&db, 1), at(&db, 2));
    apply(&db, &initial(&m1, &AnchorNaming).unwrap()).await;
    let to_v2 = step(&m1, &m2);
    apply(&db, &to_v2).await;
    let c2 = catalog(&m2);
    c2.entity("Vessel")
        .unwrap()
        .insert()
        .set("name", "Tow")
        .set("vessel_type", "Tug")
        .exec(&db.conn)
        .await
        .unwrap();
    let err = db.run(&to_v2.down_sql().unwrap()).await.unwrap_err();
    assert_eq!(
        seaorm_anchor_testing::sqlstate(&err).as_deref(),
        Some("23503"),
        "{err}"
    );
}

/// What a deployment looks like, without the schema name: tables, columns, constraints,
/// indexes, views and functions.
async fn shape(db: &TestDb) -> Vec<String> {
    let s = db.schema();
    let mut out = Vec::new();
    out.extend(
        db.strings(&format!(
            "select table_name || '.' || column_name || ' ' || data_type || ' ' || is_nullable \
             from information_schema.columns where table_schema = '{s}' and table_name <> 'anchor_model_history'"
        ))
        .await,
    );
    out.extend(
        db.strings(&format!(
            "select conrelid::regclass::text || ' ' || conname || ' ' || pg_get_constraintdef(oid) \
             from pg_constraint where connamespace = '{s}'::regnamespace and conrelid::regclass::text <> '{s}.anchor_model_history'"
        ))
        .await,
    );
    out.extend(db.strings(&format!("select indexdef from pg_indexes where schemaname = '{s}' and tablename <> 'anchor_model_history'")).await);
    out.extend(
        db.strings(&format!(
            "select viewname || ' ' || definition from pg_views where schemaname = '{s}'"
        ))
        .await,
    );
    out.extend(db.strings(&format!("select proname || ' ' || pg_get_functiondef(oid) from pg_proc where pronamespace = '{s}'::regnamespace")).await);
    out.extend(
        db.strings(&format!("select 'seed ' || value from {s}.vty_vessel_type"))
            .await,
    );
    let mut out: Vec<String> = out.into_iter().map(|l| l.replace(s, "SCHEMA")).collect();
    out.sort();
    out
}

#[tokio::test]
#[ignore = "needs database"]
async fn evolving_ends_up_exactly_like_a_fresh_deployment() {
    let (fresh, evolved, jumped) = (
        TestDb::new().await,
        TestDb::new().await,
        TestDb::new().await,
    );
    apply(&fresh, &initial(&at(&fresh, 3), &AnchorNaming).unwrap()).await;

    let (a1, a2, a3) = (at(&evolved, 1), at(&evolved, 2), at(&evolved, 3));
    apply(&evolved, &initial(&a1, &AnchorNaming).unwrap()).await;
    apply(&evolved, &step(&a1, &a2)).await;
    apply(&evolved, &step(&a2, &a3)).await;

    // Skipping version 2 gives the same result.
    let (j1, j3) = (at(&jumped, 1), at(&jumped, 3));
    apply(&jumped, &initial(&j1, &AnchorNaming).unwrap()).await;
    apply(&jumped, &step(&j1, &j3)).await;

    let expected = shape(&fresh).await;
    assert!(expected.len() > 100, "the comparison looks at something");
    assert_eq!(shape(&evolved).await, expected, "v1, v2, v3");
    assert_eq!(shape(&jumped).await, expected, "v1, v3");
}

#[tokio::test]
#[ignore = "needs database"]
async fn the_database_records_what_it_holds() {
    let db = TestDb::new().await;
    let (m1, m2, m3) = (at(&db, 1), at(&db, 2), at(&db, 3));
    let s = db.schema().to_owned();
    assert!(
        recorded(&db.conn, &s).await.unwrap().is_none(),
        "nothing deployed yet"
    );
    assert!(matches!(
        verify(&db.conn, &m1, &AnchorNaming).await,
        Err(DriftError::NotDeployed(_))
    ));

    apply(&db, &initial(&m1, &AnchorNaming).unwrap()).await;
    apply(&db, &step(&m1, &m2)).await;
    let r = recorded(&db.conn, &s).await.unwrap().unwrap();
    assert_eq!((r.version, r.naming.as_str()), (2, "anchor"));
    assert_eq!(r.model.fingerprint(), m2.fingerprint());

    // The code is behind or ahead, or uses other names.
    let err = verify(&db.conn, &m1, &AnchorNaming).await.unwrap_err();
    assert!(
        matches!(
            err,
            DriftError::ModelDiffers {
                recorded: 2,
                code: 1,
                ..
            }
        ),
        "{err}"
    );
    assert!(matches!(
        verify(&db.conn, &m3, &AnchorNaming).await,
        Err(DriftError::ModelDiffers { .. })
    ));
    let err = verify(&db.conn, &m2, &ReadableNaming).await.unwrap_err();
    assert!(err.to_string().contains("would rename objects"), "{err}");

    // Planning from the database gives the same migration as planning from the old model.
    let from_db = evolve_from_database(&db.conn, &m3, &AnchorNaming, &Force::none())
        .await
        .unwrap();
    assert_eq!(from_db, step(&m2, &m3));
    let err = evolve_from_database(&db.conn, &m3, &ReadableNaming, &Force::none())
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            EvolveFromDatabaseError::Evolve(EvolveError::NamingChanged(_))
        ),
        "{err}"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_forced_removal_drops_the_attribute_and_keeps_the_rest() {
    let db = TestDb::new().await;
    let m1 = at(&db, 1);
    apply(&db, &initial(&m1, &AnchorNaming).unwrap()).await;
    let id = seed_v1(&db, &catalog(&m1)).await;
    let without_flag = edit(&m1, 2, |v| {
        v["anchors"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["mnemonic"] == "VS")
            .unwrap()["attributes"]
            .as_array_mut()
            .unwrap()
            .retain(|a| a["mnemonic"] != "FLG");
    });
    assert!(
        evolve(
            &m1,
            &AnchorNaming,
            &without_flag,
            &AnchorNaming,
            &Force::none()
        )
        .is_err()
    );
    let evo = evolve(
        &m1,
        &AnchorNaming,
        &without_flag,
        &AnchorNaming,
        &Force::none().allow_drops(),
    )
    .unwrap();
    apply(&db, &evo).await;

    let s = db.schema();
    assert_eq!(db.scalar_i64(&format!("select count(*) from pg_class where relname = 'vs_flg_vessel_flag' and relnamespace = '{s}'::regnamespace")).await, 0);
    assert!(
        !columns_of(&db, "lvs_vessel")
            .await
            .contains(&"flag".to_owned())
    );
    let c2 = catalog(&without_flag);
    assert_eq!(
        name_in(&c2, &db, id, ymd(1960, 1, 1)).await.as_deref(),
        Some("Kestrel")
    );
    // Data destroyed by a migration cannot be brought back by rolling it back.
    assert!(
        evo.down_sql()
            .unwrap_err()
            .to_string()
            .contains("cannot be rolled back")
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn static_becomes_historized_and_back_with_the_data_kept_as_far_as_possible() {
    let db = TestDb::new().await;
    let m1 = at(&db, 1);
    apply(&db, &initial(&m1, &AnchorNaming).unwrap()).await;
    let id = seed_v1(&db, &catalog(&m1)).await;
    let s = db.schema();

    let historized = edit(&m1, 2, |v| {
        attr(v, "VS", "IMO")["kind"] = json!("Historized")
    });
    let evo = evolve(
        &m1,
        &AnchorNaming,
        &historized,
        &AnchorNaming,
        &Force::none().allow_historization_changes(),
    )
    .unwrap();
    apply(&db, &evo).await;
    let c2 = catalog(&historized);
    let v = c2.entity("Vessel").unwrap();
    let row = v
        .find_by_id(id)
        .select(["imo_number"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.value::<String>("imo_number").unwrap().as_deref(),
        Some("IMO-1"),
        "the value survived"
    );
    // The existing value now has an open interval that started when it was loaded.
    assert_eq!(db.scalar_i64(&format!("select count(*) from {s}.vs_imo_vessel_imo_number where upper_inf(valid_during) and lower(valid_during) <= now()")).await, 1);
    // It behaves like any historized attribute from now on, and the database enforces it.
    v.update(id)
        .set("imo_number", "IMO-2")
        .valid_from(Utc::now() + chrono::Duration::days(1))
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.vs_imo_vessel_imo_number"
        ))
        .await,
        2
    );
    assert!(db
        .exec(&format!("insert into {s}.vs_imo_vessel_imo_number (vs_id, value, valid_during) values ({id}, 'X', tstzrange(now(), null))"))
        .await
        .is_err());
    assert!(
        columns_of(&db, "vs_imo_vessel_imo_number")
            .await
            .contains(&"valid_during".to_owned())
    );

    // Back to static: only the current value stays.
    let back = edit(&historized, 3, |v| {
        attr(v, "VS", "IMO")["kind"] = json!("Static")
    });
    let evo = evolve(
        &historized,
        &AnchorNaming,
        &back,
        &AnchorNaming,
        &Force::all(),
    )
    .unwrap();
    apply(&db, &evo).await;
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.vs_imo_vessel_imo_number"
        ))
        .await,
        1
    );
    assert!(
        !columns_of(&db, "vs_imo_vessel_imo_number")
            .await
            .contains(&"valid_during".to_owned())
    );
    let c3 = catalog(&back);
    let row = c3
        .entity("Vessel")
        .unwrap()
        .find_by_id(id)
        .select(["imo_number"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.value::<String>("imo_number").unwrap().as_deref(),
        Some("IMO-2")
    );
    verify(&db.conn, &back, &AnchorNaming).await.unwrap();
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_forced_knot_value_edit_updates_the_label() {
    let db = TestDb::new().await;
    let m1 = at(&db, 1);
    apply(&db, &initial(&m1, &AnchorNaming).unwrap()).await;
    let c1 = catalog(&m1);
    let t = c1
        .entity("Trip")
        .unwrap()
        .insert()
        .set("departed_at", ymd(1965, 1, 1))
        .set("gear", "Pot")
        .exec(&db.conn)
        .await
        .unwrap();
    let renamed = edit(&m1, 2, |v| {
        v["knots"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|k| k["mnemonic"] == "GTY")
            .unwrap()["values"][3]["value"] = json!("Creel");
    });
    let evo = evolve(
        &m1,
        &AnchorNaming,
        &renamed,
        &AnchorNaming,
        &Force::none().allow_knot_value_edits(),
    )
    .unwrap();
    apply(&db, &evo).await;
    let c2 = catalog(&renamed);
    let row = c2
        .entity("Trip")
        .unwrap()
        .find_by_id(t)
        .select(["gear"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        row.value::<String>("gear").unwrap().as_deref(),
        Some("Creel"),
        "rows keep their id, the label follows"
    );
    roll_back(&db, &evo).await;
    let row = c1
        .entity("Trip")
        .unwrap()
        .find_by_id(t)
        .select(["gear"])
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.value::<String>("gear").unwrap().as_deref(), Some("Pot"));
    assert_eq!(
        c1.entity("Trip")
            .unwrap()
            .find()
            .filter(Filter::eq("gear", "Pot"))
            .count(&db.conn)
            .await
            .unwrap(),
        1
    );
}

// ---- sea-orm-migration ----

const MIGRATOR_SCHEMA: &str = "it_migrator";

fn versions() -> Vec<ModelVersion> {
    [1u8, 2, 3]
        .into_iter()
        .map(|n| {
            let mut m = maritime_version(n);
            m.schema = Descriptor::new(MIGRATOR_SCHEMA).unwrap();
            ModelVersion::new(format!("m2026120{n}_000001_maritime_v{n}"), m)
        })
        .collect()
}

struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        migrations(&AnchorNaming, versions()).expect("the versions are valid")
    }

    fn migration_table_name() -> DynIden {
        Alias::new("seaql_migrations_anchor_test").into_iden()
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_sea_orm_migrator_runs_the_versions_up_and_down() {
    let db = TestDb::new().await;
    for sql in [
        format!("drop schema if exists {MIGRATOR_SCHEMA} cascade"),
        "drop table if exists seaql_migrations_anchor_test".to_owned(),
    ] {
        db.exec(&sql).await.unwrap();
    }

    Migrator::up(&db.conn, None).await.unwrap();
    let latest = versions().pop().unwrap().model;
    verify(&db.conn, &latest, &AnchorNaming).await.unwrap();
    assert_eq!(
        Migrator::get_applied_migrations(&db.conn)
            .await
            .unwrap()
            .len(),
        3
    );

    Migrator::down(&db.conn, Some(1)).await.unwrap();
    let v2 = versions().remove(1).model;
    verify(&db.conn, &v2, &AnchorNaming).await.unwrap();
    Migrator::up(&db.conn, None).await.unwrap();
    verify(&db.conn, &latest, &AnchorNaming).await.unwrap();

    Migrator::down(&db.conn, None).await.unwrap();
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from pg_namespace where nspname = '{MIGRATOR_SCHEMA}'"
        ))
        .await,
        0,
        "rolling back the first migration removes the schema"
    );
    db.exec("drop table if exists seaql_migrations_anchor_test")
        .await
        .unwrap();
}
