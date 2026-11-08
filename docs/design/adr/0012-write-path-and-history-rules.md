# ADR 0012: Write path, history rules and deletion

- Status: proposed
- Date: 2026-11-08
- Scope reference: §3.1 items 5, 7 and 9, §6 write semantics, spike report §4 and §5

## Context

Step 10 writes through the logical entity. The spike fixed the basic interval rules and the locking strategy, and left open adjacent equal rows, gaps, static fields and deletion. The decisions on backdating and deletion are hard to change after release.

## Decision

**Interval rules** (`history::plan_set`, pure and property-tested):

1. A value holds from its start until the next change. Writing `v` at `t` ends the interval that covers `t` at `t` (or replaces it if it starts at `t`). The new interval ends where the next existing one starts, or stays open. If a gap lies between, the new value fills it.
2. Writing the value that already holds at `t` changes nothing.
3. Neighbouring intervals with equal values are merged, so history records no change that is not one.
4. Clearing a field at `t` ends the covering interval at `t` and leaves a gap until the next interval. Clearing where nothing holds changes nothing.
5. Statements run in the order delete, shrink, grow, insert, so the temporal primary key holds after each one.

**Fields.**

6. *Static* fields are written once. Giving one its first value is fine, repeating the same value is a no-op, and changing or clearing it is `StaticChange`.
7. *Required* fields must be present on insert (`MissingRequired`, listing them all) and cannot be cleared (`ClearRequired`).
8. The key is generated and cannot be set.
9. A to-one tie field (`home_port_id`) is written like a historized attribute. Many-to-many and n-ary ties are Step 11.

**Semantics of a write.**

10. Every write is one transaction, or a savepoint inside the caller's. Validation happens before any statement.
11. Each write locks the anchor row (`for update`), so writers to one instance run one after another and all succeed. The temporal primary key stays as the backstop, and a violation that still occurs is a retryable `Conflict`. There is no `lock` parameter.
12. `valid_from` defaults to now and is truncated to microseconds, the precision of `timestamptz`. It may be in the past, in a gap, or before the first interval.
13. Only fields whose value changes are written. The report lists `written` and `unchanged` fields.

**Deletion has two operations, and no operation called `delete`.**

14. `close(id).valid_from(t)` ends the instance's history: every historized field is cleared from `t`. The instance, static fields and everything before `t` stay, so point-in-time queries still see the past. Later writes can reopen fields.
15. `purge(id)` physically removes the anchor row, its attribute rows and every tie row that refers to it, including ties of other instances. It cannot be undone and exists for erasure obligations.

## Consequences

- A closed instance still appears in `find()` with `None` for its historized fields, because the model has no "exists" marker. An instance with nothing recorded looks the same. A future existence marker or a filter on "has any current value" would separate them.
- Purging an anchor also removes the to-one history of other instances that pointed at it (a purged harbour empties its vessels' home port history).
- Every historized write reads the whole history of that one field of that one instance. Histories are small, and this keeps the rules in one pure, tested function.
- Merging equal neighbours changes `changed_between` and difference results versus a log of every assertion. It matches what Anchor Modeling calls the state, not the event stream.
