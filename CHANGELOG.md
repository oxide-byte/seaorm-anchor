# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/), and the
project follows the policy in `docs/book/src/project/stability.md`: experimental before 1.0, and breaking changes
can happen in any `0.x` release.

## [Unreleased] - 0.1.0

First release candidate. Nothing is published yet.

### Added

- **Metamodel** (`seaorm-anchor-model`): anchors, attributes (static or historized), knots and ties, builders,
  validation that reports every problem, a stable fingerprint, JSON snapshots, naming strategies (`anchor`,
  `readable`) with 63-byte shortening and collision and name checks.
- **Postgres DDL** (`seaorm-anchor-postgres`): a physical plan and SQL for tables, knots with seed rows, temporal
  primary keys (`WITHOUT OVERLAPS`), indexes, and a latest view, point-in-time and difference function per anchor.
- **Runtime** (`seaorm-anchor-orm`): logical reads (filters, ordering, paging, partial selection, counts, knot
  enums), writes with per-field history (backdating, merging, clearing, `close`, `purge`), ties as navigation
  (`link`, `unlink`, `find_related`, eager loading), temporal queries (`as_of`, `strict`, `history`,
  `changed_between`), and typed access for derived structs.
- **Derive macros** (`seaorm-anchor-macros`): `Knot`, `Anchor` and `Tie`, with compile-time diagnostics.
- **Migrations** (`seaorm-anchor-migration`): add-only evolution between model versions as `sea-orm-migration`
  migrations, forced destructive changes, rollback, and a model history table with `verify`.
- **Command line** (`seaorm-anchor-cli`): `generate`, `diff`, `check`, `example` on JSON model snapshots.
- **Facade** (`seaorm-anchor`): re-exports and a prelude.
- The `examples/maritime` example, the mdBook documentation, and 18 decision records.

### Known limits

- Valid time only. Transaction time is out of 0.1 (ADR 0018).
- Ordering a whole table by a historized field and counting by a field are slower than on a flat table
  (see the performance page).
- Ranges cannot be bound through `sea-query-sqlx` 0.9.1, so physical entities carry ranges as text.
- Postgres 18 or later.
