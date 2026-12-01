//! Ready-made models for tests. Enabled by the `fixtures` feature.
use crate::{Anchor, AnchorModel, Attribute, DataType, Knot, Role, Tie};

/// The maritime model from scope §3.2: five anchors, two knots, five ties.
pub fn maritime() -> AnchorModel {
    maritime_version(1)
}

/// The maritime model at one of three revisions, for evolution tests.
///
/// - **1** is [`maritime`].
/// - **2** adds the knot value `Tug`, the `call_sign` and `speed_kn` attributes of `Vessel`,
///   the `Crew` anchor and the historized tie `servedOn`.
/// - **3** adds the knot `Rank`, a knotted `rank` attribute of `Crew`, the static tie
///   `wasCrewedBy`, and renames the home port navigation of `Vessel` from `home_port` to `port`.
///
/// Each revision only adds to the previous one, except for that navigation name.
///
/// # Panics
/// If `version` is not 1, 2 or 3.
pub fn maritime_version(version: u8) -> AnchorModel {
    assert!(
        (1..=3).contains(&version),
        "the maritime fixture has revisions 1 to 3"
    );

    let mut vessel_types = vec![
        "Trawler",
        "Longliner",
        "Purse seiner",
        "Drifter",
        "Ferry",
        "Cargo",
        "Sailing",
    ];
    if version >= 2 {
        vessel_types.push("Tug");
    }

    let mut vessel = Anchor::builder("VS", "Vessel")
        .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
        .attribute(Attribute::historized_knot("TYP", "vessel_type", "VTY").required())
        .attribute(Attribute::historized("FLG", "flag", DataType::Text))
        .attribute(Attribute::historized(
            "LEN",
            "length_m",
            DataType::decimal(),
        ))
        .attribute(Attribute::stat("BLT", "year_built", DataType::SmallInt))
        .attribute(Attribute::stat("IMO", "imo_number", DataType::Text));
    if version >= 2 {
        vessel = vessel
            .attribute(Attribute::stat("CLS", "call_sign", DataType::Text))
            .attribute(Attribute::historized(
                "SPD",
                "speed_kn",
                DataType::decimal_ps(5, 2),
            ));
    }

    let home_port_navigation = if version >= 3 { "port" } else { "home_port" };

    let mut model = AnchorModel::builder("maritime")
        .version(u32::from(version))
        .knot(Knot::builder("VTY", "VesselType").values(vessel_types))
        .knot(Knot::builder("GTY", "GearType").values([
            "Trawl",
            "Longline",
            "Purse seine",
            "Pot",
            "Gillnet",
        ]))
        .anchor(vessel)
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
                .role(
                    Role::anchor("VS")
                        .identifier()
                        .navigates(home_port_navigation),
                )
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
        );

    if version >= 2 {
        model = model
            .anchor({
                let mut crew = Anchor::builder("CR", "Crew")
                    .attribute(Attribute::historized("NAM", "name", DataType::Text).required());
                if version >= 3 {
                    crew = crew.attribute(Attribute::historized_knot("RNK", "rank", "RNK"));
                }
                crew
            })
            .tie(
                Tie::builder("servedOn")
                    .historized()
                    .role(Role::anchor("CR").identifier().navigates("ship"))
                    .role(Role::anchor("VS").navigates("crew")),
            );
    }
    if version >= 3 {
        model = model
            .knot(Knot::builder("RNK", "Rank").values(["Captain", "Mate", "Deckhand"]))
            .tie(
                Tie::builder("wasCrewedBy")
                    .role(Role::anchor("TR").identifier().navigates("crewing"))
                    .role(Role::anchor("CR").identifier().navigates("voyages")),
            );
    }
    model.build().expect("the maritime fixture is valid")
}
