# Defining a model: the maritime example

A model is described with derive macros, which are sugar over the builder API. Both produce the same model,
and a test requires the same fingerprint, canonical form and DDL for the maritime example. The syntax is in
[ADR 0014](../design/adr/0014-derive-macro-syntax.md). Mnemonics are explicit and part of every physical name,
descriptors default to the Rust name.

```rust,ignore
use seaorm_anchor::prelude::*;

// A knot: a small immutable lookup. Labels default to the variant name in sentence case.
#[derive(Knot, Clone, Copy, Debug, PartialEq)]
#[knot(mnemonic = "VTY", descriptor = "VesselType")]
pub enum VesselType { Trawler, Longliner, PurseSeiner, Drifter, Ferry, Cargo, Sailing }

// An anchor: one logical entity. Each field becomes its own attribute table.
#[derive(Anchor, Clone, Debug, PartialEq)]
#[anchor(mnemonic = "VS", descriptor = "Vessel")]
pub struct Vessel {
    pub id: AnchorId,

    #[attr(mnemonic = "NAM", historized)]                    // vessels get renamed
    pub name: String,

    #[attr(mnemonic = "TYP", knot = VesselType, historized)] // converted
    pub vessel_type: VesselType,

    #[attr(mnemonic = "LEN", historized)]
    pub length_m: Option<Decimal>,                           // Option: optional attribute

    #[attr(mnemonic = "BLT", static)]                        // never changes
    pub year_built: Option<i16>,
}

// A tie: a relationship, exposed as navigation on both sides.
#[derive(Tie)]
#[tie(descriptor = "isHomePortOf", historized)]
pub struct HomePort {
    #[role(anchor = Vessel, identifier, navigates = "home_port")]
    pub vessel: AnchorId,
    #[role(anchor = Harbour, navigates = "home_fleet")]
    pub harbour: AnchorId,
}

let model = AnchorModel::builder("maritime")
    .with_knot::<VesselType>()
    .with_anchor::<Vessel>()
    .with_anchor::<Harbour>()
    .with_tie::<HomePort>()
    .build()?;
```

Field types give the database type (`String`, `bool`, `i16`, `i32`, `i64`, `f32`, `f64`, `Decimal`, `NaiveDate`,
`DateTime`, `Uuid`, `serde_json::Value`, `Vec<u8>`). Anything else needs `datatype = "..."`, for example
`datatype = "custom(point)"`.

## Typed reads and writes

```rust,ignore
let catalog = Catalog::new(model, AnchorNaming)?;

let id = catalog.insert_entity(&vessel).valid_from(date(1958, 6, 14)).exec(&db).await?;
let trawlers: Vec<Vessel> = catalog
    .find::<Vessel>()
    .filter(vessel::Column::VesselType.eq(VesselType::Trawler))
    .order_by_asc(vessel::Column::Name)
    .all(&db)
    .await?;
catalog.update_entity(id, &Vessel { name: "Silver Dawn".into(), ..old }).valid_from(date(1974, 3, 1)).exec(&db).await?;
```

`vessel::Column` is generated, so a typo in a field name is a compile error. `update_entity` writes only the
fields that changed. See [Reading and filtering](queries.md) and [Writing and history](writes.md) for the
untyped API underneath.

## Without macros

The builder form needs no macros and is what migrations and tools use:

```rust,ignore
use seaorm_anchor_model::*;

let model = AnchorModel::builder("maritime")
    .knot(Knot::builder("VTY", "VesselType").values(["Trawler", "Longliner", "Purse seiner"]))
    .anchor(
        Anchor::builder("VS", "Vessel")
            .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
            .attribute(Attribute::historized_knot("TYP", "vessel_type", "VTY").required())
            .attribute(Attribute::stat("BLT", "year_built", DataType::SmallInt)),
    )
    .build()?;
```

## Compile-time checks

The derives report mistakes where they are written: a missing or malformed mnemonic, a duplicate attribute
mnemonic, `historized` and `static` missing or both given, an unknown option, a field without `#[attr]`, a
missing key, an unknown Rust type without `datatype`, a knot with no values, a tie without an identifier role.
Using a type that is not a knot or an anchor reads `` `NotAKnot` is not a knot ``.
