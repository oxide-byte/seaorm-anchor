# ADR 0014: Derive macro syntax

- Status: accepted
- Date: 2026-12-01
- Scope reference: §3.2 a, ADR 0002, ADR 0003

## Context

ADR 0002 makes the builder the core and the macros sugar that must describe the same model. Step 12 fixes the syntax, which is expensive to change after release.

## Decision

1. **Three derives**, re-exported by the `seaorm-anchor` facade, which generated code refers to as `::seaorm_anchor`:
   - `#[derive(Knot)]` on an enum: `#[knot(mnemonic = "VTY", descriptor = "VesselType")]`, `#[knot(label = "...")]` on a variant. The descriptor defaults to the type name, and the label to the variant name in sentence case (`PurseSeiner` is `Purse seiner`). Ids are 1, 2, 3 in declaration order, so reordering variants changes the model.
   - `#[derive(Anchor)]` on a struct with a key `id: AnchorId`: `#[anchor(mnemonic = "VS", descriptor = "Vessel")]`, and per field `#[attr(mnemonic = "NAM", historized | static, knot = Kind, datatype = "...", descriptor = "...")]`. A field of type `Option<T>` is an optional attribute and any other type is required. The descriptor defaults to the field name.
   - `#[derive(Tie)]` on a struct with one field per role: `#[tie(descriptor = "isHomePortOf", historized)]`, `#[role(anchor = Vessel | knot = Kind, identifier, navigates = "home_port", name = "parent")]`.
2. **Data types come from the Rust type** for `String`, `bool`, `i16`, `i32`, `i64`, `f32`, `f64`, `Decimal`, `NaiveDate`, `DateTime`, `Uuid`, `serde_json::Value` and `Vec<u8>`. Anything else needs `datatype = "text | bool | smallint | int | bigint | decimal | decimal(p,s) | float | double | date | timestamp | uuid | json | bytes | custom(<postgres type>)"`.
3. **Registration is explicit.** The model is assembled with `AnchorModel::builder("schema").with_knot::<K>().with_anchor::<A>().with_tie::<T>()`. The derives implement `KnotDef`, `AnchorDef` and `TieDef`, which return the same builders as the hand-written API, and a test requires the maritime model to have the same fingerprint, canonical form and DDL either way.
4. **What an anchor derive generates:** `AnchorDef`, `FromRow` (so only the attribute tables of its fields are read), `LogicalEntity` (typed insert and update from a struct), and a module named after the struct in snake case with a `Column` enum (`vessel::Column::Name.eq("x")`). A knot derive also generates `KnotEnum` and `From<Kind> for Value`.
5. **Checks at compile time**, with the span on the offending token: missing or malformed mnemonic, duplicate attribute mnemonic, neither or both of `historized` and `static`, unknown option, a field without `#[attr]`, a missing key, an unknown Rust type without `datatype`, a knot with no values or two equal labels, a tie with fewer than two roles or no identifier. A knot or anchor reference that is not one gets a "`X` is not a knot" error from `diagnostic::on_unimplemented`.
6. **Typed API.** `catalog.find::<Vessel>()`, `find_by_id`, `insert_entity(&vessel)`, `update_entity(id, &vessel)`. The key of a struct is ignored on insert. A required field with no stored value (for example after `close`) is `ReadError::MissingValue`.

## Consequences

- The macros stay thin: one `quote!` per derive, no logic that the builder lacks.
- The generated module name can clash with a module the user already has with the snake-case name of the struct.
- Ties are described, not instantiated: link and unlink use the runtime handles by role name (ADR 0013). A typed link struct is future work.
- The key of knot variants is positional. Add new variants at the end.
