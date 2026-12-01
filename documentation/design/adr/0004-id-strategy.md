# ADR 0004: Surrogate key strategy

- Status: accepted
- Date: 2026-11-07
- Scope reference: §5, §11 item 4

## Context

Every anchor row needs a surrogate key that attribute and tie tables reference. Verified: `postgres:18` and `postgres:19rc1` both provide a native `uuidv7()`.

## Options

1. **`bigint generated always as identity`.** Compact (8 bytes), index-friendly and sortable. It leaks row counts, is awkward to generate before insert, and is not safe to merge across systems.
2. **UUIDv7.** Time-ordered, so index locality is close to a sequence. 16 bytes per key, repeated in every attribute and tie row. Keys can be created client-side, which helps cross-system loading.
3. **Configurable per model.** The key type flows through ties and every generated table, so it multiplies the test matrix.

## Decision (recommended)

Option 1 for v0.1. The key type is kept behind one abstraction in the metamodel and the physical plan, so UUIDv7 can be added as an opt-in model setting later without redesign. Knot keys are `smallint`.

## Consequences

- Logical `id` fields are `i64`.
- Cross-system loading must map natural keys, which the book notes.
- Narrow keys keep the many small attribute tables small.
