export DATABASE_URL := "postgres://anchor:anchor@localhost:" + env("PGPORT", "5432") + "/maritime"

default:
    @just --list

build:
    cargo build --workspace

# Unit and snapshot tests
test:
    cargo test --workspace

# Needs the examples database (just db-up)
test-integration:
    cargo test --workspace -- --ignored

lint:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

db-up:
    just --justfile examples/justfile --working-directory examples db-up

db-down:
    just --justfile examples/justfile --working-directory examples db-down

db-reset:
    just --justfile examples/justfile --working-directory examples db-reset

pgrust-up:
    just --justfile examples/justfile --working-directory examples pgrust-up

pgrust-down:
    just --justfile examples/justfile --working-directory examples pgrust-down

pgrust-reset:
    just --justfile examples/justfile --working-directory examples pgrust-reset

docs-build:
    mdbook build documentation/book

docs-serve:
    mdbook serve documentation/book --open

docs-test:
    mdbook test documentation/book

# Everything CI runs
check: lint test docs-build docs-test
