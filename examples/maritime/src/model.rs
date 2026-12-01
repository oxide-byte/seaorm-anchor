//! The model, as a developer writes it: knots, anchors and ties. No table is named here.
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use seaorm_anchor::prelude::*;

/// Kinds of vessel. A knot: a small immutable lookup, stored in its own table.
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

/// Kinds of fishing gear.
#[derive(Knot, Clone, Copy, Debug, PartialEq)]
#[knot(mnemonic = "GTY", descriptor = "GearType")]
pub enum GearType {
    Trawl,
    Longline,
    PurseSeine,
    Pot,
    Gillnet,
}

/// A vessel. Each field is its own table with its own history, except where it is `static`.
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
    #[attr(mnemonic = "IMO", static)]
    pub imo_number: Option<String>,
}

/// A harbour. Dredging changes its depth over time.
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

/// A species of fish.
#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "SP", descriptor = "Species")]
pub struct Species {
    pub id: AnchorId,
    #[attr(mnemonic = "NAM", historized)]
    pub common_name: String,
    #[attr(mnemonic = "LAT", static)]
    pub latin_name: Option<String>,
}

/// A fishing trip.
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

/// A landed catch. Weights get corrected, so they are historized.
#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "CT", descriptor = "Catch")]
pub struct Catch {
    pub id: AnchorId,
    #[attr(mnemonic = "WGT", historized)]
    pub weight_kg: Decimal,
}

/// Where a vessel is based. It changes over time, so the tie is historized.
#[derive(Tie)]
#[tie(descriptor = "isHomePortOf", historized)]
pub struct HomePort {
    #[role(anchor = Vessel, identifier, navigates = "home_port")]
    pub vessel: AnchorId,
    #[role(anchor = Harbour, navigates = "home_fleet")]
    pub harbour: AnchorId,
}

/// The vessel that made a trip. A trip never changes vessel, so the tie is static.
#[derive(Tie)]
#[tie(descriptor = "wasMadeBy")]
pub struct TripVessel {
    #[role(anchor = Trip, identifier, navigates = "vessel")]
    pub trip: AnchorId,
    #[role(anchor = Vessel, navigates = "trips")]
    pub vessel: AnchorId,
}

/// The harbour a trip landed at.
#[derive(Tie)]
#[tie(descriptor = "landedAt")]
pub struct TripLanding {
    #[role(anchor = Trip, identifier, navigates = "landing_harbour")]
    pub trip: AnchorId,
    #[role(anchor = Harbour, navigates = "landings")]
    pub harbour: AnchorId,
}

/// The trip a catch was made on.
#[derive(Tie)]
#[tie(descriptor = "wasCaughtOn")]
pub struct CatchTrip {
    #[role(anchor = Catch, identifier, navigates = "trip")]
    pub catch: AnchorId,
    #[role(anchor = Trip, navigates = "catches")]
    pub trip: AnchorId,
}

/// The species of a catch.
#[derive(Tie)]
#[tie(descriptor = "isOf")]
pub struct CatchSpecies {
    #[role(anchor = Catch, identifier, navigates = "species")]
    pub catch: AnchorId,
    #[role(anchor = Species, navigates = "catches")]
    pub species: AnchorId,
}

/// The model for objects in `schema`.
pub fn model_in(schema: &str) -> AnchorModel {
    AnchorModel::builder(schema)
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
        .expect("the maritime model is valid")
}

/// The model in the `maritime` schema.
pub fn model() -> AnchorModel {
    model_in("maritime")
}
