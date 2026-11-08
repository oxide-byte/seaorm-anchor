# ADR 0011: Runtime read path

- Status: accepted
- Date: 2026-11-08
- Scope reference: §3.1 items 1, 2, 4, 6, 8 and 9, spike report (read strategy)

## Context

Step 9 gives application code logical reads. The spike showed that a query rewriter that joins only the attribute tables a query needs beats the latest view by 3x to 13x, and ADR 0010 keeps the view for SQL clients. Derive macros (Step 12) do not exist yet.

## Decision

1. **Dynamic core, typed edge.** A `Catalog` (model plus physical plan) hands out `Entity` values. A query is a `Select` over logical field names, and it returns `Row`s. A hand-written struct implements `FromRow` (its `FIELDS`, and `from_row`), which Step 12 will derive. Field names are checked when the query is built, not at compile time.
2. **Query rewriting.** The SQL joins exactly the attribute tables behind the fields that are selected, filtered or ordered, left joined on the open row, plus the knot table for a knotted field. The view is not used. Reading `n` fields costs at most `n` joins (two for a knotted field), however wide the entity is.
3. **Partial selection is derived.** `all_as::<T>()` selects `T::FIELDS`. The caller never lists fields separately from the struct.
4. **Absence is `NULL`.** A field with no row is `Value::Null`, which the typed getters return as `None`. A field the query did not select is a different case, and `Row::get` and `Row::value` report it as absent or `NotSelected`.
5. **Knots are labels.** A knotted field is read as its text label and mapped to a Rust enum through `KnotEnum`. Filters compare it with the label, and a label the knot does not have is rejected when the query is built, listing the allowed ones. Custom types such as `point` are read as text.
6. **SQL comparison semantics.** An instance with no value matches neither `eq` nor `ne`, nor their negation. `is_null` is the way to ask for absence, and combines with `or`. This matches plain SeaORM.
7. **Stable order.** Every query ends with `id asc`, so `one`, paging and tests are deterministic. Missing values sort last in ascending order, as in Postgres.
8. **Errors speak the logical model.** `ReadError` names entities and fields. A database failure is wrapped with the entity name.
9. **Reserved name.** The entity key is the field `id`, so an attribute called `id` is rejected when the catalog is built.
10. **Latest only.** Time travel (`as_of`, `history`) is Step 13.

## Consequences

- Application code names no table, join or relation for attribute data. A to-one tie is the field `home_port_id`, the key of the partner. Navigating to the partner entity and to-many navigations come with ties (Step 11).
- Fields are strings until the derive macros give typed columns. Typos fail at the first call, with a message that lists the fields.
- The planner and the rewriter share one description of the entity (`ReadSurface`), so the view and the runtime cannot disagree on column names.
