//! Historical data: vessels renamed, converted and re-homed over decades, harbours that get
//! dredged, and a fishing trip with its catches. Everything is written through the logical API,
//! with the dates it really happened.
use crate::model::*;
use chrono::{DateTime, TimeZone, Utc};
use rust_decimal::Decimal;
use sea_orm::{DatabaseConnection, TransactionTrait};
use seaorm_anchor::prelude::*;
use std::error::Error;

/// A date at midnight UTC.
pub fn date(y: i32, m: u32, d: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
}

/// The keys of what the seed created.
#[derive(Clone, Copy, Debug)]
pub struct Seeded {
    pub kestrel: i64,
    pub aurora: i64,
    pub zephyr: i64,
    pub grimsby: i64,
    pub peterhead: i64,
    pub aberdeen: i64,
    pub cod: i64,
    pub haddock: i64,
    pub trip: i64,
}

fn dec(units: i64, scale: u32) -> Decimal {
    Decimal::new(units, scale)
}

/// Load the historical data. Run it once on an empty database.
pub async fn seed(catalog: &Catalog, db: &DatabaseConnection) -> Result<Seeded, Box<dyn Error>> {
    // Harbours. Grimsby is dredged in 1985.
    let harbour = |name: &str, locode: &str, depth: i64| Harbour {
        id: 0,
        name: name.into(),
        locode: Some(locode.into()),
        depth_m: Some(dec(depth, 1)),
        position: None,
    };
    let grimsby = catalog
        .insert_entity(&harbour("Grimsby", "GBGRY", 75))
        .valid_from(date(1900, 1, 1))
        .exec(db)
        .await?;
    let peterhead = catalog
        .insert_entity(&harbour("Peterhead", "GBPHD", 95))
        .valid_from(date(1900, 1, 1))
        .exec(db)
        .await?;
    let aberdeen = catalog
        .insert_entity(&harbour("Aberdeen", "GBABD", 120))
        .valid_from(date(1900, 1, 1))
        .exec(db)
        .await?;
    let grimsby_dredged = Harbour {
        depth_m: Some(dec(85, 1)),
        ..harbour("Grimsby", "GBGRY", 85)
    };
    catalog
        .update_entity(grimsby, &grimsby_dredged)
        .valid_from(date(1985, 1, 1))
        .exec(db)
        .await?;

    // Species.
    let species = |name: &str, latin: &str| Species {
        id: 0,
        common_name: name.into(),
        latin_name: Some(latin.into()),
    };
    let cod = catalog
        .insert_entity(&species("Atlantic cod", "Gadus morhua"))
        .valid_from(date(1900, 1, 1))
        .exec(db)
        .await?;
    let haddock = catalog
        .insert_entity(&species("Haddock", "Melanogrammus aeglefinus"))
        .valid_from(date(1900, 1, 1))
        .exec(db)
        .await?;

    // The vessel of the scope's timeline, loaded as it was first registered.
    let kestrel_1958 = Vessel {
        id: 0,
        name: "Kestrel".into(),
        vessel_type: VesselType::Trawler,
        flag: Some("GB".into()),
        length_m: Some(dec(482, 1)),
        year_built: Some(1958),
        imo_number: None,
    };
    let kestrel = catalog
        .insert_entity(&kestrel_1958)
        .valid_from(date(1958, 6, 14))
        .exec(db)
        .await?;
    // 1974: sold and renamed. Only the name table is touched.
    let renamed = Vessel {
        name: "Silver Dawn".into(),
        ..kestrel_1958.clone()
    };
    catalog
        .update_entity(kestrel, &renamed)
        .valid_from(date(1974, 3, 1))
        .exec(db)
        .await?;
    // 1981: converted to a purse seiner and lengthened, two tables in one transaction.
    let converted = Vessel {
        vessel_type: VesselType::PurseSeiner,
        length_m: Some(dec(540, 1)),
        ..renamed
    };
    catalog
        .update_entity(kestrel, &converted)
        .valid_from(date(1981, 9, 20))
        .exec(db)
        .await?;

    let aurora = catalog
        .insert_entity(&Vessel {
            id: 0,
            name: "Aurora".into(),
            vessel_type: VesselType::Longliner,
            flag: Some("GB".into()),
            length_m: Some(dec(310, 1)),
            year_built: Some(1971),
            imo_number: None,
        })
        .valid_from(date(1971, 1, 1))
        .exec(db)
        .await?;
    let zephyr = catalog
        .insert_entity(&Vessel {
            id: 0,
            name: "Zephyr".into(),
            vessel_type: VesselType::Ferry,
            flag: None,
            length_m: None,
            year_built: Some(1990),
            imo_number: Some("IMO9205771".into()),
        })
        .valid_from(date(1990, 1, 1))
        .exec(db)
        .await?;

    // Where they were based. Kestrel moved from Grimsby to Peterhead in 1979.
    let vessels = catalog.entity("Vessel")?;
    let home = vessels.navigation("home_port")?;
    home.link(kestrel, grimsby)
        .valid_from(date(1958, 6, 14))
        .exec(db)
        .await?;
    home.link(kestrel, peterhead)
        .valid_from(date(1979, 5, 2))
        .exec(db)
        .await?;
    home.link(aurora, peterhead)
        .valid_from(date(1971, 1, 1))
        .exec(db)
        .await?;
    home.link(zephyr, aberdeen)
        .valid_from(date(1990, 1, 1))
        .exec(db)
        .await?;

    // A trip, its landing and its catches, recorded atomically.
    let txn = db.begin().await?;
    let trip = catalog
        .insert_entity(&Trip {
            id: 0,
            departed_at: date(1965, 2, 3),
            returned_at: Some(date(1965, 2, 17)),
            gear: Some(GearType::Trawl),
        })
        .exec(&txn)
        .await?;
    catalog
        .entity("Trip")?
        .navigation("vessel")?
        .link(trip, kestrel)
        .exec(&txn)
        .await?;
    catalog
        .entity("Trip")?
        .navigation("landing_harbour")?
        .link(trip, grimsby)
        .exec(&txn)
        .await?;
    for (species, kg) in [(cod, 18400), (haddock, 6200)] {
        let catch = catalog
            .insert_entity(&Catch {
                id: 0,
                weight_kg: dec(kg, 0),
            })
            .exec(&txn)
            .await?;
        catalog
            .entity("Catch")?
            .navigation("trip")?
            .link(catch, trip)
            .exec(&txn)
            .await?;
        catalog
            .entity("Catch")?
            .navigation("species")?
            .link(catch, species)
            .exec(&txn)
            .await?;
    }
    txn.commit().await?;

    Ok(Seeded {
        kestrel,
        aurora,
        zephyr,
        grimsby,
        peterhead,
        aberdeen,
        cod,
        haddock,
        trip,
    })
}

/// The keys of an earlier seed, found by name, or `None` if the database is not seeded.
pub async fn find(
    catalog: &Catalog,
    db: &DatabaseConnection,
) -> Result<Option<Seeded>, Box<dyn Error>> {
    async fn id(
        catalog: &Catalog,
        db: &DatabaseConnection,
        entity: &str,
        field: &str,
        name: &str,
    ) -> Result<Option<i64>, Box<dyn Error>> {
        let row = catalog
            .entity(entity)?
            .find()
            .select([field])
            .filter(Filter::eq(field, name))
            .one(db)
            .await?;
        Ok(row.map(|r| r.id()))
    }
    let trip = catalog
        .entity("Trip")?
        .find()
        .select(["departed_at"])
        .one(db)
        .await?
        .map(|r| r.id());
    let found = (
        id(catalog, db, "Vessel", "name", "Silver Dawn").await?,
        id(catalog, db, "Vessel", "name", "Aurora").await?,
        id(catalog, db, "Vessel", "name", "Zephyr").await?,
        id(catalog, db, "Harbour", "name", "Grimsby").await?,
        id(catalog, db, "Harbour", "name", "Peterhead").await?,
        id(catalog, db, "Harbour", "name", "Aberdeen").await?,
        id(catalog, db, "Species", "common_name", "Atlantic cod").await?,
        id(catalog, db, "Species", "common_name", "Haddock").await?,
        trip,
    );
    Ok(match found {
        (
            Some(kestrel),
            Some(aurora),
            Some(zephyr),
            Some(grimsby),
            Some(peterhead),
            Some(aberdeen),
            Some(cod),
            Some(haddock),
            Some(trip),
        ) => Some(Seeded {
            kestrel,
            aurora,
            zephyr,
            grimsby,
            peterhead,
            aberdeen,
            cod,
            haddock,
            trip,
        }),
        _ => None,
    })
}
