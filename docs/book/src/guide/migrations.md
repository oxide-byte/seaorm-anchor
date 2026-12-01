# Migrations and schema evolution

Evolution is add-only, as in Anchor Modeling: a new model version adds anchors, attributes, knots, knot values
and ties as new tables, and existing tables are never altered. The rules are in
[ADR 0016](../design/adr/0016-schema-evolution.md).

```rust,ignore
use sea_orm_migration::prelude::*;
use seaorm_anchor_migration::{migrations, Force, ModelVersion};

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        migrations(&AnchorNaming, vec![
            ModelVersion::new("m20261201_000001_maritime_v1", maritime_v1()),
            ModelVersion::new("m20270115_000001_maritime_v2", maritime_v2()),
            // A destructive change must say so:
            ModelVersion::new("m20270301_000001_maritime_v3", maritime_v3()).force(Force::none().allow_drops()),
        ]).expect("the model versions are valid")
    }
}
```

The first version creates everything, each next one is the difference to the previous. A model has a `version`
that must increase. Problems are errors when the list is built, so a bad change never reaches a database.

## What happens to a change

| Change | Result |
|---|---|
| New knot, knot value, anchor, attribute, tie | Automatic. New tables, seed rows and indexes, and the views of the affected anchors are replaced |
| `required` or navigation name changed | Automatic. Only views and functions change |
| Remove an anchor, attribute, tie, knot, knot value | Needs `Force::allow_drops()` (or `allow_knot_value_edits()` for a value). Cannot be rolled back |
| Edit a knot label | Needs `Force::allow_knot_value_edits()` |
| Static to historized, or back | Needs `Force::allow_historization_changes()`. Static to historized keeps each value from when it was loaded, the other way keeps only the current value |
| Rename (descriptor changed) | Rejected: names are identity |
| Attribute type changed | Rejected: add a new attribute and remove the old one |
| Roles of a tie changed | Rejected |
| Naming strategy changed | Rejected: it would rename every table |

The messages say what to do instead:

```text
these model changes cannot be migrated:
  - renaming attribute Vessel.name to Vessel.title: names are identity, so this is a different object
    and the old one stays. Keep the old name, or add the new object next to it and remove the old one
    with an explicit force
these model changes destroy or rewrite data and need an explicit force:
  - removing attribute Vessel.flag (FLG): drops its table and all its history. It looks like a rename
    to flag (FLX), and names are identity (allow with Force::allow_drops())
```

## Seeing a migration

`evolve(&old, &AnchorNaming, &new, &AnchorNaming, &Force::none())` returns an `Evolution` whose `script()` is
the SQL with a comment per step, and `down_sql()` is the way back, or an error naming the step that destroyed
data.

## What the database records

Every migration records the model and the naming it deployed in `<schema>.anchor_model_history`.

```rust,ignore
verify(&db, &model, &AnchorNaming).await?;   // at startup: is the database what the code expects?
let evolution = evolve_from_database(&db, &next_model, &AnchorNaming, &Force::none()).await?;
```

`verify` reports a database that is behind or ahead of the code, or that was created with other names.
