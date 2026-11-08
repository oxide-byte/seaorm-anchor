# ADR 0013: Ties at runtime

- Status: accepted
- Date: 2026-11-08
- Scope reference: §3.1 item 3, §3.2 g, §5.1

## Context

Step 11 makes relationships ordinary navigation. The metamodel already has roles, identifiers and `navigates` names, and Step 10 wrote to-one ties as fields. Open questions: what a link means when it replaces another, how n-ary ties are written, what unlinking a static tie means, and what `as_of` means before the temporal API (Step 13) exists.

## Decision

1. **Two handles.** A `Tie` (by descriptor or snake_case) links, unlinks and lists links for any arity, with roles given by name. A `Navigation` (by the `navigates` name on an entity) covers binary ties between two anchors: `find_related`, `link`, `unlink`, and eager loading. Role names are the explicit role name or the snake_case descriptor of the target.
2. **Identifier roles decide identity.** A tie row is identified by its identifier roles, and the other roles are its value. Linking a vessel to a new harbour therefore replaces the vessel's home port from the start instant on, while a harbour can have many vessels. A tie whose roles are all identifiers has no value, and linking and unlinking are plain.
3. **To-one or to-many.** A navigation is to-one when the entity's role is the tie's only identifier. It is the same data as the entity field `{navigation}_id` of Step 9.
4. **Historized ties follow the attribute rules** (ADR 0012): the same interval planner, merging, backdating and no-op on equal values. Static ties are written once: the same link again is a no-op, a different partner for the same identifier or any unlink is `StaticTie`.
5. **Unlink** ends the link at the start instant. If nothing is linked then, nothing happens. If the identifier is linked to different partners, that is `NotLinked`. All roles must be given, so an unlink states exactly what it removes.
6. **Locking.** A link locks the first identifier anchor, so writers of one tie row take turns. A foreign key failure is reported as `ReferenceNotFound` naming the tie and role.
7. **Related queries are queries.** `find_related(id)` is a `Select` over the partner entity restricted by a subquery on the tie, so filters, ordering, paging, field selection and counts compose, and only the partner's selected fields are joined. Navigation to a knot is a field, not an entity.
8. **Eager loading is two queries.** `with_related` runs the main query and then one query for all partners of all returned instances (a join on the tie), however many instances there are. The test counts statements.
9. **Time before Step 13.** `linked_at(ts)` makes the *tie* read as of `ts`: which partners were linked then. The partners' own fields are current. Step 13's `as_of` will apply to the whole query and supersede this for entities. `Tie::find().history()` lists every interval.

## Consequences

- Application code can read "where was this vessel based in 1975" and "which vessels were based here" without a tie table, but the partner it returns shows today's attributes.
- Many-to-many ties need all roles as identifiers (the model already requires at least one).
- A to-many link replaces nothing: linking a second child to a parent adds a row, because the child is the identifier.
- N-ary ties have no navigation, only `Tie` handles.
