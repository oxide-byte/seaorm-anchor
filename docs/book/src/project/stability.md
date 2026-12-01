# Stability and releases

seaorm-anchor is **experimental** (version 0.1, not published). Breaking changes are expected until a stable release.
This page says what that means.

## Versioning

- **Before 1.0**: a minor version (`0.x`) may break the API, the generated schema, the naming rules and the snapshot
  format. A patch version (`0.x.y`) fixes bugs and adds, and does not break.
- **From 1.0**: semantic versioning. The API is what the crates document. Enums that can grow and structs that are
  only read are marked `#[non_exhaustive]`, so adding a variant or a field is not a breaking change. Match errors and
  model types with a wildcard arm.
- The crates are released together at one version, and depend on each other with exact versions.

## What counts as compatibility

Names are identity ([Naming conventions](../reference/naming.md)), so these are part of the compatibility surface and
change only with a major version, plus a migration note:

1. **Physical names**: the `anchor` naming strategy and the `readable` preset. A change to what they produce would
   rename every table, which migrations refuse to do.
2. **The generated schema**: constraints, indexes, views and functions, so that an application that queries them
   keeps working.
3. **The interval rules** for writes ([ADR 0012](../design/adr/0012-write-path-and-history-rules.md)).
4. **The model snapshot format** (JSON) and the model history table, so that old databases and files keep reading.

## Minimum supported Rust version

**1.94**, set as `rust-version` and checked on every release candidate (`cargo +1.94 check --workspace --all-targets`).
It follows SeaORM 2.0 ([ADR 0005](../design/adr/0005-seaorm-version.md)). Raising it is a minor version before 1.0 and
a minor version after, and is listed in the changelog. The repository itself builds with the pinned toolchain in
`rust-toolchain.toml`.

## Postgres

Postgres 18 or later ([ADR 0006](../design/adr/0006-postgres-version-and-image.md)). Postgres 19 release candidates run
in CI as a non-blocking job.

## Before a release

The checklist is in the roadmap. Nothing is published without an explicit decision. The changelog is
`CHANGELOG.md`, the license is MIT (`LICENSE`).
