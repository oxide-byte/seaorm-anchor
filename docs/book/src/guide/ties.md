# Ties and relations

A tie is a relationship between anchors, and sometimes knots. You use it as navigation or through its roles.
You never name a tie table. The design is in [ADR 0013](../design/adr/0013-ties-at-runtime.md).

## Navigation

A role's `navigates` name gives an entity a way to reach its partners. `Vessel` has `home_port` and `trips`,
`Harbour` has `home_fleet` and `landings`.

```rust,ignore
let home = catalog.entity("Vessel")?.navigation("home_port")?;   // to-one
let fleet = catalog.entity("Harbour")?.navigation("home_fleet")?; // to-many

// Where is the vessel based now, and in 1975? The partner comes back as a query.
let port = home.find_related(kestrel).one(&db).await?;
let then = home.find_related(kestrel).linked_at(date(1975, 1, 1)).one(&db).await?;

// Which vessels are based in Peterhead? Filters, ordering, paging and count compose.
let vessels = fleet.find_related(peterhead).filter(Filter::eq("vessel_type", "Trawler")).all(&db).await?;

// Move the home port, with the move recorded at its historical date.
home.link(kestrel, peterhead).valid_from(date(1979, 5, 2)).exec(&db).await?;
home.unlink(kestrel, peterhead).valid_from(date(1990, 1, 1)).exec(&db).await?;
```

A navigation is **to-one** when the entity's role is the tie's only identifier. It is also readable as the
field `home_port_id`.

## Eager loading

```rust,ignore
// Trips with their catches: two queries in total, however many trips.
let trips: Vec<(Row, Vec<Row>)> = trip
    .find()
    .with_related(&trip.navigation("catches")?)
    .select_related(["weight_kg"])
    .all(&db)
    .await?;
```

## What a link means

A tie row is identified by its **identifier roles**, and the other roles are its value.

- Linking a vessel to a new harbour **replaces** its home port from that instant on, because the vessel
  identifies the row. A harbour can still have many vessels.
- Historized ties follow the same interval rules as attributes ([Writing and history](writes.md)): backdating,
  merging, and a no-op when the link already holds.
- **Static ties** are written once. The same link again is a no-op. A different partner for the same
  identifier, or an unlink, is `tie wasMadeBy is static: a link cannot change or be removed`.
- `unlink` ends the link at the start instant. If the identifier is linked to a different partner, it is
  `NotLinked`, and if nothing is linked then, nothing happens.

## Any arity: the tie handle

n-ary ties and knotted roles use the tie directly, with roles by name. Knot roles take and return labels.

```rust,ignore
let cast = catalog.tie("wasCast")?;
cast.link()
    .role("actor", actor).role("production", film).role("character", hamlet).role("rating", "good")
    .valid_from(date(1948, 1, 1))
    .exec(&db).await?;

let current = cast.find().role("production", film).all(&db).await?;          // current links
let in_1950 = cast.find().role("actor", actor).linked_at(date(1950, 1, 1)).all(&db).await?;
let every_interval = cast.find().history().all(&db).await?;                   // with from and to
```

## Time

`as_of` reads the whole query at a time, partners and links included
([Time travel](temporal-queries.md)). `linked_at` reads only the tie as of a time and leaves the partners'
fields current.
