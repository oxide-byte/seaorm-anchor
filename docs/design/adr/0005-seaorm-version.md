# ADR 0005: SeaORM version target

- Status: accepted
- Date: 2026-11-07
- Scope reference: §10, §11 item 5

## Context

Checked on crates.io on 2026-11-07:

- `sea-orm` 2.0.4 (2026-09-27, 2.0.0 final released 2026-07-19), MSRV 1.94.0.
- `sea-query` 1.0.2, `sea-orm-migration` 2.0.4.
- `sea-query` has `Value::Range` behind its `postgres-range` feature, but `sea-query-sqlx` 0.9.1 has the Postgres binding commented out. Enabling the feature breaks the build with a non-exhaustive `match`. `sea-orm` 2.0.4 does not forward the feature either. (An earlier draft of this ADR said the binding existed. The Step 3 spike showed it does not.)
- The spike used `DeriveEntityModel`, `ActiveModel::insert`, `FromQueryResult`, raw `Statement` and `sea_query` select building against 2.0.4. Entity loaders and `ModelEx` were not exercised.

## Options

1. **SeaORM 1.x.** Older and widely deployed, but superseded by a stable 2.0 series that is already at 2.0.4.
2. **SeaORM 2.x.** Current stable line, new entity format and relation types.

## Decision (recommended)

Target `sea-orm` 2.0.x and `sea-orm-migration` 2.0.x. Pin with `~2.0` in `[workspace.dependencies]` and keep all SeaORM use inside `seaorm-anchor-orm`, `seaorm-anchor-migration` and the macro output. Support for 1.x is not planned.

## Consequences

- MSRV is at least 1.94, which the pinned toolchain (1.99.1) satisfies.
- Range values cannot be bound as typed values. The spike proved a workaround: map `tstzrange` as text with `select_as = "text"` and `save_as = "tstzrange"`, and build ranges in SQL for writes. See `docs/design/spike-report.md`.
- Upstream changes within 2.x are tracked in Appendix B risk "SeaORM version churn".
