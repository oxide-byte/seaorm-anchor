//! Comparing model versions and planning migrations. No database needed.
use seaorm_anchor_migration::{
    ChangeKind, Class, EvolveError, Force, ForceKind, ModelVersion, diff, evolve, initial,
    migrations,
};
use seaorm_anchor_model::fixtures::{maritime, maritime_version};
use seaorm_anchor_model::{AnchorModel, AnchorNaming, ReadableNaming};
use serde_json::{Value, json};

/// A model changed through its JSON form, with its version raised.
fn edit(model: &AnchorModel, version: u32, f: impl FnOnce(&mut Value)) -> AnchorModel {
    let mut v = serde_json::to_value(model).unwrap();
    v["version"] = json!(version);
    f(&mut v);
    serde_json::from_value(v).unwrap()
}

fn anchor_mut<'a>(v: &'a mut Value, mnemonic: &str) -> &'a mut Value {
    v["anchors"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["mnemonic"] == mnemonic)
        .unwrap()
}

fn attr_mut<'a>(v: &'a mut Value, anchor: &str, attr: &str) -> &'a mut Value {
    anchor_mut(v, anchor)["attributes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|a| a["mnemonic"] == attr)
        .unwrap()
}

fn evolve_default(
    old: &AnchorModel,
    new: &AnchorModel,
    force: Force,
) -> Result<seaorm_anchor_migration::Evolution, EvolveError> {
    evolve(old, &AnchorNaming, new, &AnchorNaming, &force)
}

#[test]
fn the_same_model_has_no_changes() {
    assert!(diff(&maritime(), &maritime()).is_empty());
    // Declaration order does not matter.
    let mut shuffled = maritime();
    shuffled.anchors.reverse();
    shuffled.ties.reverse();
    assert!(diff(&maritime(), &shuffled).is_empty());
}

#[test]
fn version_2_only_adds() {
    let changes = diff(&maritime_version(1), &maritime_version(2));
    assert!(
        changes.iter().all(|c| c.class == Class::Additive),
        "{changes:#?}"
    );
    let described: Vec<_> = changes.iter().map(|c| c.description.as_str()).collect();
    assert!(
        described.iter().any(|d| d.contains("new value \"Tug\"")),
        "{described:?}"
    );
    assert!(
        described
            .iter()
            .any(|d| d.contains("new attribute Vessel.call_sign"))
    );
    assert!(
        described
            .iter()
            .any(|d| d.contains("new attribute Vessel.speed_kn"))
    );
    assert!(described.iter().any(|d| d.contains("new anchor Crew")));
    assert!(described.iter().any(|d| d.contains("new tie servedOn")));
    assert_eq!(changes.len(), 5);
}

#[test]
fn version_3_adds_and_changes_a_navigation() {
    let changes = diff(&maritime_version(2), &maritime_version(3));
    let classes: Vec<_> = changes.iter().map(|c| (&c.kind, &c.class)).collect();
    assert!(classes.iter().any(
        |(k, c)| matches!(k, ChangeKind::AddKnot(m) if m.as_str() == "RNK")
            && **c == Class::Additive
    ));
    assert!(classes.iter().any(
        |(k, c)| matches!(k, ChangeKind::SetNavigation { tie, .. } if tie == "is_home_port_of")
            && **c == Class::Derived
    ));
    assert!(
        changes
            .iter()
            .all(|c| matches!(c.class, Class::Additive | Class::Derived)),
        "{changes:#?}"
    );
}

#[test]
fn additive_evolutions_plan_and_reverse() {
    let evo = evolve_default(&maritime_version(1), &maritime_version(2), Force::none()).unwrap();
    assert_eq!((evo.from_version, evo.to_version), (Some(1), 2));
    assert!(evo.is_reversible());
    let up = evo.up_sql().join("\n");
    assert!(up.contains("create table maritime.cr_crew"), "{up}");
    assert!(up.contains("vs_cls_vessel_call_sign"));
    assert!(up.contains("'Tug'"));
    // No existing table is touched.
    assert!(!up.contains("alter table"), "{up}");
    let down = evo.down_sql().unwrap().join("\n");
    assert!(
        down.contains("drop table maritime.cr_crew;") && down.contains("delete from"),
        "{down}"
    );
    // Down undoes up in reverse: the registry row first, the view and functions of the
    // anchors last, restored to what version 1 had.
    let first = evo.down_sql().unwrap().into_iter().next().unwrap();
    assert!(
        first.starts_with("delete from \"maritime\".\"anchor_model_history\""),
        "{first}"
    );
    insta_snapshot("v1_to_v2", &evo.script());
}

fn insta_snapshot(name: &str, script: &str) {
    insta::assert_snapshot!(name, script);
}

#[test]
fn views_of_changed_anchors_are_replaced_and_others_are_left() {
    let evo = evolve_default(&maritime_version(1), &maritime_version(2), Force::none()).unwrap();
    let up = evo.up_sql().join("\n");
    // Vessel gained attributes and a navigation, so its view and functions are rebuilt.
    assert!(
        up.contains("drop view maritime.lvs_vessel;")
            && up.contains("create view maritime.lvs_vessel")
    );
    // Species did not change.
    assert!(!up.contains("lsp_species"), "{up}");
}

#[test]
fn renames_are_rejected_with_an_explanation() {
    let renamed = edit(&maritime(), 2, |v| {
        attr_mut(v, "VS", "NAM")["descriptor"] = json!("title")
    });
    let err = evolve_default(&maritime(), &renamed, Force::all()).unwrap_err();
    let EvolveError::Rejected(changes) = &err else {
        panic!("{err}")
    };
    assert_eq!(changes.len(), 1);
    let msg = err.to_string();
    assert!(
        msg.contains("renaming attribute Vessel.name to Vessel.title"),
        "{msg}"
    );
    assert!(msg.contains("names are identity"), "{msg}");
    // Not even a force allows a rename.
    assert!(evolve_default(&maritime(), &renamed, Force::all()).is_err());

    let anchor = edit(&maritime(), 2, |v| {
        anchor_mut(v, "HB")["descriptor"] = json!("Port")
    });
    assert!(
        evolve_default(&maritime(), &anchor, Force::none())
            .unwrap_err()
            .to_string()
            .contains("renaming anchor Harbour to Port")
    );
    let schema = edit(&maritime(), 2, |v| v["schema"] = json!("fleet"));
    assert!(
        evolve_default(&maritime(), &schema, Force::none())
            .unwrap_err()
            .to_string()
            .contains("renaming schema")
    );
}

#[test]
fn a_changed_mnemonic_looks_like_a_rename() {
    let changed = edit(&maritime(), 2, |v| {
        attr_mut(v, "VS", "FLG")["mnemonic"] = json!("FLX")
    });
    let err = evolve_default(&maritime(), &changed, Force::none()).unwrap_err();
    let msg = err.to_string();
    assert!(matches!(err, EvolveError::NeedsForce(_)), "{msg}");
    assert!(
        msg.contains("removing attribute Vessel.flag (FLG)"),
        "{msg}"
    );
    assert!(msg.contains("looks like a rename to flag (FLX)"), "{msg}");
    assert!(msg.contains("Force::allow_drops()"), "{msg}");
}

#[test]
fn type_changes_are_rejected() {
    let changed = edit(&maritime(), 2, |v| {
        attr_mut(v, "VS", "BLT")["value"] = json!({"Data": "Int"})
    });
    let msg = evolve_default(&maritime(), &changed, Force::all())
        .unwrap_err()
        .to_string();
    assert!(
        msg.contains("attribute Vessel.year_built changes from SmallInt to Int"),
        "{msg}"
    );
    assert!(msg.contains("existing tables are never altered"), "{msg}");
}

#[test]
fn changed_tie_roles_are_rejected() {
    let changed = edit(&maritime(), 2, |v| {
        let tie = v["ties"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|t| t["descriptor"] == "isOf")
            .unwrap();
        tie["roles"][1]["identifier"] = json!(true);
    });
    let msg = evolve_default(&maritime(), &changed, Force::all())
        .unwrap_err()
        .to_string();
    assert!(msg.contains("tie isOf changes its roles"), "{msg}");
}

#[test]
fn removals_need_a_force_and_cannot_be_rolled_back() {
    let without_flag = edit(&maritime(), 2, |v| {
        attr_mut(v, "VS", "FLG");
        anchor_mut(v, "VS")["attributes"]
            .as_array_mut()
            .unwrap()
            .retain(|a| a["mnemonic"] != "FLG");
    });
    let err = evolve_default(&maritime(), &without_flag, Force::none()).unwrap_err();
    assert!(
        matches!(&err, EvolveError::NeedsForce(c) if c.len() == 1 && c[0].class == Class::Forced(ForceKind::Drop)),
        "{err}"
    );
    // Another kind of force does not help.
    assert!(
        evolve_default(
            &maritime(),
            &without_flag,
            Force::none().allow_historization_changes()
        )
        .is_err()
    );

    let evo = evolve_default(&maritime(), &without_flag, Force::none().allow_drops()).unwrap();
    let up = evo.up_sql().join("\n");
    assert!(
        up.contains("drop table maritime.vs_flg_vessel_flag;"),
        "{up}"
    );
    assert!(
        up.contains("drop view maritime.lvs_vessel;")
            && up.contains("create view maritime.lvs_vessel")
    );
    assert!(!evo.is_reversible());
    let err = evo.down_sql().unwrap_err();
    assert!(
        err.to_string()
            .contains("drop attribute table vs_flg_vessel_flag"),
        "{err}"
    );
}

#[test]
fn removing_an_anchor_drops_its_ties_and_attributes_first() {
    let without_species = edit(&maritime(), 2, |v| {
        v["anchors"]
            .as_array_mut()
            .unwrap()
            .retain(|a| a["mnemonic"] != "SP");
        v["ties"]
            .as_array_mut()
            .unwrap()
            .retain(|t| t["descriptor"] != "isOf");
    });
    let evo = evolve_default(&maritime(), &without_species, Force::all()).unwrap();
    let drops: Vec<String> = evo
        .up_sql()
        .into_iter()
        .filter(|s| s.starts_with("drop table"))
        .collect();
    assert_eq!(
        drops,
        [
            "drop table maritime.ct_is_of_sp;",
            "drop table maritime.sp_lat_species_latin_name;",
            "drop table maritime.sp_nam_species_common_name;",
            "drop table maritime.sp_species;",
        ]
    );
}

#[test]
fn historization_changes_need_a_force_and_rewrite_the_table() {
    let historized = edit(&maritime(), 2, |v| {
        attr_mut(v, "VS", "IMO")["kind"] = json!("Historized")
    });
    let err = evolve_default(&maritime(), &historized, Force::none()).unwrap_err();
    assert!(
        err.to_string()
            .contains("Force::allow_historization_changes()"),
        "{err}"
    );
    let evo = evolve_default(
        &maritime(),
        &historized,
        Force::none().allow_historization_changes(),
    )
    .unwrap();
    let up = evo.up_sql().join("\n");
    assert!(up.contains("alter table \"maritime\".\"vs_imo_vessel_imo_number\" add column \"valid_during\" tstzrange;"), "{up}");
    assert!(up.contains("without overlaps"), "{up}");
    insta_snapshot("static_to_historized", &evo.script());
    assert!(!evo.is_reversible());
    // And back: only the current value stays.
    let back = evolve_default(
        &historized,
        &maritime_version(1).tap_version(3),
        Force::all(),
    )
    .unwrap();
    let up = back.up_sql().join("\n");
    assert!(up.contains("delete from \"maritime\".\"vs_imo_vessel_imo_number\" where not upper_inf(\"valid_during\");"), "{up}");
}

trait TapVersion {
    fn tap_version(self, v: u32) -> Self;
}

impl TapVersion for AnchorModel {
    fn tap_version(mut self, v: u32) -> Self {
        self.version = v;
        self
    }
}

#[test]
fn knot_values_are_immutable_without_a_force() {
    let relabelled = edit(&maritime(), 2, |v| {
        let knot = v["knots"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|k| k["mnemonic"] == "GTY")
            .unwrap();
        knot["values"][3]["value"] = json!("Creel");
    });
    let err = evolve_default(&maritime(), &relabelled, Force::none()).unwrap_err();
    assert!(
        err.to_string()
            .contains("value 4 of knot GearType changes from \"Pot\" to \"Creel\""),
        "{err}"
    );
    let evo = evolve_default(
        &maritime(),
        &relabelled,
        Force::none().allow_knot_value_edits(),
    )
    .unwrap();
    assert!(evo.up_sql().iter().any(|s| s.contains(
        "update \"maritime\".\"gty_gear_type\" set \"value\" = 'Creel' where \"gty_id\" = 4;"
    )));
    assert!(evo.is_reversible(), "a label change can be changed back");

    let fewer = edit(&maritime(), 2, |v| {
        let knot = v["knots"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|k| k["mnemonic"] == "GTY")
            .unwrap();
        knot["values"].as_array_mut().unwrap().pop();
    });
    assert!(
        evolve_default(&maritime(), &fewer, Force::none())
            .unwrap_err()
            .to_string()
            .contains("removing value \"Gillnet\"")
    );
}

#[test]
fn the_version_must_increase() {
    let err =
        evolve_default(&maritime_version(2), &maritime_version(2), Force::none()).unwrap_err();
    assert!(
        matches!(err, EvolveError::VersionNotIncreased { from: 2, to: 2 }),
        "{err}"
    );
    assert!(evolve_default(&maritime_version(3), &maritime_version(2), Force::none()).is_err());
}

#[test]
fn a_naming_change_is_breaking() {
    let err = evolve(
        &maritime(),
        &AnchorNaming,
        &maritime_version(2),
        &ReadableNaming,
        &Force::all(),
    )
    .unwrap_err();
    assert!(matches!(err, EvolveError::NamingChanged(_)), "{err}");
    let msg = err.to_string();
    assert!(
        msg.contains("\"anchor\" to \"readable\"") && msg.contains("rename every table"),
        "{msg}"
    );

    // A custom strategy that keeps its id but names things differently is caught too.
    #[derive(Debug)]
    struct Sneaky;
    impl seaorm_anchor_model::NamingStrategy for Sneaky {
        fn id(&self) -> &str {
            "anchor"
        }
        fn anchor_table(&self, a: &seaorm_anchor_model::Anchor) -> String {
            format!("x_{}", AnchorNaming.anchor_table(a))
        }
        fn attribute_table(
            &self,
            a: &seaorm_anchor_model::Anchor,
            at: &seaorm_anchor_model::Attribute,
        ) -> String {
            AnchorNaming.attribute_table(a, at)
        }
        fn knot_table(&self, k: &seaorm_anchor_model::Knot) -> String {
            AnchorNaming.knot_table(k)
        }
        fn tie_table(&self, m: &AnchorModel, t: &seaorm_anchor_model::Tie) -> String {
            AnchorNaming.tie_table(m, t)
        }
        fn anchor_key(&self, a: &seaorm_anchor_model::Anchor) -> String {
            AnchorNaming.anchor_key(a)
        }
        fn knot_key(&self, k: &seaorm_anchor_model::Knot) -> String {
            AnchorNaming.knot_key(k)
        }
        fn role_column(&self, m: &AnchorModel, t: &seaorm_anchor_model::Tie, i: usize) -> String {
            AnchorNaming.role_column(m, t, i)
        }
        fn latest_view(&self, a: &seaorm_anchor_model::Anchor) -> String {
            AnchorNaming.latest_view(a)
        }
        fn point_in_time_function(&self, a: &seaorm_anchor_model::Anchor) -> String {
            AnchorNaming.point_in_time_function(a)
        }
        fn difference_function(&self, a: &seaorm_anchor_model::Anchor) -> String {
            AnchorNaming.difference_function(a)
        }
    }
    let err = evolve(
        &maritime(),
        &AnchorNaming,
        &maritime_version(2),
        &Sneaky,
        &Force::all(),
    )
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("table vs_vessel became x_vs_vessel"),
        "{err}"
    );
}

#[test]
fn the_first_deployment_creates_everything_and_records_the_model() {
    let evo = initial(&maritime(), &AnchorNaming).unwrap();
    assert_eq!(evo.from_version, None);
    let sql = evo.up_sql().join("\n");
    assert!(sql.contains("create schema if not exists maritime;"));
    assert!(sql.contains("create table \"maritime\".\"anchor_model_history\""));
    assert!(sql.contains("insert into \"maritime\".\"anchor_model_history\""));
    assert_eq!(
        evo.down_sql()
            .unwrap()
            .join("\n")
            .matches("drop schema")
            .count(),
        1
    );
}

#[test]
fn a_list_of_versions_becomes_migrations_in_order() {
    let list = migrations(
        &AnchorNaming,
        vec![
            ModelVersion::new("m001_maritime_v1", maritime_version(1)),
            ModelVersion::new("m002_maritime_v2", maritime_version(2)),
            ModelVersion::new("m003_maritime_v3", maritime_version(3)),
        ],
    )
    .unwrap();
    let names: Vec<_> = list
        .iter()
        .map(|m| sea_orm_migration_name(m.as_ref()))
        .collect();
    assert_eq!(
        names,
        ["m001_maritime_v1", "m002_maritime_v2", "m003_maritime_v3"]
    );
    // A bad step in the list is reported when the list is built, not when it runs.
    let bad = migrations(
        &AnchorNaming,
        vec![
            ModelVersion::new("m001", maritime_version(1)),
            ModelVersion::new(
                "m002",
                edit(&maritime(), 2, |v| {
                    attr_mut(v, "VS", "NAM")["descriptor"] = json!("title")
                }),
            ),
        ],
    );
    assert!(bad.is_err());
}

fn sea_orm_migration_name(m: &dyn sea_orm_migration::MigrationName) -> String {
    m.name().to_owned()
}
