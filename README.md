# seaorm-anchor

<p align="center">
  <img src="docs/images/seaorm-anchor.png" alt="seaorm-anchor logo" width="200">
</p>

[Anchor Modeling](https://www.anchormodeling.com) and sixth normal form (6NF) for [SeaORM](https://www.sea-ql.org/SeaORM/), on PostgreSQL.

You describe a domain as anchors, attributes, knots and ties. The framework generates the 6NF schema with built-in history, and you work with ordinary logical entities. A `Vessel` reads and writes like a plain SeaORM entity, while storage is split into one small table per attribute, each with its own valid-time history. Application code never needs to name an attribute or tie table.

> **Status: experimental, pre-alpha.** This project is not production ready. APIs, generated schemas and naming rules can change without notice, and breaking changes should be expected until a stable release. Do not use it for data you cannot regenerate. Nothing is published yet.
>
> Implemented so far: the metamodel with validation, naming strategies, Postgres DDL with latest, point-in-time and difference views, and a runtime for reads (filters, ordering, partial selection) and writes (historization, backdating, close and purge), plus ties as navigation (link, unlink, eager loading). Derive macros, time travel and migrations are not implemented yet.

## Planned features

- A declarative model, built with a plain-Rust builder and derive macros on top.
- Postgres DDL generation: tables, knots, ties, temporal constraints, indexes, and latest, point-in-time and difference views.
- A logical entity API for reads, filters, inserts, updates and ties, with the write planner handling historization.
- Temporal queries: `as_of`, `history`, `changed_between`.
- Add-only schema evolution as `sea-orm-migration` migrations.
- Generated physical tables stay usable as ordinary SeaORM entities.

## Design decisions

Valid time is a `tstzrange` with `PRIMARY KEY (…, valid_during WITHOUT OVERLAPS)`. Keys are `bigint` identity. The target is SeaORM 2.0.x and Postgres 18 or later. The full records are in [`docs/design/adr/`](docs/design/adr/README.md).

## Workspace

| Crate | Purpose |
|---|---|
| `seaorm-anchor` | Facade, prelude and re-exports |
| `seaorm-anchor-model` | Backend-agnostic metamodel and validation |
| `seaorm-anchor-postgres` | Physical planning and DDL for Postgres |
| `seaorm-anchor-orm` | Runtime layer over SeaORM |
| `seaorm-anchor-macros` | Derive macros |
| `seaorm-anchor-migration` | `sea-orm-migration` integration |

`seaorm-anchor-model`, `seaorm-anchor-postgres` and `seaorm-anchor-orm` have working code. The other crates are still empty skeletons.

## Development

Requirements: Rust 1.99.1 (pinned in `rust-toolchain.toml`), Docker, [`just`](https://github.com/casey/just), and `mdbook` with `mdbook-mermaid`.

```bash
just check          # fmt, clippy, tests, book build and test
just db-up          # Postgres 18.6 via examples/docker-compose.yml
just test-integration   # tests against the real database (needs db-up)
just db-down
PGPORT=55432 just db-up   # if port 5432 is already in use
just docs-serve     # live-reloading book
```

If `cargo` fails while installing the pinned toolchain (a half-installed `1.99.1`), run `rustup toolchain uninstall 1.99.1` and build again. `rust-toolchain.toml` uses the minimal profile, so no docs component is installed.

The connection string is `postgres://anchor:anchor@localhost:${PGPORT:-5432}/maritime`.

## Documentation

The book lives in [`docs/book/`](docs/book/). Most chapters are stubs for now. The project scope is at `docs/book/src/project/scope.md`.

## License

MIT, see [LICENSE](LICENSE).
