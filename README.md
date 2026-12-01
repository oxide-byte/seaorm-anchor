# seaorm-anchor

<p align="center">
  <img src="documentation/images/seaorm-anchor.svg" alt="seaorm-anchor logo" width="200">
</p>

[Anchor Modeling](https://en.wikipedia.org/wiki/Anchor_modeling) and sixth normal form (6NF) for [SeaORM](https://www.sea-ql.org/SeaORM/), on PostgreSQL.

You describe a domain as anchors, attributes, knots and ties. The framework generates the 6NF schema with built-in history, and you work with ordinary logical entities. A `Vessel` reads and writes like a plain SeaORM entity, while storage is split into one small table per attribute, each with its own valid-time history. Application code never needs to name an attribute or tie table.

> **Status: experimental, pre-alpha.** This project is not production ready. APIs, generated schemas and naming rules can change without notice, and breaking changes should be expected until a stable release. Do not use it for data you cannot regenerate. Nothing is published yet.
>
> The open release decisions include whether transaction time belongs in v0.1. Known slower query paths are ordering by a historized field and counting by a field; see the [performance notes](documentation/book/src/reference/performance.md).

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

```bash
just lint           # fmt and clippy
just test           # workspace tests
docker compose up -d --wait postgres  # from examples/; Postgres 18.6
just test-integration   # run from the project root after starting Postgres
just db-down
PGPORT=55432 docker compose up -d --wait postgres  # from examples/, if 5432 is in use
PGPORT=55432 just test-integration  # from the project root
mdbook build documentation/book && mdbook test documentation/book
mdbook serve documentation/book --open
```

Start only the `postgres` Compose service: `postgres-rs` maps the same host port. The book source is in [`documentation/book`](documentation/book/); `docs/` contains the rendered site. If `cargo` fails while installing the pinned toolchain (a half-installed `1.99.1`), run `rustup toolchain uninstall 1.99.1` and build again. `rust-toolchain.toml` uses the minimal profile, so no docs component is installed.

The connection string is `postgres://anchor:anchor@localhost:${PGPORT:-5432}/maritime`.

## Documentation

The complete book source lives in [`documentation/book`](documentation/book/), with decision records in [`documentation/book/src/design/adr`](documentation/book/src/design/adr/).

## License

MIT, see [LICENSE](LICENSE).
