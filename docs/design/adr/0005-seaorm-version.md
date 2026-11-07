# ADR 0005: SeaORM version target

- Status: accepted
- Date: 2026-11-07
- Scope reference: §10, §11 item 5

## Context

Checked on crates.io on 2026-11-07:

- `sea-orm` 2.0.4 (2026-09-27, 2.0.0 final released 2026-07-19), MSRV 1.94.0.
- `sea-query` 1.0.2, `sea-orm-migration` 2.0.4.
- `sea-query` has `Value::Range` and a `postgres-range` feature, and `sea-query-sqlx` binds `Value::Range` for Postgres. `sea-orm` 2.0.4 has no feature that forwards `postgres-range`, so the feature must be enabled on `sea-query` directly.
- Not yet read: the 2.x API for `Select`, `ActiveModel`, entity loaders and `ModelEx`. That is Step 3 work.

## Options

1. **SeaORM 1.x.** Older and widely deployed, but superseded by a stable 2.0 series that is already at 2.0.4.
2. **SeaORM 2.x.** Current stable line, new entity format and relation types.

## Decision (recommended)

Target `sea-orm` 2.0.x and `sea-orm-migration` 2.0.x. Pin with `~2.0` in `[workspace.dependencies]` and keep all SeaORM use inside `seaorm-anchor-orm`, `seaorm-anchor-migration` and the macro output. Support for 1.x is not planned.

## Consequences

- MSRV is at least 1.94, which the pinned toolchain (1.99.1) satisfies.
- Range support is unproven. Step 3 must show that range binding works through the stack, or record the raw-SQL workaround.
- Upstream changes within 2.x are tracked in Appendix B risk "SeaORM version churn".
