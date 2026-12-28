# seaorm-anchor

<p align="center">
  <img src="documentation/images/seaorm-anchor.svg" alt="seaorm-anchor logo" width="200">
</p>

[Anchor Modeling](https://en.wikipedia.org/wiki/Anchor_modeling) and sixth normal form (6NF) for [SeaORM](https://www.sea-ql.org/SeaORM/), on PostgreSQL.

You describe a domain as anchors, attributes, knots and ties. The framework generates the 6NF schema with built-in history, and you work with ordinary logical entities. A `Vessel` reads and writes like a plain SeaORM entity, while storage is split into one small table per attribute, each with its own valid-time history. Application code never needs to name an attribute or tie table.

> **Status: experimental, pre-alpha.** This project is not production ready. APIs, generated schemas and naming rules can change without notice, and breaking changes should be expected until a stable release. Do not use it for data you cannot regenerate. Nothing is published yet.
>
> The open release decision includes whether transaction time belongs in v0.1. Ordering by a historized field and counting by a field are known slower paths, accepted for the current proof of concept; see the [performance notes](documentation/book/src/reference/performance.md).

## Implemented capabilities

- A validated metamodel, plain-Rust builder, and derive macros for anchors, knots and ties.
- PostgreSQL 6NF DDL, temporal constraints, naming strategies, and latest, point-in-time and difference read surfaces.
- A logical SeaORM runtime for filtered and ordered reads, partial selection, historized writes, backdating, close and purge, and tie navigation (including eager loading).
- Temporal queries: `as_of`, strict `as_of`, `history` and `changed_between`.
- Add-only schema evolution through `sea-orm-migration`, with explicit handling for forced changes.
- A CLI with `generate`, `diff`, `check` and `example` commands for JSON model snapshots.
- A complete maritime example, benchmarks, security review, and a finished mdBook covering concepts, the user guide, reference and design.

## Design decisions

Valid time is a `tstzrange` with `PRIMARY KEY (…, valid_during WITHOUT OVERLAPS)`. Keys are `bigint` identity. The target is SeaORM 2.0.x and Postgres 18 or later. The full records are in [`documentation`](documentation/design/adr/README.md).

## Workspace

| Crate | Purpose |
|---|---|
| `seaorm-anchor` | Facade, prelude and re-exports |
| `seaorm-anchor-model` | Backend-agnostic metamodel and validation |
| `seaorm-anchor-postgres` | Physical planning and DDL for Postgres |
| `seaorm-anchor-orm` | Runtime layer over SeaORM |
| `seaorm-anchor-macros` | Derive macros |
| `seaorm-anchor-migration` | `sea-orm-migration` integration |
| `seaorm-anchor-cli` | Command line: generate, diff, check, example |
| `seaorm-anchor-testing` | Schema-isolated integration test support |

All crates have working code.

## Development

Requirements: Rust 1.99.1 (pinned; the workspace MSRV is 1.94), Docker, [`just`](https://github.com/casey/just), and `mdbook` with `mdbook-mermaid`.

The Rust 1.99.1 pin is used for local development and the main CI job; a separate CI job checks the Rust 1.94.0 MSRV.

```bash
just lint           # fmt and clippy
just test           # workspace tests
just db-up          # PostgreSQL 18.6 on 5432
just pgrust-up      # optional pgrust alternative on 5433
just test-integration   # run from the project root after starting Postgres
just db-down        # stop PostgreSQL; keeps its data volume
just pgrust-down    # stop pgrust; keeps its data volume
PGPORT=55432 just db-up
PGPORT_RS=55433 just pgrust-up
PGPORT=55432 just test-integration  # from the project root
just docs-build && just docs-test
just docs-serve
```

The standard PostgreSQL service is defined in `examples/docker-compose.yml`; the optional pgrust alternative is isolated in `examples/docker-compose.pgrust.yml` and runs in its own Compose project. They use host ports `5432` (`PGPORT`) and `5433` (`PGPORT_RS`) and separate data volumes. `just pgrust-reset` deletes and recreates only pgrust's data volume; do not use it if you need to preserve that database. The book source is in [`documentation/book`](documentation/book/); `docs/` contains the rendered site. If `cargo` fails while installing the pinned toolchain (a half-installed `1.99.1`), run `rustup toolchain uninstall 1.99.1` and build again. `rust-toolchain.toml` uses the minimal profile, so no docs component is installed.

The root `just test-integration` recipe constructs `DATABASE_URL` using `PGPORT`; use `PGPORT=5433 just test-integration` (or the chosen pgrust host port) to test against pgrust. Direct `cargo` commands read `DATABASE_URL`: use `postgres://anchor:anchor@localhost:${PGPORT:-5432}/maritime` for PostgreSQL, or `postgres://anchor:anchor@localhost:${PGPORT_RS:-5433}/maritime` for pgrust.

## Documentation

The complete book source lives in [`documentation/book`](documentation/book/). The canonical decision records are in [`documentation/design/adr`](documentation/design/adr/); the book links to those records.

The implementation tracker is [`scope.local/implementation_plan.md`](scope.local/implementation_plan.md); other files in `scope.local/` remain local drafts and are ignored by Git.

## License

MIT, see [LICENSE](LICENSE).
