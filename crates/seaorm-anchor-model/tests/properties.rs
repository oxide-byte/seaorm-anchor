//! Serialization and fingerprint stability.
use proptest::prelude::*;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;

/// Parameters for one generated model. Everything is derived from indices, so mnemonics and
/// descriptors are unique and valid by construction.
#[derive(Clone, Debug)]
struct Spec {
    anchors: Vec<Vec<(bool, u8, bool, bool)>>, // per anchor: (historized, type, required, knot ref)
    knots: Vec<u8>,                            // value counts
    ties: Vec<(usize, usize, bool)>,           // (first anchor, second anchor, historized)
}

fn spec() -> impl Strategy<Value = Spec> {
    (
        prop::collection::vec(
            prop::collection::vec((any::<bool>(), 0u8..6, any::<bool>(), any::<bool>()), 0..5),
            1..5,
        ),
        prop::collection::vec(1u8..4, 0..3),
        prop::collection::vec((0usize..8, 0usize..8, any::<bool>()), 0..4),
    )
        .prop_map(|(anchors, knots, ties)| Spec {
            anchors,
            knots,
            ties,
        })
}

fn data_type(i: u8) -> DataType {
    match i {
        0 => DataType::Text,
        1 => DataType::Int,
        2 => DataType::Bool,
        3 => DataType::decimal_ps(10, 2),
        4 => DataType::Timestamp,
        _ => DataType::Custom("point".into()),
    }
}

fn build(s: &Spec) -> AnchorModel {
    let mut b = AnchorModel::builder("gen");
    for (i, n) in s.knots.iter().enumerate() {
        let values: Vec<String> = (0..*n).map(|v| format!("v{v}")).collect();
        b = b.knot(
            Knot::builder(&format!("KN{i}"), &format!("Knot{i}"))
                .values(values.iter().map(String::as_str)),
        );
    }
    for (i, attrs) in s.anchors.iter().enumerate() {
        let mut a = Anchor::builder(&format!("AN{i}"), &format!("Anchor{i}"));
        for (j, (hist, ty, req, knot)) in attrs.iter().enumerate() {
            let (m, d) = (format!("AT{j}"), format!("attr{j}"));
            let ab = match (*knot && !s.knots.is_empty(), *hist) {
                (true, true) => Attribute::historized_knot(&m, &d, "KN0"),
                (true, false) => Attribute::stat_knot(&m, &d, "KN0"),
                (false, true) => Attribute::historized(&m, &d, data_type(*ty)),
                (false, false) => Attribute::stat(&m, &d, data_type(*ty)),
            };
            a = a.attribute(if *req { ab.required() } else { ab });
        }
        b = b.anchor(a);
    }
    let n = s.anchors.len();
    for (i, (x, y, hist)) in s.ties.iter().enumerate() {
        let (x, y) = (x % n, y % n);
        let mut t = Tie::builder(&format!("tie{i}"));
        if *hist {
            t = t.historized();
        }
        let (r1, r2) = if x == y {
            (
                Role::anchor(&format!("AN{x}")).named("first"),
                Role::anchor(&format!("AN{y}")).named("second"),
            )
        } else {
            (
                Role::anchor(&format!("AN{x}")),
                Role::anchor(&format!("AN{y}")),
            )
        };
        b = b.tie(
            t.role(r1.identifier().navigates(&format!("out{i}")))
                .role(r2.navigates(&format!("in{i}"))),
        );
    }
    b.build().expect("generated models are valid")
}

/// Deterministic Fisher-Yates driven by a seed.
fn shuffle<T>(v: &mut [T], seed: u64) {
    let mut x = seed | 1;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

fn shuffled(m: &AnchorModel, seed: u64) -> AnchorModel {
    let mut m = m.clone();
    shuffle(&mut m.anchors, seed);
    shuffle(&mut m.knots, seed.wrapping_add(1));
    shuffle(&mut m.ties, seed.wrapping_add(2));
    for a in &mut m.anchors {
        shuffle(&mut a.attributes, seed.wrapping_add(3));
    }
    for k in &mut m.knots {
        shuffle(&mut k.values, seed.wrapping_add(4));
    }
    m
}

proptest! {
    #[test]
    fn generated_models_validate_and_round_trip(s in spec()) {
        let m = build(&s);
        prop_assert!(m.validate().is_ok());
        let json = serde_json::to_string(&m).unwrap();
        let back: AnchorModel = serde_json::from_str(&json).unwrap();
        prop_assert_eq!(&back, &m);
        prop_assert_eq!(back.fingerprint(), m.fingerprint());
        // Serializing again gives identical text.
        prop_assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    #[test]
    fn fingerprint_ignores_declaration_order_and_version(s in spec(), seed in any::<u64>(), version in any::<u32>()) {
        let m = build(&s);
        let mut other = shuffled(&m, seed);
        other.version = version;
        prop_assert_eq!(other.fingerprint(), m.fingerprint());
        prop_assert_eq!(other.canonical_form(), m.canonical_form());
    }

    #[test]
    fn fingerprint_changes_with_structure(s in spec()) {
        let m = build(&s);
        let base = m.fingerprint();

        let mut a = m.clone();
        a.schema = Descriptor::new("other").unwrap();
        prop_assert_ne!(a.fingerprint(), base);

        if let Some(attr) = m.anchors.iter().flat_map(|a| a.attributes.iter()).next() {
            let mut b = m.clone();
            let target = &mut b.anchors.iter_mut().find(|a| !a.attributes.is_empty()).unwrap().attributes[0];
            target.required = !attr.required;
            prop_assert_ne!(b.fingerprint(), base);
            let mut c = m.clone();
            let target = &mut c.anchors.iter_mut().find(|a| !a.attributes.is_empty()).unwrap().attributes[0];
            target.kind = match attr.kind { AttributeKind::Static => AttributeKind::Historized, AttributeKind::Historized => AttributeKind::Static };
            prop_assert_ne!(c.fingerprint(), base);
        }
        if let Some(t) = m.ties.first() {
            let mut d = m.clone();
            d.ties[0].historized = !t.historized;
            prop_assert_ne!(d.fingerprint(), base);
            let mut e = m.clone();
            e.ties[0].roles.reverse();
            prop_assert_ne!(e.fingerprint(), base, "role order is significant");
        }
    }
}

#[test]
fn maritime_fingerprint_is_stable() {
    // Pinned. If this changes, the canonical encoding changed: bump FORMAT in version.rs
    // and update this value deliberately.
    let m = maritime();
    assert_eq!(
        m.fingerprint().to_hex(),
        "8ff85bc9621858cbfb15e9d9037ebe31a9166d2844089e82870d8a47e28c4795"
    );
    assert_eq!(m.fingerprint(), maritime().fingerprint());
}

#[test]
fn maritime_canonical_form_starts_as_documented() {
    let c = maritime().canonical_form();
    let head: Vec<&str> = c.lines().take(6).collect();
    assert_eq!(
        head,
        [
            "seaorm-anchor-model/1",
            "schema maritime",
            "knot GTY GearType",
            "  value 1 5:Trawl",
            "  value 2 8:Longline",
            "  value 3 11:Purse seine"
        ]
    );
    assert!(c.contains("tie isHomePortOf historized\n  role anchor VS - id home_port\n  role anchor HB - - home_fleet\n"));
}
