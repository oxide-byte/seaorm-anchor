# Escape hatch: physical tables

The generated tables are ordinary Postgres tables, so they can be used as plain SeaORM entities. This is
**opt-in and advanced**: the normal API never needs it, and it does not apply the history rules.

The names are the ones the naming strategy produces ([Naming conventions](../reference/naming.md)): the table
`vs_nam_vessel_name` holds the names of vessels, with the columns `vs_id`, `value` and `valid_during`.
`catalog.plan()` lists every table and column.

```rust,ignore
{{#include ../../../../examples/maritime/src/physical.rs:9:}}
```

```rust,ignore
let rows = vessel_name::Entity::find()
    .filter(vessel_name::Column::VsId.eq(kestrel))
    .order_by_asc(vessel_name::Column::ValidDuring)
    .all(&db)
    .await?;
// vs_nam_vessel_name: Kestrel ["1958-06-14 00:00:00+00","1974-03-01 00:00:00+00")
// vs_nam_vessel_name: Silver Dawn ["1974-03-01 00:00:00+00",)
```

Things to know:

- **Ranges are text.** `sea-query-sqlx` 0.9.1 cannot bind a range value, so `valid_during` is mapped as a `String`
  with `select_as = "text"` and `save_as = "tstzrange"`.
- **Qualify the schema.** Use `schema_name = "..."` on the entity, or put the schema on the connection's
  `search_path` as the example does.
- **Reads are safe, writes are on your own.** The database still rejects overlapping intervals, but the rules that
  merge equal neighbours, fill gaps and close the open row live in the runtime layer. Write through the logical API.
- **Views and functions** (`lvs_vessel`, `pvs_vessel(ts)`, `dvs_vessel(t1, t2)`) can be mapped the same way for
  reporting tools ([Generated schema](../reference/schema.md)).
