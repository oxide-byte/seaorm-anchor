//! Snapshot tests of the generated DDL and checks on the physical plan.
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;
use seaorm_anchor_postgres::{PlanError, TableKind, pg_type, plan};

/// The SQL of only the named tables (and the preamble), to snapshot one construct at a time.
fn sql_of(model: &AnchorModel, tables: &[&str]) -> String {
    let mut p = plan(model, AnchorNaming).unwrap();
    p.tables.retain(|t| tables.contains(&t.name.as_str()));
    assert_eq!(p.tables.len(), tables.len(), "unknown table in {tables:?}");
    p.to_sql()
}

#[test]
fn maritime_full_schema() {
    insta::assert_snapshot!(plan(&maritime(), AnchorNaming).unwrap().to_sql());
}

#[test]
fn maritime_full_schema_readable() {
    insta::assert_snapshot!(plan(&maritime(), ReadableNaming).unwrap().to_sql());
}

#[test]
fn knot_with_seed_rows() {
    insta::assert_snapshot!(sql_of(&maritime(), &["vty_vessel_type"]));
}

#[test]
fn anchor() {
    insta::assert_snapshot!(sql_of(&maritime(), &["vs_vessel"]));
}

#[test]
fn historized_attribute() {
    insta::assert_snapshot!(sql_of(&maritime(), &["vs_nam_vessel_name"]));
}

#[test]
fn static_attribute() {
    insta::assert_snapshot!(sql_of(&maritime(), &["vs_blt_vessel_year_built"]));
}

#[test]
fn historized_knotted_attribute() {
    insta::assert_snapshot!(sql_of(&maritime(), &["vs_typ_vessel_vessel_type"]));
}

#[test]
fn static_knotted_attribute() {
    insta::assert_snapshot!(sql_of(&maritime(), &["tr_ger_trip_gear"]));
}

#[test]
fn attribute_with_unindexed_custom_type() {
    insta::assert_snapshot!(sql_of(&maritime(), &["hb_pos_harbour_position"]));
}

#[test]
fn historized_tie() {
    insta::assert_snapshot!(sql_of(&maritime(), &["vs_is_home_port_of_hb"]));
}

#[test]
fn static_tie() {
    insta::assert_snapshot!(sql_of(&maritime(), &["ct_is_of_sp"]));
}

fn film() -> AnchorModel {
    AnchorModel::builder("film")
        .knot(Knot::builder("RAT", "Rating").values(["it's good", "bad"]))
        .anchor(Anchor::builder("AC", "Actor"))
        .anchor(Anchor::builder("PR", "Production"))
        .anchor(Anchor::builder("CH", "Character"))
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

#[test]
fn n_ary_tie_with_knotted_role_and_composite_identifier() {
    insta::assert_snapshot!(sql_of(&film(), &["ac_pr_ch_rat_was_cast"]));
}

#[test]
fn knot_values_are_escaped() {
    let sql = sql_of(&film(), &["rat_rating"]);
    assert!(sql.contains("'it''s good'"), "{sql}");
}

#[test]
fn reserved_words_are_quoted() {
    let model = AnchorModel::builder("app")
        .anchor(Anchor::builder("US", "User").attribute(Attribute::stat(
            "NAM",
            "order",
            DataType::Text,
        )))
        .build()
        .unwrap();
    let sql = plan(&model, ReadableNaming).unwrap().to_sql();
    assert!(sql.contains("create table app.\"user\" ("), "{sql}");
    assert!(sql.contains("create table app.user_order ("), "{sql}");
}

#[test]
fn no_gist_extension_without_history() {
    let model = AnchorModel::builder("s")
        .anchor(Anchor::builder("AB", "Thing").attribute(Attribute::stat(
            "NAM",
            "name",
            DataType::Text,
        )))
        .build()
        .unwrap();
    let p = plan(&model, AnchorNaming).unwrap();
    assert!(p.extensions.is_empty());
    assert!(!p.to_sql().contains("btree_gist"));
}

#[test]
fn output_is_independent_of_declaration_order() {
    let model = maritime();
    let mut shuffled = model.clone();
    shuffled.knots.reverse();
    shuffled.anchors.reverse();
    shuffled.ties.reverse();
    for a in &mut shuffled.anchors {
        a.attributes.reverse();
    }
    assert_eq!(
        plan(&model, AnchorNaming).unwrap().to_sql(),
        plan(&shuffled, AnchorNaming).unwrap().to_sql()
    );
}

#[test]
fn tables_come_in_dependency_order() {
    let p = plan(&maritime(), AnchorNaming).unwrap();
    let pos = |name: &str| p.tables.iter().position(|t| t.name == name).unwrap();
    for t in &p.tables {
        for fk in &t.foreign_keys {
            assert!(
                pos(&fk.table) < pos(&t.name),
                "{} before {}",
                fk.table,
                t.name
            );
        }
    }
    let kinds: Vec<_> = p.tables.iter().map(|t| t.kind).collect();
    assert_eq!(kinds[0], TableKind::Knot);
    assert_eq!(*kinds.last().unwrap(), TableKind::Tie);
}

#[test]
fn every_table_has_a_key_and_historized_ones_a_temporal_key() {
    let p = plan(&maritime(), AnchorNaming).unwrap();
    for t in &p.tables {
        assert!(!t.primary_key.columns.is_empty(), "{}", t.name);
        let has_range = t.columns.iter().any(|c| c.ty == "tstzrange");
        assert_eq!(
            t.primary_key.without_overlaps.is_some(),
            has_range,
            "{}",
            t.name
        );
        assert_eq!(!t.checks.is_empty(), has_range, "{}", t.name);
    }
}

#[test]
fn the_same_plan_is_produced_twice() {
    assert_eq!(
        plan(&maritime(), AnchorNaming).unwrap(),
        plan(&maritime(), AnchorNaming).unwrap()
    );
}

#[test]
fn type_mapping() {
    use DataType::*;
    let cases = [
        (Text, "text"),
        (Bool, "boolean"),
        (SmallInt, "smallint"),
        (Int, "integer"),
        (BigInt, "bigint"),
        (DataType::decimal(), "numeric"),
        (DataType::decimal_ps(12, 3), "numeric(12,3)"),
        (
            Decimal {
                precision: Some(9),
                scale: None,
            },
            "numeric(9)",
        ),
        (Float, "real"),
        (Double, "double precision"),
        (Date, "date"),
        (Timestamp, "timestamptz"),
        (Uuid, "uuid"),
        (Json, "jsonb"),
        (Bytes, "bytea"),
        (Custom(" point ".into()), "point"),
    ];
    for (ty, expected) in cases {
        assert_eq!(pg_type(&ty), expected, "{ty:?}");
    }
}

#[test]
fn unsafe_custom_type_is_rejected() {
    let model = AnchorModel::builder("s")
        .anchor(Anchor::builder("AB", "Thing").attribute(Attribute::stat(
            "NAM",
            "name",
            DataType::Custom("text); drop table x; --".into()),
        )))
        .build()
        .unwrap();
    assert!(matches!(
        plan(&model, AnchorNaming),
        Err(PlanError::UnsafeType { .. })
    ));
}

#[test]
fn naming_collisions_surface_as_plan_errors() {
    let model = AnchorModel::builder("m")
        .anchor(Anchor::builder("AB", "Tie_cd"))
        .anchor(Anchor::builder("CD", "Other"))
        .tie(
            Tie::builder("tie")
                .role(Role::anchor("AB").identifier())
                .role(Role::anchor("CD")),
        )
        .build()
        .unwrap();
    assert!(matches!(
        plan(&model, AnchorNaming),
        Err(PlanError::Naming(_))
    ));
}
