//! Ready-made models for tests. Enabled by the `fixtures` feature.
use crate::{Anchor, AnchorModel, Attribute, DataType, Knot, Role, Tie};

/// The maritime model from scope §3.2: five anchors, two knots, five ties.
pub fn maritime() -> AnchorModel {
    AnchorModel::builder("maritime")
        .version(1)
        .knot(Knot::builder("VTY", "VesselType").values([
            "Trawler",
            "Longliner",
            "Purse seiner",
            "Drifter",
            "Ferry",
            "Cargo",
            "Sailing",
        ]))
        .knot(Knot::builder("GTY", "GearType").values([
            "Trawl",
            "Longline",
            "Purse seine",
            "Pot",
            "Gillnet",
        ]))
        .anchor(
            Anchor::builder("VS", "Vessel")
                .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
                .attribute(Attribute::historized_knot("TYP", "vessel_type", "VTY").required())
                .attribute(Attribute::historized("FLG", "flag", DataType::Text))
                .attribute(Attribute::historized(
                    "LEN",
                    "length_m",
                    DataType::decimal(),
                ))
                .attribute(Attribute::stat("BLT", "year_built", DataType::SmallInt))
                .attribute(Attribute::stat("IMO", "imo_number", DataType::Text)),
        )
        .anchor(
            Anchor::builder("HB", "Harbour")
                .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
                .attribute(Attribute::stat("LOC", "locode", DataType::Text))
                .attribute(Attribute::historized("DEP", "depth_m", DataType::decimal()))
                .attribute(Attribute::stat(
                    "POS",
                    "position",
                    DataType::Custom("point".into()),
                )),
        )
        .anchor(
            Anchor::builder("SP", "Species")
                .attribute(Attribute::historized("NAM", "common_name", DataType::Text).required())
                .attribute(Attribute::stat("LAT", "latin_name", DataType::Text)),
        )
        .anchor(
            Anchor::builder("TR", "Trip")
                .attribute(Attribute::stat("DEP", "departed_at", DataType::Timestamp).required())
                .attribute(Attribute::stat("RET", "returned_at", DataType::Timestamp))
                .attribute(Attribute::stat_knot("GER", "gear", "GTY")),
        )
        .anchor(
            Anchor::builder("CT", "Catch").attribute(
                Attribute::historized("WGT", "weight_kg", DataType::decimal()).required(),
            ),
        )
        .tie(
            Tie::builder("isHomePortOf")
                .historized()
                .role(Role::anchor("VS").identifier().navigates("home_port"))
                .role(Role::anchor("HB").navigates("home_fleet")),
        )
        .tie(
            Tie::builder("wasMadeBy")
                .role(Role::anchor("TR").identifier().navigates("vessel"))
                .role(Role::anchor("VS").navigates("trips")),
        )
        .tie(
            Tie::builder("landedAt")
                .role(Role::anchor("TR").identifier().navigates("landing_harbour"))
                .role(Role::anchor("HB").navigates("landings")),
        )
        .tie(
            Tie::builder("wasCaughtOn")
                .role(Role::anchor("CT").identifier().navigates("trip"))
                .role(Role::anchor("TR").navigates("catches")),
        )
        .tie(
            Tie::builder("isOf")
                .role(Role::anchor("CT").identifier().navigates("species"))
                .role(Role::anchor("SP").navigates("catches")),
        )
        .build()
        .expect("the maritime fixture is valid")
}
