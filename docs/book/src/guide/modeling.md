# Defining a model: the maritime example

A model is built in plain Rust. Mnemonics are explicit and part of every physical name, descriptors
default to the logical name. `build()` validates and returns every problem found.

```rust,ignore
use seaorm_anchor_model::*;

let model = AnchorModel::builder("maritime")
    .knot(Knot::builder("VTY", "VesselType").values(["Trawler", "Longliner", "Ferry"]))
    .anchor(
        Anchor::builder("VS", "Vessel")
            .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
            .attribute(Attribute::historized_knot("TYP", "vessel_type", "VTY").required())
            .attribute(Attribute::stat("BLT", "year_built", DataType::SmallInt)),
    )
    .anchor(Anchor::builder("HB", "Harbour")
        .attribute(Attribute::historized("NAM", "name", DataType::Text).required()))
    .tie(
        Tie::builder("isHomePortOf")
            .historized()
            .role(Role::anchor("VS").identifier().navigates("home_port"))
            .role(Role::anchor("HB").navigates("home_fleet")),
    )
    .build()?;
```

Generate the schema:

```rust,ignore
use seaorm_anchor_postgres::plan;

let sql = plan(&model, AnchorNaming)?.to_sql();
```

The complete model used in tests is `seaorm_anchor_model::fixtures::maritime()`, available with the
`fixtures` feature. The derive-macro form arrives in a later step, and the runtime API for reading and
writing `Vessel` is not implemented yet.
