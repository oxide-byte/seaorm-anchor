# Writing and history

Writes go through the same logical entity as reads and never name a table. Each write is one transaction.
The rules are in [ADR 0012](../design/adr/0012-write-path-and-history-rules.md).

```rust,ignore
let vessel = catalog.entity("Vessel")?;

// Insert: the anchor row plus a row per given field. Required fields must be given.
let id = vessel.insert()
    .set("name", "Kestrel")
    .set("vessel_type", "Trawler")        // a knot label
    .set("year_built", 1958)
    .valid_from(date(1958, 6, 14))        // optional, default: now
    .exec(&db).await?;

// Update: only changed fields are written. Historized fields close the old row and open a new one.
let report = vessel.update(id)
    .set("name", "Silver Dawn")
    .clear("flag")
    .valid_from(date(1974, 3, 1))
    .exec(&db).await?;
// report.written, report.unchanged

// End an instance's history, keeping the past and the static fields.
vessel.close(id).valid_from(date(2000, 1, 1)).exec(&db).await?;

// Remove everything about an instance, history included. Cannot be undone.
vessel.purge(id).exec(&db).await?;
```

Pass a transaction instead of the connection to make the write part of a larger one.

## History rules

A value holds from its start until the next change. Examples with a name history `A [10,50)`, `B [50,∞)`:

| Write | Result |
|---|---|
| `B` at 90 | nothing, `B` already holds |
| `C` at 80 | `B [50,80)`, `C [80,∞)` |
| `C` at 30 | `A [10,30)`, `C [30,50)`, `B [50,∞)`: ends where the next starts |
| `C` at 5 | `C [5,10)`, `A [10,50)`, `B [50,∞)`: before the first interval |
| `C` at 50 | `A [10,50)`, `C [50,∞)`: replaces the interval that starts there |
| `B` at 30 | `A [10,30)`, `B [30,∞)`: equal neighbours merge |
| clear at 70 | `B [50,70)`, then a gap |

Ranges are half-open `[from, to)`, so a new value applies at the instant of the change. Writing the same
value twice is the same as writing it once.

## Fields and errors

- **Static fields** are written once. The same value again is a no-op. A different value or a clear is
  rejected: `Vessel.year_built is static: it already holds 1958 and cannot change to 1960`.
- **Required fields** cannot be left out of an insert or cleared.
- **Knot fields** take a label, and an unknown label lists the valid ones.
- **To-one ties** (`home_port_id`) are written like historized fields. A key that does not exist is
  `Vessel.home_port_id refers to something that does not exist`.
- A failed write leaves nothing behind, and errors name entities and fields, not tables.

## Concurrency

A write locks the instance's anchor row, so writers of one instance take turns and all succeed. The
database's temporal primary key remains the backstop. A violation that still reaches you is a `Conflict`
you can retry.

## Deleting

There is no `delete`. `close` ends the history from a point in time and keeps the past. `purge` removes
everything and also the ties of other instances that point at it. A closed instance still shows up in
reads with empty fields.
