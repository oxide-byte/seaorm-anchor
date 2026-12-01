#![allow(missing_docs)]
//! The maritime model as a developer writes it with the derive macros (scope §3.2 a).
//! It must describe exactly the model that the builder fixture does.
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use seaorm_anchor::prelude::*;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_testing::TestDb;

#[derive(Knot, Clone, Copy, Debug, PartialEq)]
#[knot(mnemonic = "VTY", descriptor = "VesselType")]
pub enum VesselType {
    Trawler,
    Longliner,
    PurseSeiner,
    Drifter,
    Ferry,
    Cargo,
    Sailing,
}

#[derive(Knot, Clone, Copy, Debug, PartialEq)]
#[knot(mnemonic = "GTY", descriptor = "GearType")]
pub enum GearType {
    Trawl,
    Longline,
    PurseSeine,
    Pot,
    Gillnet,
}

#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "VS", descriptor = "Vessel")]
pub struct Vessel {
    pub id: AnchorId,
    #[attr(mnemonic = "NAM", historized)]
    pub name: String,
    #[attr(mnemonic = "TYP", knot = VesselType, historized)]
    pub vessel_type: VesselType,
    #[attr(mnemonic = "FLG", historized)]
    pub flag: Option<String>,
    #[attr(mnemonic = "LEN", historized)]
    pub length_m: Option<Decimal>,
    #[attr(mnemonic = "BLT", static)]
    pub year_built: Option<i16>,
    #[attr(mnemonic = "IMO", r#static)]
    pub imo_number: Option<String>,
}

#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "HB", descriptor = "Harbour")]
pub struct Harbour {
    pub id: AnchorId,
    #[attr(mnemonic = "NAM", historized)]
    pub name: String,
    #[attr(mnemonic = "LOC", static)]
    pub locode: Option<String>,
    #[attr(mnemonic = "DEP", historized)]
    pub depth_m: Option<Decimal>,
    #[attr(mnemonic = "POS", static, datatype = "custom(point)")]
    pub position: Option<String>,
}

#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "SP", descriptor = "Species")]
pub struct Species {
    pub id: AnchorId,
    #[attr(mnemonic = "NAM", historized)]
    pub common_name: String,
    #[attr(mnemonic = "LAT", static)]
    pub latin_name: Option<String>,
}

#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "TR", descriptor = "Trip")]
pub struct Trip {
    pub id: AnchorId,
    #[attr(mnemonic = "DEP", static)]
    pub departed_at: DateTime<Utc>,
    #[attr(mnemonic = "RET", static)]
    pub returned_at: Option<DateTime<Utc>>,
    #[attr(mnemonic = "GER", knot = GearType, static)]
    pub gear: Option<GearType>,
}

#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "CT", descriptor = "Catch")]
pub struct Catch {
    pub id: AnchorId,
    #[attr(mnemonic = "WGT", historized)]
    pub weight_kg: Decimal,
}

#[derive(Tie)]
#[tie(descriptor = "isHomePortOf", historized)]
pub struct HomePort {
    #[role(anchor = Vessel, identifier, navigates = "home_port")]
    pub vessel: AnchorId,
    #[role(anchor = Harbour, navigates = "home_fleet")]
    pub harbour: AnchorId,
}

#[derive(Tie)]
#[tie(descriptor = "wasMadeBy")]
pub struct TripVessel {
    #[role(anchor = Trip, identifier, navigates = "vessel")]
    pub trip: AnchorId,
    #[role(anchor = Vessel, navigates = "trips")]
    pub vessel: AnchorId,
}

#[derive(Tie)]
#[tie(descriptor = "landedAt")]
pub struct TripLanding {
    #[role(anchor = Trip, identifier, navigates = "landing_harbour")]
    pub trip: AnchorId,
    #[role(anchor = Harbour, navigates = "landings")]
    pub harbour: AnchorId,
}

#[derive(Tie)]
#[tie(descriptor = "wasCaughtOn")]
pub struct CatchTrip {
    #[role(anchor = Catch, identifier, navigates = "trip")]
    pub catch: AnchorId,
    #[role(anchor = Trip, navigates = "catches")]
    pub trip: AnchorId,
}

#[derive(Tie)]
#[tie(descriptor = "isOf")]
pub struct CatchSpecies {
    #[role(anchor = Catch, identifier, navigates = "species")]
    pub catch: AnchorId,
    #[role(anchor = Species, navigates = "catches")]
    pub species: AnchorId,
}

fn model() -> AnchorModel {
    AnchorModel::builder("maritime")
        .with_knot::<VesselType>()
        .with_knot::<GearType>()
        .with_anchor::<Vessel>()
        .with_anchor::<Harbour>()
        .with_anchor::<Species>()
        .with_anchor::<Trip>()
        .with_anchor::<Catch>()
        .with_tie::<HomePort>()
        .with_tie::<TripVessel>()
        .with_tie::<TripLanding>()
        .with_tie::<CatchTrip>()
        .with_tie::<CatchSpecies>()
        .build()
        .expect("the derived model is valid")
}

#[test]
fn macros_and_builder_describe_the_same_model() {
    let derived = model();
    let built = maritime();
    assert_eq!(derived.fingerprint(), built.fingerprint());
    assert_eq!(derived.canonical_form(), built.canonical_form());
}

#[test]
fn the_derived_model_plans_the_same_schema() {
    let a = seaorm_anchor::postgres::plan(&model(), AnchorNaming)
        .unwrap()
        .to_sql();
    let b = seaorm_anchor::postgres::plan(&maritime(), AnchorNaming)
        .unwrap()
        .to_sql();
    assert_eq!(a, b);
}

#[test]
fn knot_labels_default_to_sentence_case() {
    assert_eq!(KnotEnum::label(&VesselType::PurseSeiner), "Purse seiner");
    assert_eq!(KnotEnum::label(&GearType::PurseSeine), "Purse seine");
    assert_eq!(
        VesselType::from_label("Purse seiner"),
        Some(VesselType::PurseSeiner)
    );
    assert_eq!(VesselType::from_label("Submarine"), None);
    assert_eq!(Value::from(GearType::Pot), Value::Text("Pot".into()));
}

#[test]
fn columns_name_the_logical_fields() {
    assert_eq!(vessel::Column::Id.name(), "id");
    assert_eq!(vessel::Column::VesselType.name(), "vessel_type");
    assert_eq!(vessel::Column::LengthM.name(), "length_m");
    assert_eq!(
        vessel::Column::Name.eq("Kestrel"),
        Filter::eq("name", "Kestrel")
    );
    assert_eq!(
        vessel::Column::YearBuilt.between(1950i16, 1960i16),
        Filter::between("year_built", 1950i16, 1960i16)
    );
}

#[test]
fn the_catalog_knows_the_derived_types() {
    let catalog = Catalog::new(model(), AnchorNaming).unwrap();
    let sql = catalog
        .find::<Vessel>()
        .filter(vessel::Column::VesselType.eq(VesselType::Trawler))
        .order_by_asc(vessel::Column::Name)
        .into_select()
        .sql()
        .unwrap();
    assert!(
        sql.contains("'Trawler'") && sql.contains("ORDER BY"),
        "{sql}"
    );
}

// ---- Against the database ----

async fn database() -> (TestDb, Catalog) {
    let db = TestDb::new().await;
    let mut model = model();
    model = db.rehome(model);
    let catalog = Catalog::new(model, AnchorNaming).unwrap();
    db.run(&catalog.plan().statements()).await.unwrap();
    (db, catalog)
}

fn kestrel() -> Vessel {
    Vessel {
        id: 0,
        name: "Kestrel".into(),
        vessel_type: VesselType::Trawler,
        flag: Some("GB".into()),
        length_m: Some(Decimal::new(482, 1)),
        year_built: Some(1958),
        imo_number: None,
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn typed_insert_read_filter_and_update() {
    let (db, c) = database().await;
    let id = c.insert_entity(&kestrel()).exec(&db.conn).await.unwrap();
    c.insert_entity(&Vessel {
        name: "Aurora".into(),
        vessel_type: VesselType::PurseSeiner,
        flag: None,
        length_m: None,
        year_built: Some(1971),
        ..kestrel()
    })
    .exec(&db.conn)
    .await
    .unwrap();

    // Read it back as the same struct, with the key filled in.
    let read = c
        .find_by_id::<Vessel>(id)
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read, Vessel { id, ..kestrel() });

    // Typed columns and knot enums in filters, ordering and paging.
    let trawlers = c
        .find::<Vessel>()
        .filter(vessel::Column::VesselType.eq(VesselType::Trawler))
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(trawlers.len(), 1);
    let by_name = c
        .find::<Vessel>()
        .order_by_asc(vessel::Column::Name)
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(
        by_name.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
        ["Aurora", "Kestrel"]
    );
    let old = c
        .find::<Vessel>()
        .filter(
            vessel::Column::YearBuilt
                .lt(1960i16)
                .and(vessel::Column::Flag.is_not_null()),
        )
        .count(&db.conn)
        .await
        .unwrap();
    assert_eq!(old, 1);

    // Updating from a struct writes only what changed.
    let report = c
        .update_entity(
            id,
            &Vessel {
                name: "Silver Dawn".into(),
                ..read.clone()
            },
        )
        .exec(&db.conn)
        .await
        .unwrap();
    assert_eq!(report.written, ["name"]);
    assert_eq!(
        c.find_by_id::<Vessel>(id)
            .one(&db.conn)
            .await
            .unwrap()
            .unwrap()
            .name,
        "Silver Dawn"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn typed_reads_of_other_entities_and_missing_values() {
    let (db, c) = database().await;
    let id = c
        .insert_entity(&Harbour {
            id: 0,
            name: "Grimsby".into(),
            locode: Some("GBGRY".into()),
            depth_m: None,
            position: None,
        })
        .exec(&db.conn)
        .await
        .unwrap();
    let h = c
        .find_by_id::<Harbour>(id)
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (h.name.as_str(), h.locode.as_deref(), h.depth_m),
        ("Grimsby", Some("GBGRY"), None)
    );

    // A required field with no stored value is an error that names the field.
    let mut v = kestrel();
    v.imo_number = Some("IMO1".into());
    let vid = c.insert_entity(&v).exec(&db.conn).await.unwrap();
    c.entity_close_for_test(vid, &db).await;
    let err = c.find_by_id::<Vessel>(vid).one(&db.conn).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "Vessel.name has no value, but the Rust field is not an Option"
    );
}

trait CloseForTest {
    async fn entity_close_for_test(&self, id: i64, db: &TestDb);
}

impl CloseForTest for Catalog {
    async fn entity_close_for_test(&self, id: i64, db: &TestDb) {
        self.entity("Vessel")
            .unwrap()
            .close(id)
            .exec(&db.conn)
            .await
            .unwrap();
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn typed_history_as_of_and_changes() {
    use chrono::TimeZone;
    let ymd = |y, m, d| Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap();
    let (db, c) = database().await;
    let id = c
        .insert_entity(&kestrel())
        .valid_from(ymd(1958, 6, 14))
        .exec(&db.conn)
        .await
        .unwrap();
    let silver = Vessel {
        id,
        name: "Silver Dawn".into(),
        ..kestrel()
    };
    c.update_entity(id, &silver)
        .valid_from(ymd(1974, 3, 1))
        .exec(&db.conn)
        .await
        .unwrap();
    let purse = Vessel {
        vessel_type: VesselType::PurseSeiner,
        length_m: Some(Decimal::new(540, 1)),
        ..silver.clone()
    };
    c.update_entity(id, &purse)
        .valid_from(ymd(1981, 9, 20))
        .exec(&db.conn)
        .await
        .unwrap();

    // The life story as typed states.
    let story = c
        .find_by_id::<Vessel>(id)
        .history()
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(story.len(), 3);
    assert_eq!(
        (story[0].value.name.as_str(), story[0].value.vessel_type),
        ("Kestrel", VesselType::Trawler)
    );
    assert_eq!(
        (story[1].value.name.as_str(), story[1].valid_from),
        ("Silver Dawn", ymd(1974, 3, 1))
    );
    assert_eq!(
        (story[2].value.vessel_type, story[2].valid_to),
        (VesselType::PurseSeiner, None)
    );

    // The same struct as it was in 1975, and as of an instant before it existed.
    let in_1975 = c
        .find_by_id::<Vessel>(id)
        .as_of(ymd(1975, 1, 1))
        .one(&db.conn)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (in_1975.name.as_str(), in_1975.vessel_type),
        ("Silver Dawn", VesselType::Trawler)
    );
    assert_eq!(in_1975.length_m, Some(Decimal::new(482, 1)));
    let err = c
        .find_by_id::<Vessel>(id)
        .as_of(ymd(1950, 1, 1))
        .strict()
        .one(&db.conn)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("no recorded history before"),
        "{err}"
    );

    // What changed across the 1970s.
    let changes = c
        .find::<Vessel>()
        .changed_between(ymd(1970, 1, 1), ymd(1980, 1, 1))
        .all(&db.conn)
        .await
        .unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].changed, ["name"]);
    assert_eq!(changes[0].before.as_ref().unwrap().name, "Kestrel");
    assert_eq!(changes[0].after.as_ref().unwrap().name, "Silver Dawn");
}
