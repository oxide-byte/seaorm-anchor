//! One test group per validation rule, valid and invalid cases.
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;

/// A small valid model that individual tests extend or break.
fn base() -> ModelBuilder {
    AnchorModel::builder("test")
        .knot(Knot::builder("VTY", "VesselType").values(["Trawler", "Ferry"]))
        .anchor(
            Anchor::builder("VS", "Vessel")
                .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
                .attribute(Attribute::stat("BLT", "year_built", DataType::SmallInt)),
        )
        .anchor(
            Anchor::builder("HB", "Harbour").attribute(Attribute::historized(
                "NAM",
                "name",
                DataType::Text,
            )),
        )
}

fn home_port() -> TieBuilder {
    Tie::builder("isHomePortOf")
        .historized()
        .role(Role::anchor("VS").identifier())
        .role(Role::anchor("HB"))
}

fn errors(b: ModelBuilder) -> Vec<ValidationError> {
    b.build().expect_err("model should be invalid").0
}

#[test]
fn base_and_maritime_are_valid() {
    base().tie(home_port()).build().unwrap();
    let m = maritime();
    m.validate().unwrap();
    assert_eq!((m.anchors.len(), m.knots.len(), m.ties.len()), (5, 2, 5));
}

#[test]
fn a_model_needs_an_anchor() {
    assert!(errors(AnchorModel::builder("t")).contains(&ValidationError::NoAnchors));
}

#[test]
fn anchor_mnemonics_are_unique() {
    let e = errors(base().anchor(Anchor::builder("vs", "Ship")));
    assert!(
        matches!(&e[..], [ValidationError::DuplicateMnemonic { mnemonic, .. }] if mnemonic.as_str() == "VS"),
        "{e:?}"
    );
}

#[test]
fn anchors_and_knots_share_one_mnemonic_namespace() {
    let e = errors(base().knot(Knot::builder("HB", "Berth").values(["x"])));
    assert!(
        matches!(&e[..], [ValidationError::DuplicateMnemonic { first, second, .. }]
        if first == "anchor Harbour" && second == "knot Berth"),
        "{e:?}"
    );
}

#[test]
fn attribute_mnemonic_is_unique_per_anchor_but_may_repeat_across_anchors() {
    // NAM is already used by both Vessel and Harbour in `base`, which is valid.
    let e = errors(
        base().anchor(
            Anchor::builder("SP", "Species")
                .attribute(Attribute::stat("NAM", "a", DataType::Text))
                .attribute(Attribute::stat("NAM", "b", DataType::Text)),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::DuplicateAttributeMnemonic { anchor, mnemonic }]
        if anchor == "Species" && mnemonic.as_str() == "NAM"),
        "{e:?}"
    );
}

#[test]
fn descriptors_are_unique_after_snake_case() {
    let e = errors(
        base().anchor(
            Anchor::builder("SP", "Species")
                .attribute(Attribute::stat("YB1", "yearBuilt", DataType::Int))
                .attribute(Attribute::stat("YB2", "year_built", DataType::Int)),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::DuplicateDescriptor { snake, .. }] if snake == "year_built"),
        "{e:?}"
    );

    let e = errors(base().anchor(Anchor::builder("SH", "vessel")));
    assert!(
        matches!(&e[..], [ValidationError::DuplicateDescriptor { scope, .. }] if scope == "anchors"),
        "{e:?}"
    );

    let e = errors(
        base().tie(home_port()).tie(
            Tie::builder("is_home_port_of")
                .role(Role::anchor("VS").identifier())
                .role(Role::anchor("HB")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::DuplicateDescriptor { scope, .. }] if scope == "ties"),
        "{e:?}"
    );

    let e = errors(base().knot(Knot::builder("VT2", "vesselType").values(["a"])));
    assert!(
        matches!(&e[..], [ValidationError::DuplicateDescriptor { scope, .. }] if scope == "knots"),
        "{e:?}"
    );
}

#[test]
fn attribute_knot_references_must_resolve() {
    base()
        .anchor(
            Anchor::builder("SP", "Species")
                .attribute(Attribute::historized_knot("TYP", "kind", "VTY")),
        )
        .build()
        .unwrap();
    let e = errors(base().anchor(
        Anchor::builder("SP", "Species").attribute(Attribute::stat_knot("TYP", "kind", "ZZZ")),
    ));
    assert!(
        matches!(&e[..], [ValidationError::UnknownKnot { knot, .. }] if knot.as_str() == "ZZZ"),
        "{e:?}"
    );
}

#[test]
fn tie_role_references_must_resolve() {
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::anchor("QQ")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::UnknownAnchor { anchor, .. }] if anchor.as_str() == "QQ"),
        "{e:?}"
    );
    // A knot mnemonic used as an anchor role does not resolve either.
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::anchor("VTY")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::UnknownAnchor { .. }]),
        "{e:?}"
    );
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::knot("QQQ")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::UnknownKnot { .. }]),
        "{e:?}"
    );
}

#[test]
fn knots_need_unique_ids_and_values() {
    let e = errors(base().knot(Knot::builder("GTY", "GearType")));
    assert!(
        matches!(&e[..], [ValidationError::EmptyKnot { knot }] if knot == "GearType"),
        "{e:?}"
    );
    let e = errors(base().knot(Knot::builder("GTY", "GearType").value(1, "a").value(1, "b")));
    assert!(
        matches!(&e[..], [ValidationError::DuplicateKnotId { id: 1, .. }]),
        "{e:?}"
    );
    let e = errors(base().knot(Knot::builder("GTY", "GearType").value(1, "a").value(2, "a")));
    assert!(
        matches!(&e[..], [ValidationError::DuplicateKnotValue { value, .. }] if value == "a"),
        "{e:?}"
    );
    // `values` continues numbering after explicit ids.
    let m = base()
        .knot(
            Knot::builder("GTY", "GearType")
                .value(5, "a")
                .values(["b", "c"]),
        )
        .build()
        .unwrap();
    let ids: Vec<i16> = m
        .knot(&Mnemonic::new("GTY").unwrap())
        .unwrap()
        .values
        .iter()
        .map(|v| v.id)
        .collect();
    assert_eq!(ids, [5, 6, 7]);
}

#[test]
fn decimals_and_custom_types_are_checked() {
    let with = |t: DataType| {
        base()
            .anchor(Anchor::builder("SP", "Species").attribute(Attribute::stat("XXX", "x", t)))
            .build()
    };
    assert!(with(DataType::decimal()).is_ok());
    assert!(with(DataType::decimal_ps(10, 2)).is_ok());
    assert!(with(DataType::Custom("point".into())).is_ok());
    for bad in [
        DataType::Decimal {
            precision: Some(0),
            scale: None,
        },
        DataType::Decimal {
            precision: Some(39),
            scale: None,
        },
        DataType::Decimal {
            precision: None,
            scale: Some(2),
        },
        DataType::decimal_ps(5, 6),
    ] {
        let e = with(bad.clone()).unwrap_err().0;
        assert!(
            matches!(&e[..], [ValidationError::InvalidDecimal { .. }]),
            "{bad:?}: {e:?}"
        );
    }
    let e = with(DataType::Custom("  ".into())).unwrap_err().0;
    assert!(
        matches!(&e[..], [ValidationError::EmptyCustomType { .. }]),
        "{e:?}"
    );
}

#[test]
fn a_tie_needs_two_roles() {
    let e = errors(base().tie(Tie::builder("t").role(Role::anchor("VS").identifier())));
    assert!(
        e.contains(&ValidationError::TieTooFewRoles {
            tie: "t".into(),
            roles: 1
        }),
        "{e:?}"
    );
}

#[test]
fn a_tie_needs_an_identifier_and_an_anchor_among_identifiers() {
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS"))
                .role(Role::anchor("HB")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::TieNoIdentifier { .. }]),
        "{e:?}"
    );

    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS"))
                .role(Role::knot("VTY").identifier()),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::TieKnotOnlyIdentifier { .. }]),
        "{e:?}"
    );

    // Valid: a knotted role next to an identifier anchor role, and all roles identifying (n:m).
    base()
        .tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::knot("VTY")),
        )
        .build()
        .unwrap();
    base()
        .tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::anchor("HB").identifier()),
        )
        .build()
        .unwrap();
}

#[test]
fn a_repeated_target_needs_unique_role_names() {
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::anchor("VS")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::AmbiguousRole { target, .. }] if target.as_str() == "VS"),
        "{e:?}"
    );

    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").named("parent").identifier())
                .role(Role::anchor("VS").named("Parent")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::DuplicateRoleName { .. }]),
        "{e:?}"
    );

    base()
        .tie(
            Tie::builder("t")
                .role(Role::anchor("VS").named("parent").identifier())
                .role(Role::anchor("VS").named("child")),
        )
        .build()
        .unwrap();
}

#[test]
fn navigations_are_only_on_anchor_roles_and_do_not_clash() {
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier())
                .role(Role::knot("VTY").navigates("kind")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::NavigationOnKnotRole { .. }]),
        "{e:?}"
    );

    // Clash with an attribute of the same anchor.
    let e = errors(
        base().tie(
            Tie::builder("t")
                .role(Role::anchor("VS").identifier().navigates("name"))
                .role(Role::anchor("HB")),
        ),
    );
    assert!(
        matches!(&e[..], [ValidationError::NavigationClash { anchor, name, .. }] if anchor == "Vessel" && name == "name"),
        "{e:?}"
    );

    // Clash between two ties on the same anchor.
    let e = errors(
        base()
            .tie(
                Tie::builder("a")
                    .role(Role::anchor("VS").identifier().navigates("port"))
                    .role(Role::anchor("HB")),
            )
            .tie(
                Tie::builder("b")
                    .role(Role::anchor("VS").identifier().navigates("Port"))
                    .role(Role::anchor("HB")),
            ),
    );
    assert!(
        matches!(&e[..], [ValidationError::NavigationClash { name, .. }] if name == "port"),
        "{e:?}"
    );

    // The same name on different anchors is fine.
    base()
        .tie(
            Tie::builder("a")
                .role(Role::anchor("VS").identifier().navigates("port"))
                .role(Role::anchor("HB").navigates("fleet")),
        )
        .tie(
            Tie::builder("b")
                .role(Role::anchor("HB").identifier().navigates("port"))
                .role(Role::anchor("VS").navigates("harbour")),
        )
        .build()
        .unwrap();
}

#[test]
fn malformed_names_are_reported_with_their_location() {
    let e = errors(AnchorModel::builder("t").anchor(
        Anchor::builder("V", "Vessel").attribute(Attribute::stat(
            "NAM",
            "bad name",
            DataType::Text,
        )),
    ));
    assert!(e.iter().any(|x| matches!(x, ValidationError::InvalidIdentifier { at, source: IdentError::MnemonicLength(1), .. } if at == "anchor Vessel")), "{e:?}");
    assert!(e.iter().any(|x| matches!(x, ValidationError::InvalidIdentifier { at, source: IdentError::DescriptorChars, .. } if at == "anchor Vessel attribute bad name")), "{e:?}");
}

#[test]
fn every_problem_is_reported_at_once() {
    let e = errors(
        AnchorModel::builder("t")
            .knot(Knot::builder("K1", "K"))
            .anchor(
                Anchor::builder("VS", "Vessel")
                    .attribute(Attribute::stat_knot("TYP", "kind", "ZZZ")),
            )
            .tie(Tie::builder("t").role(Role::anchor("VS"))),
    );
    assert!(e.len() >= 4, "{e:?}");
}

#[test]
fn error_messages_read_well() {
    let errs = base()
        .anchor(Anchor::builder("VS", "Ship"))
        .tie(Tie::builder("t").role(Role::anchor("VS")))
        .build()
        .unwrap_err();
    let text = errs.to_string();
    assert!(text.starts_with("invalid model (3 problems):"), "{text}");
    assert!(
        text.contains("mnemonic VS is used by both anchor Vessel and anchor Ship"),
        "{text}"
    );
    assert!(
        text.contains("tie t: a tie needs at least two roles, found 1"),
        "{text}"
    );
    assert!(
        text.contains("tie t: at least one role must be an identifier"),
        "{text}"
    );
}

#[test]
fn a_nul_character_in_a_knot_value_is_rejected() {
    let err = AnchorModel::builder("m")
        .knot(Knot::builder("KND", "Kind").values(["fine", "bad\0value"]))
        .anchor(Anchor::builder("AB", "Thing"))
        .build()
        .unwrap_err();
    assert!(
        err.to_string().contains("contains a NUL character"),
        "{err}"
    );
}
