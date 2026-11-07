# ADR 0002: Model definition

- Status: accepted
- Date: 2026-11-07
- Scope reference: §3.2 a, §10, §11 item 2

## Context

Users must describe anchors, attributes, knots and ties. The scope's primary sample uses derive macros. The risks table warns that macro complexity is high.

## Options

1. **Derive macros only.** Best developer experience, but all logic lives in proc-macro code, which is hard to test and debug.
2. **Builder DSL in plain Rust.** Easy to test and to use from build scripts, migrations and the CLI. More verbose.
3. **External file (TOML, YAML, Anchor XML) plus codegen.** Tool-friendly and could import existing Anchor models, but adds a second source of truth and a build step.

## Decision (recommended)

The backend-agnostic metamodel (`seaorm-anchor-model`) with a builder API is the core and the single source of truth (Step 4). Derive macros are sugar that emit builder calls (Step 12), and a test requires both to produce identical fingerprints. An external file format is out of scope for v0.1 and can be added later as another front end to the same metamodel.

## Consequences

- Macros stay thin, so macro logic cannot drift from the builder.
- Migrations, the CLI and tests use the builder without macros.
- Users who want macros wait until Step 12.
