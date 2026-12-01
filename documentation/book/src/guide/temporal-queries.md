# Time travel: as_of, history, diff

Reads return the latest state. Three modifiers ask about the past, and all return the same logical rows or
structs, never raw history rows. The rules are in [ADR 0015](../design/adr/0015-temporal-queries.md).

```rust,ignore
// The vessel as it was in 1975: "Silver Dawn", still a trawler, 48.2 m.
let in_1975: Option<Vessel> = catalog.find_by_id::<Vessel>(id).as_of(date(1975, 1, 1)).one(&db).await?;

// Its life story as logical states.
let story: Vec<Versioned<Vessel>> = catalog.find_by_id::<Vessel>(id).history().all(&db).await?;
// 1958-06-14 .. 1974-03-01  Kestrel      Trawler      48.2 m
// 1974-03-01 .. 1981-09-20  Silver Dawn  Trawler      48.2 m
// 1981-09-20 .. open        Silver Dawn  PurseSeiner  54.0 m

// What changed across the 1970s.
let changes: Vec<Change<Vessel>> = catalog.find::<Vessel>().changed_between(date(1970, 1, 1), date(1980, 1, 1)).all(&db).await?;

// Which harbours were at least 8 m deep in 1990?
let deep = harbours.find().as_of(date(1990, 1, 1)).filter(Filter::gte("depth_m", 8)).all(&db).await?;
```

The untyped form is the same on `entity.find()`: `as_of`, `strict`, `history`, `changed_between`.

## as_of

Every historized field shows the value whose interval contains the instant, and navigation and eager loading read
the partners and the links at that instant too. Static fields never change. Filters, ordering and counts all see
the state at that time.

- **Before the first record** the read is lenient: the instance is returned with missing fields. Add `.strict()`
  to get `Vessel 3 has no recorded history before 1958-06-14 (name), asked for 1950-01-01` instead.
- **After a close** the fields are missing, in both modes.
- Instants have microsecond precision, like the database.

## history

`history()` merges the intervals of the fields you read into states. A new state starts whenever any of them
changes, and fields that change at the same instant make one state. Reading fewer fields gives fewer states:
`select(["name"])` ignores the conversion in 1981.

- Stretches in which none of the read fields has a value are left out (before the first record, after a close).
- The filter is applied to each state, so `filter(name = "Kestrel").history()` returns only the Kestrel stretch.
- It needs at least one historized field, otherwise there is nothing to reconstruct.
- For many instances, filter on the key or page: it reads their whole histories.

## changed_between

Compares the state at two instants by value. Each `Change` has `before`, `after` (`None` if no historized field
had a value then) and the list of changed fields. An instance is included if it matches the filter at either
instant. A vessel registered inside the window has no `before`, a vessel closed inside it has no `after`.
