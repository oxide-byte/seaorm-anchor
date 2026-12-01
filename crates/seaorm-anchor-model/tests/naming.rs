//! Naming strategies: golden names, shortening, collisions, fingerprint.
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;

fn names(model: &AnchorModel, strategy: impl NamingStrategy) -> Vec<(ObjectKind, String)> {
    Namer::new(model, strategy)
        .expect("names are unique")
        .catalog()
        .iter()
        .map(|o| (o.kind, o.name.clone()))
        .collect()
}

fn has(names: &[(ObjectKind, String)], kind: ObjectKind, name: &str) {
    assert!(
        names.contains(&(kind, name.to_owned())),
        "missing {kind:?} {name}"
    );
}

/// Scope §5.1 worked example, reproduced exactly.
#[test]
fn golden_worked_example() {
    let model = maritime();
    let namer = Namer::new(&model, AnchorNaming).unwrap();
    let vs = model
        .anchors
        .iter()
        .find(|a| a.mnemonic.as_str() == "VS")
        .unwrap();
    let attr = |m: &str| {
        vs.attributes
            .iter()
            .find(|a| a.mnemonic.as_str() == m)
            .unwrap()
    };

    assert_eq!(namer.anchor_table(vs), "vs_vessel");
    assert_eq!(namer.anchor_key(vs), "vs_id");
    assert_eq!(namer.attribute_table(vs, attr("NAM")), "vs_nam_vessel_name");
    assert_eq!(
        namer.attribute_table(vs, attr("TYP")),
        "vs_typ_vessel_vessel_type"
    );
    assert_eq!(
        namer.attribute_table(vs, attr("BLT")),
        "vs_blt_vessel_year_built"
    );
    assert_eq!(namer.knot_table(&model.knots[0]), "vty_vessel_type");
    assert_eq!(namer.knot_key(&model.knots[0]), "vty_id");
    assert_eq!(namer.tie_table(&model.ties[0]), "vs_is_home_port_of_hb");
    assert_eq!(namer.role_column(&model.ties[0], 0), "vs_id");
    assert_eq!(namer.role_column(&model.ties[0], 1), "hb_id");
    assert_eq!(namer.tie_table(&model.ties[4]), "ct_is_of_sp");
    assert_eq!(namer.latest_view(vs), "lvs_vessel");
    assert_eq!(namer.point_in_time_function(vs), "pvs_vessel");
    assert_eq!(namer.difference_function(vs), "dvs_vessel");
    assert_eq!(namer.value_column(), "value");
    assert_eq!(namer.valid_time_column(), "valid_during");
    assert_eq!(
        namer.metadata_columns(),
        ["metadata_batch", "metadata_source", "metadata_loaded_at"]
    );

    let n = names(&model, AnchorNaming);
    has(&n, ObjectKind::PrimaryKey, "pk_vs_vessel");
    has(&n, ObjectKind::ForeignKey, "fk_vs_nam_vessel_name_vs_id");
    has(&n, ObjectKind::Exclusion, "ex_vs_nam_vessel_name_valid");
    assert_eq!(
        namer.index("vs_nam_vessel_name", &["value"]),
        "ix_vs_nam_vessel_name_value"
    );
}

/// The scope table lists the knotted attribute as `{am}_{atm}_{anchor}_{attr}`; with
/// descriptor `vessel_type` that is `vs_typ_vessel_vessel_type`, not `vs_typ_vessel_type`.
#[test]
fn knotted_attribute_follows_the_pattern() {
    let model = maritime();
    let n = names(&model, AnchorNaming);
    has(&n, ObjectKind::Table, "vs_typ_vessel_vessel_type");
}

#[test]
fn n_ary_tie_lists_roles_in_declared_order() {
    let model = AnchorModel::builder("film")
        .anchor(Anchor::builder("AC", "Actor"))
        .anchor(Anchor::builder("PR", "Production"))
        .anchor(Anchor::builder("CH", "Character"))
        .tie(
            Tie::builder("wasCast")
                .role(Role::anchor("AC").identifier())
                .role(Role::anchor("PR"))
                .role(Role::anchor("CH")),
        )
        .build()
        .unwrap();
    let namer = Namer::new(&model, AnchorNaming).unwrap();
    assert_eq!(namer.tie_table(&model.ties[0]), "ac_pr_ch_was_cast");
}

#[test]
fn same_anchor_in_two_roles_appends_the_role_name() {
    let model = AnchorModel::builder("org")
        .anchor(Anchor::builder("PE", "Person"))
        .tie(
            Tie::builder("isParentOf")
                .role(Role::anchor("PE").named("parent"))
                .role(Role::anchor("PE").named("child").identifier()),
        )
        .build()
        .unwrap();
    let namer = Namer::new(&model, AnchorNaming).unwrap();
    let tie = &model.ties[0];
    assert_eq!(namer.tie_table(tie), "pe_is_parent_of_pe");
    assert_eq!(namer.role_column(tie, 0), "pe_id_parent");
    assert_eq!(namer.role_column(tie, 1), "pe_id_child");
}

#[test]
fn knotted_role_uses_the_knot_key() {
    let model = AnchorModel::builder("m")
        .knot(Knot::builder("RAT", "Rating").values(["good", "bad"]))
        .anchor(Anchor::builder("PR", "Product"))
        .tie(
            Tie::builder("hasRating")
                .historized()
                .role(Role::anchor("PR").identifier())
                .role(Role::knot("RAT")),
        )
        .build()
        .unwrap();
    let namer = Namer::new(&model, AnchorNaming).unwrap();
    assert_eq!(namer.tie_table(&model.ties[0]), "pr_has_rating_rat");
    assert_eq!(namer.role_column(&model.ties[0], 1), "rat_id");
}

#[test]
fn acronym_descriptors_are_converted() {
    let model = AnchorModel::builder("m")
        .anchor(Anchor::builder("HS", "HTTPServer"))
        .build()
        .unwrap();
    assert_eq!(
        Namer::new(&model, AnchorNaming)
            .unwrap()
            .anchor_table(&model.anchors[0]),
        "hs_http_server"
    );
}

#[test]
fn readable_preset_has_no_mnemonics() {
    let model = maritime();
    let namer = Namer::new(&model, ReadableNaming).unwrap();
    let vs = &model.anchors[0];
    assert_eq!(namer.anchor_table(vs), "vessel");
    assert_eq!(namer.attribute_table(vs, &vs.attributes[0]), "vessel_name");
    assert_eq!(namer.knot_table(&model.knots[0]), "vessel_type");
    assert_eq!(
        namer.tie_table(&model.ties[0]),
        "vessel_is_home_port_of_harbour"
    );
    assert_eq!(namer.anchor_key(vs), "vessel_id");
    assert_eq!(namer.role_column(&model.ties[0], 1), "harbour_id");
    assert_eq!(namer.latest_view(vs), "vessel_latest");
}

#[test]
fn short_names_are_unchanged() {
    assert_eq!(shorten("vs_vessel"), "vs_vessel");
    let exactly = "a".repeat(MAX_IDENTIFIER_BYTES);
    assert_eq!(shorten(&exactly), exactly);
}

#[test]
fn long_names_are_cut_to_the_limit_with_a_hash() {
    let long = format!("vs_nam_{}_{}", "x".repeat(48), "y".repeat(48));
    let short = shorten(&long);
    assert_eq!(short.len(), MAX_IDENTIFIER_BYTES);
    assert!(short.starts_with("vs_nam_xxxx"));
    assert_eq!(short, shorten(&long), "deterministic");

    // Names that differ only past the cut get different suffixes.
    let other = format!("vs_nam_{}_{}", "x".repeat(48), "z".repeat(48));
    assert_ne!(short, shorten(&other));
    assert_eq!(&short[..54], &shorten(&other)[..54]);
}

#[test]
fn long_generated_names_are_shortened_in_the_catalog() {
    let d48 = "A".to_owned() + &"b".repeat(47);
    let model = AnchorModel::builder("m")
        .anchor(Anchor::builder("LO", &d48).attribute(Attribute::stat("ATT", &d48, DataType::Text)))
        .build()
        .unwrap();
    let namer = Namer::new(&model, AnchorNaming).unwrap();
    for o in namer.catalog() {
        assert!(o.name.len() <= MAX_IDENTIFIER_BYTES, "{o:?}");
    }
    let table = namer.attribute_table(&model.anchors[0], &model.anchors[0].attributes[0]);
    assert_eq!(table.len(), MAX_IDENTIFIER_BYTES);
    // Constraint names are derived from the shortened table and shortened again.
    assert!(namer.primary_key(&table).len() <= MAX_IDENTIFIER_BYTES);
}

#[test]
fn colliding_names_are_rejected() {
    // Anchor AB "Tie_cd" -> table ab_tie_cd. Tie "tie" between AB and CD -> ab_tie_cd.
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
    let err = Namer::new(&model, AnchorNaming).unwrap_err();
    assert!(err.0.iter().any(|e| e.name() == "ab_tie_cd"), "{err}");
    assert!(err.to_string().contains("ab_tie_cd"));
}

#[test]
fn strategy_that_maps_everything_to_one_name_is_rejected() {
    #[derive(Debug)]
    struct Same;
    impl NamingStrategy for Same {
        fn id(&self) -> &str {
            "same"
        }
        fn anchor_table(&self, _: &Anchor) -> String {
            "t".into()
        }
        fn attribute_table(&self, _: &Anchor, _: &Attribute) -> String {
            "t".into()
        }
        fn knot_table(&self, _: &Knot) -> String {
            "t".into()
        }
        fn tie_table(&self, _: &AnchorModel, _: &Tie) -> String {
            "t".into()
        }
        fn anchor_key(&self, _: &Anchor) -> String {
            "k".into()
        }
        fn knot_key(&self, _: &Knot) -> String {
            "k".into()
        }
        fn role_column(&self, _: &AnchorModel, _: &Tie, _: usize) -> String {
            "k".into()
        }
        fn latest_view(&self, _: &Anchor) -> String {
            "v".into()
        }
        fn point_in_time_function(&self, _: &Anchor) -> String {
            "f".into()
        }
        fn difference_function(&self, _: &Anchor) -> String {
            "f".into()
        }
    }
    let err = Namer::new(&maritime(), Same).unwrap_err();
    assert!(err.0.len() > 5);
}

#[test]
fn maritime_has_no_collisions_in_either_preset() {
    let model = maritime();
    assert!(Namer::new(&model, AnchorNaming).is_ok());
    assert!(Namer::new(&model, ReadableNaming).is_ok());
}

#[test]
fn naming_fingerprint_detects_a_strategy_switch() {
    let model = maritime();
    let a = Namer::new(&model, AnchorNaming).unwrap().fingerprint();
    let b = Namer::new(&model, ReadableNaming).unwrap().fingerprint();
    assert_ne!(a, b);
    assert_eq!(a, Namer::new(&model, AnchorNaming).unwrap().fingerprint());
    // The model fingerprint is unaffected by naming.
    assert_eq!(model.fingerprint(), maritime().fingerprint());
}

#[test]
fn naming_fingerprint_ignores_declaration_order() {
    let model = maritime();
    let mut reordered = model.clone();
    reordered.ties.reverse();
    reordered.anchors.reverse();
    assert_eq!(
        Namer::new(&model, AnchorNaming).unwrap().fingerprint(),
        Namer::new(&reordered, AnchorNaming).unwrap().fingerprint()
    );
}

/// Pinned so a change to any generated name of the default strategy is a conscious decision.
#[test]
fn golden_maritime_naming_fingerprint() {
    assert_eq!(
        Namer::new(&maritime(), AnchorNaming)
            .unwrap()
            .fingerprint()
            .to_hex(),
        "7df0a2146a272aafcec7f94e0647db8922fd799310e954e8aee6e0383b022d8c"
    );
}

#[test]
fn names_that_are_not_plain_are_rejected() {
    // A strategy is code, but its output goes into SQL, so it is checked.
    #[derive(Debug)]
    struct Quoting;
    impl NamingStrategy for Quoting {
        fn id(&self) -> &str {
            "quoting"
        }
        fn anchor_table(&self, a: &Anchor) -> String {
            format!("{}\"; drop table x; --", a.descriptor.snake_case())
        }
        fn attribute_table(&self, a: &Anchor, at: &Attribute) -> String {
            AnchorNaming.attribute_table(a, at)
        }
        fn knot_table(&self, k: &Knot) -> String {
            AnchorNaming.knot_table(k)
        }
        fn tie_table(&self, m: &AnchorModel, t: &Tie) -> String {
            AnchorNaming.tie_table(m, t)
        }
        fn anchor_key(&self, a: &Anchor) -> String {
            "Key With Spaces".to_owned() + &a.mnemonic.lower()
        }
        fn knot_key(&self, k: &Knot) -> String {
            AnchorNaming.knot_key(k)
        }
        fn role_column(&self, m: &AnchorModel, t: &Tie, i: usize) -> String {
            AnchorNaming.role_column(m, t, i)
        }
        fn latest_view(&self, a: &Anchor) -> String {
            AnchorNaming.latest_view(a)
        }
        fn point_in_time_function(&self, a: &Anchor) -> String {
            AnchorNaming.point_in_time_function(a)
        }
        fn difference_function(&self, a: &Anchor) -> String {
            AnchorNaming.difference_function(a)
        }
    }
    let err = Namer::new(&maritime(), Quoting).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("must be lower-case ASCII letters"), "{msg}");
    assert!(msg.contains("drop table x"), "{msg}");
    assert!(msg.contains("Key With Spaces"), "{msg}");
    assert!(Namer::new(&maritime(), AnchorNaming).is_ok());
}
