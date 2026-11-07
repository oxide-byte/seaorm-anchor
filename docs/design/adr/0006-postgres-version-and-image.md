# ADR 0006: Postgres minimum version and example image

- Status: accepted
- Date: 2026-11-07
- Scope reference: §7.2, §11

## Context

Docker Hub on 2026-11-07: `postgres:19rc1` exists, there is no plain `19` or `19-alpine` tag yet, and `postgres:18` currently resolves to 18.6. Both `postgres:18.6` and `postgres:19rc1` pulled and passed the temporal PK and FK, exclusion and `uuidv7()` probes (ADR 0001, 0004). The scope doc proposes `postgres:19rc1`.

## Options

1. **Target 19rc1.** Newest features, but a release candidate is not a stable base for tests and the first example.
2. **Minimum 18, examples and CI pinned to `postgres:18.6`.** Everything the design needs is already in 18.
3. **Minimum 17**, using exclusion constraints only. Loses temporal PK and FK and `uuidv7()`.

## Decision (recommended)

Option 2. Minimum supported Postgres is 18. `examples/docker-compose.yml` and CI use `postgres:18.6`. CI also runs a non-blocking job on `postgres:19rc1`, and moves to the final 19 tag once it exists.

## Consequences

- Supersedes the `19rc1` default in scope §7.2. Update the scope doc if accepted.
- Users on 17 or earlier are unsupported.
- The exact tag is bumped deliberately, not by floating on `18`.
