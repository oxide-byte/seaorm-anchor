# ADR 0001: Valid-time representation

- Status: accepted
- Date: 2026-11-07
- Scope reference: §6, §11 item 1

## Context

Historized attributes and ties need a valid-time interval per row. Classic Anchor stores only `valid_from` and derives the end with `lead()`. Postgres offers `tstzrange`.

Verified on `postgres:18` (18.6) and `postgres:19rc1`:

- `PRIMARY KEY (id, valid_during WITHOUT OVERLAPS)` works and rejects overlapping rows. It needs `btree_gist` for a `bigint` key column.
- `FOREIGN KEY (a_id, PERIOD valid_during) REFERENCES h (id, PERIOD valid_during)` works.
- `EXCLUDE USING gist (id WITH =, valid_during WITH &&)` works on both, and is the only option before 18.

## Options

1. **`valid_during tstzrange`** with a temporal primary key (`WITHOUT OVERLAPS`). The database enforces no overlap, and `upper_inf()`, `@>` and `&&` express the query surface directly.
2. **`valid_from timestamptz` only.** It matches classic Anchor and needs no range support in the client. Overlap is impossible by construction, but gaps cannot be expressed, the end needs a window function, and every view is more complex.
3. **Both.** More code and more tests for little gain in v0.1.

## Decision (recommended)

Option 1: `valid_during tstzrange NOT NULL`, half-open `[from, to)`, with `PRIMARY KEY (anchor_id, valid_during WITHOUT OVERLAPS)`. `ex_{table}_valid` from §5.1 becomes the fallback for Postgres 17 and earlier, which this project does not target (ADR 0006).

## Consequences

- Needs `btree_gist` and Postgres 18 or later.
- Ranges cannot be bound as typed values through `sea-query-sqlx` 0.9.1 (see ADR 0005). Range columns are carried as text with `select_as` and `save_as`, and ranges are built in SQL. Confirmed by the Step 3 spike.
- Generated SQL must type its key literals (`::bigint`): an `int4` literal cannot use the `WITHOUT OVERLAPS` index.
- The divergence from classic `valid_from`-only is documented in the book.
