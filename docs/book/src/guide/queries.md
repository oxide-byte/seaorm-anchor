# Reading and filtering

Reads go through `seaorm-anchor-orm`. You work with an entity (`Vessel`) and its fields. You never name an
attribute, knot or tie table, and you never write a join. The design is in
[ADR 0011](../design/adr/0011-runtime-read-path.md).

```rust,ignore
use seaorm_anchor_orm::{Catalog, Filter, FromRow, KnotEnum, ReadError, Row};

// Built once at startup, from the model and the naming strategy the database was created with.
let catalog = Catalog::new(model, AnchorNaming)?;
let vessel = catalog.entity("Vessel")?;

// A struct says which fields it needs. Only those attribute tables are read.
struct Vessel { id: i64, name: Option<String>, vessel_type: Option<VesselType> }

impl FromRow for Vessel {
    const FIELDS: &'static [&'static str] = &["name", "vessel_type"];
    fn from_row(row: &Row) -> Result<Self, ReadError> {
        Ok(Self { id: row.id(), name: row.value("name")?, vessel_type: row.knot("vessel_type")? })
    }
}

let trawlers: Vec<Vessel> = vessel
    .find()
    .filter(Filter::eq("vessel_type", "Trawler").and(Filter::gte("year_built", 1950i16)))
    .order_by_asc("name")
    .limit(20)
    .all_as(&db)
    .await?;

let one: Option<Vessel> = vessel.find_by_id(42).one_as(&db).await?;
let how_many = vessel.find().filter(Filter::is_null("vessel_type")).count(&db).await?;
```

## What you get

- **Fields.** Attributes appear under their snake_case descriptor (`year_built`), the key is `id`, and a to-one
  tie shows the partner's key as `{navigation}_id` (`home_port_id`).
- **Absence is `None`.** A vessel with no recorded length has `length_m: None`. A vessel that was renamed shows
  only its current name, and a former name does not match a filter.
- **Knots are enums.** A knotted field is read as its label. Implement `KnotEnum` for your enum, or compare
  with the label in filters (`Filter::eq("vessel_type", "Trawler")`). A label the knot does not have is
  rejected with the list of valid ones.
- **Partial reads are cheap.** A query joins one table per selected, filtered or ordered field (two for a
  knotted field), however many attributes the entity has. `Select::join_count()` and `Select::sql()` show it.
- **Stable order.** Results end in `id` ascending, so paging is deterministic. Missing values sort last
  ascending and first descending.
- **Errors name entities and fields.** `Vessel has no field "nme", its fields are: id, year_built, ...`, never a
  table name.

## Filters

`eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `between`, `is_in`, `like`, `is_null`, `is_not_null`, combined with
`and`, `or` and `negate`. Values convert from Rust types (`&str`, integers, `Decimal`, dates, `Uuid`). Integer
literals fit any integer field if they are in range.

Comparisons follow SQL, as in plain SeaORM. A vessel with no type matches neither `eq("vessel_type", "Trawler")`
nor `ne("vessel_type", "Trawler")`. To include it, write
`Filter::ne("vessel_type", "Trawler").or(Filter::is_null("vessel_type"))`.

## Not yet

Reads return the latest state. `as_of` and `history` arrive with Step 13, navigation to the partner entity and
to-many ties with Step 11, typed columns and the `Vessel::find()` form with the derive macros in Step 12.
