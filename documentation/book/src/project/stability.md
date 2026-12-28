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

**1.94.0**, set as `rust-version` and checked by a separate CI job (`cargo +1.94.0 check --workspace --all-targets`).
The local toolchain and main CI job use Rust **1.99.1**, pinned in `rust-toolchain.toml`. The MSRV follows SeaORM 2.0
([ADR 0005](../design/adr/0005-seaorm-version.md)); raising it is recorded in the changelog.

## Continuous integration

CI runs formatting, Clippy, workspace tests and the mdBook build and tests. The main validation uses PostgreSQL 18.6;
PostgreSQL 19 release-candidate checks run ignored tests as a non-blocking job.

## Postgres

Postgres 18 or later ([ADR 0006](../design/adr/0006-postgres-version-and-image.md)). Postgres 19 release candidates run
in CI as a non-blocking job.

## Before a release

The checkpoint is still under review: publication has not been approved, and whether transaction time belongs in v0.1
is undecided. See the [roadmap](roadmap.md). The changelog is `CHANGELOG.md`, and the declared license is MIT
(`LICENSE`).
