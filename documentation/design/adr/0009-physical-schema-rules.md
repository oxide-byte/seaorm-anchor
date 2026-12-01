# ADR 0009: Physical schema rules

- Status: accepted
- Date: 2026-11-08
- Scope reference: §5, §6, §7

## Context

Step 6 turns the model into DDL. ADRs 0001, 0004 and 0007 fix valid time, keys, naming and metadata. This record covers what they leave open: constraints and indexes, quoting, and which types are indexed.

## Decision

1. **History constraints.** A historized table has `PRIMARY KEY (key, valid_during WITHOUT OVERLAPS)`, a check `not isempty(valid_during) and not lower_inf(valid_during)` (`ck_{table}_valid`), and a partial unique index `ux_{table}_open` on the key where `upper_inf(valid_during)`, so a key has at most one open row. The `ex_` exclusion constraint of §5.1 is not generated, because the temporal primary key replaces it (ADR 0001).
2. **Ties.** The primary key is the identifier roles, in declared order, plus `valid_during WITHOUT OVERLAPS` when historized. Every other role column gets a B-tree index, partial on open rows when historized.
3. **Attribute values.** A B-tree index on `value` for scalar types, partial on open rows when historized. Not for `jsonb`, `bytea` or custom types (no operator class, or rows too large for a B-tree). A knotted attribute indexes its knot key instead.
4. **No extra GiST index.** The temporal primary key already builds the GiST index that serves range predicates.
5. **Knots** have a primary key, `unique (value)` named `ux_{table}_value`, no metadata columns, and are seeded with plain `insert`.
6. **Quoting.** Names are emitted unquoted, and double-quoted only if they are Postgres reserved words (possible with `ReadableNaming`, for example a table `user`).
7. **Custom types** are copied into DDL, so they may only contain letters, digits, spaces and `_(),.[]"`.
8. Every object is schema-qualified, so the DDL does not depend on `search_path`.

## Consequences

- One open row per key is enforced by the database, which the write path (Step 10) relies on.
- Index choices are locked into snapshots at Checkpoint 6 and change only through a new ADR.
- Large text values in a B-tree can hit the index row size limit (about 2.7 kB). Wide text attributes may need an opt-out, which is future work.
