# Performance

Measured with `cargo run --release -p seaorm-anchor-orm --example benchmark` on a laptop (Apple silicon), Postgres
18.6 in a container, one client, warm cache.

**Data**: 100000 vessels, each with two names, two types, two home ports, a length (70 percent), a flag
(50 percent) and a year. The **baseline** is one flat table with the current state only, indexed like the
generated tables. It cannot answer a question about the past. All statements, including the baselines, are
prepared with bound parameters. Numbers are relative cost, not capacity.

| Operation | Variant | p50 ms | p95 ms |
|---|---|---:|---:|
| by key, all fields | flat table | 0.195 | 0.247 |
| by key, all fields | latest view | 0.199 | 0.476 |
| by key, all fields | logical API | 0.197 | 0.442 |
| by name | flat table | 0.165 | 0.293 |
| by name | latest view | 0.195 | 0.905 |
| by name | logical API | 0.200 | 0.927 |
| page of 50 by type and year | flat table | 6.245 | 6.964 |
| page of 50 by type and year | latest view | 1.550 | 1.754 |
| page of 50 by type and year | logical API | 1.756 | 3.819 |
| 50 names only, ordered by name | flat table | 0.218 | 0.291 |
| 50 names only, ordered by name | latest view | 77.108 | 84.174 |
| 50 names only, ordered by name | logical API | 16.007 | 17.575 |
| count by type | flat table | 0.614 | 0.704 |
| count by type | logical API | 4.780 | 5.330 |
| insert a vessel (4 fields) | flat table | 0.551 | 1.019 |
| insert a vessel (4 fields) | logical API | 1.275 | 1.442 |
| rename a vessel | flat table | 0.518 | 0.664 |
| rename a vessel (keeps history) | logical API | 0.910 | 1.084 |
| state in 1995 by key | point-in-time function | 0.190 | 0.452 |
| state in 1995 by key | logical API `as_of` | 0.201 | 0.425 |
| history of one vessel | logical API `history` | 0.226 | 0.349 |

## Reading the numbers

- **Lookups by key or by current name cost the same** as on a flat table, about 0.2 ms, because each attribute table
  is reached through its primary key or its partial value index.
- **Filtered pages are competitive** (1.8 against 6.2 ms here, where the flat table scans), because the filter is
  answered by small tables.
- **Writes cost about twice as much**: an insert is an anchor row plus a row per field in a transaction, and a rename
  that keeps history reads the field's intervals and rewrites two rows.
- **Time travel costs nothing extra** for one instance: `as_of` and `history` by key use the same indexes.
- **Reading only names** through the logical API is 5x faster than through the latest view, because only the name
  table is joined.

## Known limits

These tradeoffs are accepted for the current proof of concept; the measurements are not a production-scale performance
guarantee.

- **Ordering the whole table by a field** (`50 names only`: 16 ms against 0.2 ms) needs the field of every instance
  before it can sort, because the anchor table drives the join. Filter first, or page by key.
- **Counting by a field** is a join and an aggregate (4.8 ms against 0.6 ms). Keep the filter selective, or count
  with a key range.
- **A history over many instances** reads whole interval tables. Filter on the key.
- **The latest view joins every attribute**, which is why reads go through the rewriter and not the view.

A bigger machine, a colder cache or more attributes change the absolute numbers. Run the example against your own
model shape before relying on them.
