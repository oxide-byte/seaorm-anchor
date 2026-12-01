# Architecture Decision Records

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-valid-time-representation.md) | Valid time as `tstzrange` with `WITHOUT OVERLAPS` | accepted |
| [0002](0002-model-definition.md) | Builder-based metamodel core, derive macros as sugar | accepted |
| [0003](0003-codegen-strategy.md) | Derive macros for logical types, SQL from metamodel | accepted |
| [0004](0004-id-strategy.md) | `bigint identity` keys, UUIDv7 later | accepted |
| [0005](0005-seaorm-version.md) | SeaORM 2.0.x | accepted |
| [0006](0006-postgres-version-and-image.md) | Postgres 18 minimum, `postgres:18.6` image | accepted |
| [0007](0007-naming-and-metadata.md) | `Anchor` naming default, fixed `metadata_` set | accepted |
| [0008](0008-strict-as-of-mode.md) | Lenient as-of by default, strict opt-in | accepted |
| [0009](0009-physical-schema-rules.md) | Constraints, indexes and quoting of the physical schema | accepted |
| [0010](0010-read-surface.md) | Latest, point-in-time and difference read surface | accepted |
| [0011](0011-runtime-read-path.md) | Query rewriting, logical rows and read semantics | accepted |
| [0012](0012-write-path-and-history-rules.md) | Write path, interval rules and deletion | accepted |
| [0013](0013-ties-at-runtime.md) | Link semantics, navigation and eager loading | accepted |
| [0014](0014-derive-macro-syntax.md) | Syntax and generated code of the derive macros | accepted |
| [0015](0015-temporal-queries.md) | as_of, strict, history and changed_between | accepted |
| [0016](0016-schema-evolution.md) | Add-only evolution, forced changes and migrations | accepted |
| [0017](0017-command-line-tool.md) | JSON snapshots, commands and exit codes of the CLI | accepted |
| [0018](0018-bitemporal-transaction-time.md) | Transaction time: out of 0.1, design options | proposed |

Status values: `proposed`, `accepted`, `superseded`.
