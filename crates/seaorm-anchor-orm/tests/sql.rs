//! The SQL a query produces and its join budget. No database needed.
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::{AnchorNaming, ReadableNaming};
use seaorm_anchor_orm::{Catalog, Filter, ReadError};

fn catalog() -> Catalog {
    Catalog::new(maritime(), AnchorNaming).unwrap()
}

fn joins(select: seaorm_anchor_orm::Select<'_>) -> usize {
    select.join_count().unwrap()
}

#[test]
fn join_budget_follows_the_fields_used() {
    let c = catalog();
    let vessel = c.entity("Vessel").unwrap();
    // Id only: no attribute table.
    assert_eq!(joins(vessel.find().select([])), 0);
    // One plain attribute, one join.
    assert_eq!(joins(vessel.find().select(["name"])), 1);
    // A knotted attribute needs its table and the knot.
    assert_eq!(joins(vessel.find().select(["vessel_type"])), 2);
    // Name, knotted type, home port: 1 + 2 + 1.
    assert_eq!(
        joins(
            vessel
                .find()
                .select(["name", "vessel_type", "home_port_id"])
        ),
        4
    );
    // Filtering or ordering on a field that is not selected still joins only that field.
    assert_eq!(
        joins(
            vessel
                .find()
                .select(["name"])
                .filter(Filter::eq("year_built", 1958i16))
        ),
        2
    );
    assert_eq!(joins(vessel.find().select([]).order_by_asc("name")), 1);
    // The same field used three ways is joined once.
    assert_eq!(
        joins(
            vessel
                .find()
                .select(["name"])
                .filter(Filter::like("name", "K%"))
                .order_by_asc("name")
        ),
        1
    );
    // Everything: 6 attributes + knot + 1 tie.
    assert_eq!(joins(vessel.find()), 8);
}

#[test]
fn join_budget_is_independent_of_the_number_of_attributes_not_used() {
    let c = catalog();
    // Harbour has four attributes, Trip three plus a knot: untouched ones cost nothing.
    assert_eq!(
        joins(c.entity("Harbour").unwrap().find().select(["locode"])),
        1
    );
    assert_eq!(joins(c.entity("Trip").unwrap().find().select(["gear"])), 2);
}

#[test]
fn only_the_needed_attribute_tables_appear_in_the_sql() {
    let c = catalog();
    let sql = c
        .entity("Vessel")
        .unwrap()
        .find()
        .select(["name"])
        .sql()
        .unwrap();
    assert!(sql.contains("vs_nam_vessel_name"));
    for other in [
        "vs_flg",
        "vs_len",
        "vs_typ",
        "vs_blt",
        "vs_imo",
        "vs_is_home",
        "vty_",
    ] {
        assert!(!sql.contains(other), "{other} should not be joined:\n{sql}");
    }
}

#[test]
fn history_rows_are_not_read() {
    let sql = catalog()
        .entity("Vessel")
        .unwrap()
        .find()
        .select(["name"])
        .sql()
        .unwrap();
    assert!(sql.contains("upper_inf(t4.valid_during)"), "{sql}");
    // A static attribute has no valid time to test.
    let sql = catalog()
        .entity("Vessel")
        .unwrap()
        .find()
        .select(["year_built"])
        .sql()
        .unwrap();
    assert!(!sql.contains("upper_inf"), "{sql}");
}

#[test]
fn snapshot_of_a_typical_query() {
    let c = catalog();
    let q = c
        .entity("Vessel")
        .unwrap()
        .find()
        .select(["name", "vessel_type"])
        .filter(Filter::eq("vessel_type", "Trawler").and(Filter::gte("year_built", 1950i16)))
        .order_by_asc("name")
        .limit(20)
        .offset(40);
    insta::assert_snapshot!(q.sql().unwrap());
}

#[test]
fn entities_are_found_by_descriptor_snake_case_or_mnemonic() {
    let c = catalog();
    for name in ["Vessel", "vessel", "VS", "vs"] {
        assert_eq!(c.entity(name).unwrap().name(), "Vessel", "{name}");
    }
    let err = c.entity("HomePort").unwrap_err().to_string();
    assert!(err.contains("Vessel, Harbour"), "{err}");
}

#[test]
fn fields_are_listed_with_their_types() {
    let c = catalog();
    let names: Vec<_> = c
        .entity("Vessel")
        .unwrap()
        .fields()
        .iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(
        names,
        [
            "year_built",
            "flag",
            "imo_number",
            "length_m",
            "name",
            "vessel_type",
            "home_port_id"
        ]
    );
    assert!(
        c.entity("Vessel")
            .unwrap()
            .field("name")
            .unwrap()
            .historized
    );
    assert!(
        !c.entity("Vessel")
            .unwrap()
            .field("year_built")
            .unwrap()
            .historized
    );
}

#[test]
fn errors_name_entities_and_fields_not_tables() {
    let c = catalog();
    let vessel = c.entity("Vessel").unwrap();
    let msg = |q: seaorm_anchor_orm::Select<'_>| q.sql().unwrap_err().to_string();

    let m = msg(vessel.find().filter(Filter::eq("nme", "x")));
    assert!(
        m.contains("Vessel has no field \"nme\"") && m.contains("name"),
        "{m}"
    );

    let m = msg(vessel.find().filter(Filter::eq("year_built", "1958")));
    assert!(
        m.contains("Vessel.year_built") && m.contains("a smallint") && m.contains("text"),
        "{m}"
    );

    let m = msg(vessel.find().filter(Filter::eq("vessel_type", "Submarine")));
    assert!(
        m.contains("Vessel.vessel_type has no value \"Submarine\"") && m.contains("Trawler"),
        "{m}"
    );

    let m = msg(vessel
        .find()
        .filter(Filter::eq("name", Option::<String>::None)));
    assert!(m.contains("is_null"), "{m}");

    let m = msg(vessel.find().filter(Filter::like("year_built", "19%")));
    assert!(m.contains("not text"), "{m}");

    let m = msg(vessel.find().order_by_asc("nope"));
    assert!(m.contains("no field \"nope\""), "{m}");

    for text in [m, msg(vessel.find().select(["nope"]))] {
        assert!(
            !text.contains("vs_") && !text.contains("maritime"),
            "{text}"
        );
    }
    assert!(matches!(
        vessel.find().filter(Filter::eq("nme", 1i64)).sql(),
        Err(ReadError::UnknownField { .. })
    ));
}

#[test]
fn integer_values_fit_any_integer_field_when_in_range() {
    let c = catalog();
    let vessel = c.entity("Vessel").unwrap();
    // The literal is an i32, the field a smallint: accepted. Out of range: rejected.
    assert!(
        vessel
            .find()
            .filter(Filter::eq("year_built", 1958i32))
            .sql()
            .is_ok()
    );
    assert!(
        vessel
            .find()
            .filter(Filter::eq("year_built", 70_000i32))
            .sql()
            .is_err()
    );
    assert!(vessel.find().filter(Filter::eq("id", 5i16)).sql().is_ok());
}

#[test]
fn readable_naming_gives_the_same_logical_surface() {
    let a = catalog();
    let b = Catalog::new(maritime(), ReadableNaming).unwrap();
    let fields = |c: &Catalog| -> Vec<String> {
        c.entity("Vessel")
            .unwrap()
            .fields()
            .iter()
            .map(|f| f.name.to_owned())
            .collect()
    };
    assert_eq!(fields(&a), fields(&b));
    let sql = b
        .entity("Vessel")
        .unwrap()
        .find()
        .select(["name"])
        .sql()
        .unwrap();
    assert!(sql.contains("vessel_name"), "{sql}");
}

#[test]
fn a_field_called_id_is_reserved() {
    use seaorm_anchor_model::*;
    let model = AnchorModel::builder("m")
        .anchor(Anchor::builder("AB", "Thing").attribute(Attribute::stat(
            "IDN",
            "id",
            DataType::Text,
        )))
        .build()
        .unwrap();
    let err = Catalog::new(model, AnchorNaming).unwrap_err();
    assert!(err.to_string().contains("reserved"), "{err}");
}
