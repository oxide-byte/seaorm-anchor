# Temporal modeling

seaorm-anchor models **valid time**: when a fact is true in the world, as opposed to when it was recorded.

- Every row of a historized attribute or tie has a `valid_during tstzrange`, a half-open interval `[from, to)`. The
  value that is current has an open end.
- The database enforces that intervals of one key never overlap: the primary key is
  `(key, valid_during WITHOUT OVERLAPS)`, which needs Postgres 18 and `btree_gist`
  ([ADR 0001](../design/adr/0001-valid-time-representation.md)).
- A value holds from its start until the next change. Writing the same value again changes nothing, and equal
  neighbours merge ([ADR 0012](../design/adr/0012-write-path-and-history-rules.md)).
- **Each attribute has its own timeline.** Renaming a vessel does not touch its type or length rows. A logical state
  is the combination of every field's value at one instant.

```text
name    |-- Kestrel --------|-- Silver Dawn ---------------------------->
type    |-- Trawler ------------------------|-- Purse seiner ------------>
length  |-- 48.2 -------------------------- |-- 54.0 --------------------->
        1958          1974          1981-09-20
```

## Querying time

| Question | API |
|---|---|
| What is it now? | `find()`, the latest state |
| What was it at `t`? | `.as_of(t)` ([Time travel](../guide/temporal-queries.md)) |
| What is its life story? | `.history()`, one entry per stretch in which nothing changed |
| What changed between `t1` and `t2`? | `.changed_between(t1, t2)` |

Reads default to the latest state. Past states return the same logical rows or structs, never raw history rows.

## What is not modelled

Valid time is the only time axis. **Transaction time** (when the database learned a fact, so that you can ask what
you believed last year) is not supported in this version. A proposal is in
[ADR 0018](../design/adr/0018-bitemporal-transaction-time.md).
