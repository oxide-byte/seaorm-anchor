# ADR 0015: Temporal queries

- Status: accepted
- Date: 2026-12-01
- Scope reference: §3.2 f, ADR 0008, ADR 0010, ADR 0013

## Context

Step 13 turns the stored intervals into a query API: the state at a time, the story of an instance, and what changed. ADR 0008 fixed lenient reads with a strict opt-in and left the exact semantics to this step. ADR 0013 gave ties a tie-only `linked_at` until this step.

## Decision

1. **`as_of(t)`** reads every historized field (and the links of a related query) as the interval containing `t`, instead of the open one. It works on any query: filters, ordering, counts, navigation and eager loading all see the state at `t`, so a partner is read at `t` as well. `linked_at` stays as the tie-only form and `as_of` sets both. Static fields ignore it. Instants are truncated to microseconds.
2. **Lenient by default.** Where no value held at `t`, the field is missing, and the instance is still returned.
3. **`strict()`** with `as_of` fails with `BeforeHistory` if `t` precedes the instance's first recorded value. "The first recorded value" is the earliest start among all of the entity's historized fields (including to-one ties), and an instance with none recorded counts as before its history. The error names the entity, key, the instant asked for, and the earliest instant with the field that has it. After the last interval ended (a closed instance), `as_of` stays lenient.
4. **`history()`** reconstructs states: the boundaries are every start and end of the intervals of the historized fields that are selected, filtered or ordered by, and each stretch between boundaries is one state. Equal neighbours are merged, and stretches in which none of those fields has a value are left out (before the first record, after a close). The filter is tested on each state, so only matching states are returned, and paging counts states. A selection with no historized field has no history and is an error (`NoHistory`).
5. **`changed_between(t1, t2)`** compares the states at the two instants, by value like the difference function (ADR 0010). An instance is included if it matches the filter at either instant and some selected field differs. `before` or `after` is `None` when no historized field had a value then (it did not exist yet, or was closed). `changed` lists the fields that differ. Order and paging are ignored.
6. **Typed.** `TypedSelect` has `as_of`, `strict`, `history()` (`Versioned<E>`) and `changed_between()` (`Change<E>`), built with `FromRow`.

## Consequences

- One SQL query per history, with a window over the union of boundaries. A history of one instance uses the temporal primary key index (0.06 ms on 20k vessels, with the key bound as a bigint).
- A history over many instances reads their whole interval tables, so it should be limited by a filter on the key or by paging.
- `changed_between` runs two to four queries.
- Because boundaries come only from the fields that are read, reading fewer fields gives fewer, longer states.
