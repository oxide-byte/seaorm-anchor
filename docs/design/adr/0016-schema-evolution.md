# ADR 0016: Schema evolution and migrations

- Status: accepted
- Date: 2026-12-01
- Scope reference: §3 goal 6, §5.1 rules 8 and 9, §11 evolution questions

## Context

Anchor Modeling evolves by adding, never by altering. Step 14 turns a difference between two model versions into `sea-orm-migration` migrations and has to decide what is automatic, what needs an explicit force, and what is never done.

## Decision

1. **Versions and records.** A model has a `version` that must increase. Every migration inserts a row into `<schema>.anchor_model_history` (version, fingerprint, the model as JSON, the naming strategy id and the fingerprint of every generated name). The next migration, `verify`, and `evolve_from_database` read it, so the deployed state is known, not assumed.
2. **Classes of change.** Each difference is one of:
   - *Additive*, automatic: a new knot, knot value, anchor, attribute or tie. New objects are new tables, and no existing table is altered.
   - *Derived*, automatic: a changed `required` flag or navigation name. Only the generated views and functions of the affected anchors are replaced (drop, then create), which touches no data.
   - *Forced*, only with an explicit `Force`: removing a knot, anchor, attribute, tie or knot value (`allow_drops`, `allow_knot_value_edits`), editing a knot label (`allow_knot_value_edits`), and turning a static attribute or tie into a historized one or back (`allow_historization_changes`). Static to historized keeps the data, with each value starting when it was loaded. Historized to static keeps only the current value.
   - *Rejected*, never: renaming (a descriptor changed), changing an attribute's type, and changing the roles, their order or identifiers of a tie.
3. **Names are identity.** A renamed attribute is a removal plus a different object. The report says so and, when it can see a twin with the same type, says it looks like a rename. The advice is to keep the old object, or add a new one next to it and remove the old one with a force.
4. **A naming change is breaking and has no force.** A different strategy id, or the same id producing a different table name for an object that stayed, is `NamingChanged`. Renaming every table and column is not offered. Deploy a new schema and move the data.
5. **Ordering.** A migration drops changed views and functions first, then removed tables (ties, attributes, anchors, knots), creates new tables (knots, anchors with attributes, ties) with their seed rows and indexes, rewrites historization, edits knot values, creates the views and functions again, and records the version.
6. **Rollback.** Additive and derived steps have an inverse (drop what was added, restore the old views, delete the added values). Steps that destroy data have none, so a migration that contains one fails its `down` with a message naming the step. Rolling back an added knot value fails while data uses it, which is correct.
7. **Integration.** `AnchorMigration` implements `MigrationTrait`, and `migrations(strategy, versions)` returns the list for a `MigratorTrait`. Problems in the list (a rejected change, a missing force) are errors when the list is built, not when it runs. Postgres runs each migration in a transaction.
8. **Evolving equals deploying.** Applying versions 1, 2, 3 in turn, or 1 and 3, produces exactly the schema of deploying version 3 afresh: same columns, constraints, indexes, views and functions. A test compares them.

## Consequences

- A model that drops something must say so with a force, and that force is visible in the migration list.
- The generated views are replaced while the data stays, so queries that select from them must tolerate a short change of columns during a migration (it runs in one transaction).
- Historization changes rewrite a table and lock it for the duration.
- The model history table name is reserved.
