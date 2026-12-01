# Sixth normal form

A table is in sixth normal form (6NF) when it holds a key and at most one fact about it. Every column of a
wide table such as `vessel(id, name, type, length, flag, year_built)` becomes a table of its own:

```text
vs_vessel                 vs_nam_vessel_name          vs_len_vessel_length_m
vs_id                     vs_id   value               vs_id   value
 1                         1      Kestrel              1      48.2
 2                         1      Silver Dawn          2      31.0
```

The anchor table holds only the identity. Each attribute table holds one value per key (and, for an attribute with
history, one row per interval). A property that is not known simply has no row, so there are no `NULL`s in storage.

## What it buys

- **Independent history.** A rename touches the name table. The type and length rows are not rewritten, and each
  attribute has its own timeline.
- **Additive change.** A new attribute is a new table. Nothing existing is altered, so evolution is a matter of adding
  ([Migrations](../guide/migrations.md)).
- **No null handling in storage.** Absence is the absence of a row, and the runtime reads it as `None`.
- **Narrow tables.** Each table is small and has one purpose, which keeps indexes small.

## What it costs

- **Joins.** Reading a whole entity joins one table per attribute. seaorm-anchor joins only the tables a query
  needs ([Reading](../guide/queries.md)), and the generated views join all of them
  ([Performance](../reference/performance.md)).
- **Many tables.** The maritime example has 28.
- **Writes touch several tables.** One logical insert is one anchor row plus a row per given attribute, in one
  transaction.

The point of the framework is that the cost stays out of application code: you work with a `Vessel`, and the
tables, joins and intervals are generated.
