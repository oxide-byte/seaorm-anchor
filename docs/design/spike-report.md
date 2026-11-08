# Spike report (Step 3)

Date: 2026-11-08 · Code: `examples/spike/` (throwaway, not published) · Database: `postgres:18.6` in Docker (OrbStack, Apple silicon).

Scope: anchor `Vessel`, historized `name`, static `year_built`, knotted historized `vessel_type`, anchor `Harbour`, historized tie `HomePort`. Hand-written SQL, SeaORM 2.0.4 entities, a logical `Vessel`, read and write prototypes.

## Verdict

**Go, with three design changes.** The 6NF + `tstzrange` + temporal-primary-key design holds up: overlap is rejected by the database, historization is a small, testable algorithm, concurrent writers cannot corrupt history, and logical reads need no physical names. The risks that materialised are in the tooling around it, not in the model.

| Change | Why |
|---|---|
| **Reads go through a query rewriter**, not the latest view. The view stays as the SQL-facing surface. | Joining only the attribute tables a query needs is 3x to 13x faster than the view (below). |
| **Range values never cross the Rust boundary as ranges.** Carry `tstzrange` as text with `select_as`/`save_as`, or build it in SQL with `tstzrange($1,$2)`. | `sea-query-sqlx` 0.9.1 cannot bind `Value::Range` (below). This corrects ADR 0005. |
| **Generated SQL is schema-qualified and typed.** | Unqualified function bodies fail, and an `int4` literal silently disables the temporal index (below). |

## What was built

- `sql/schema.sql`: knot, two anchors, historized attributes and tie, static attribute, latest view `lvs_vessel`, point-in-time function `pvs_vessel(ts)`. Naming follows scope §5.1. `sql/seed_large.sql` builds 100k vessels, about 250k name rows, 150k type rows and 150k home-port rows. `sql/plans.sql` holds the `EXPLAIN ANALYZE` queries.
- `physical/`: SeaORM entities, including a table with a range column and a read-only entity over the view.
- `logical.rs`: `Vessel`, `VesselType` (knot as enum), `find_via_view` (strategy a) and `build_rewritten` / `find_rewritten` (strategy b, joins only needed attributes).
- `write.rs`: `rename`, `retype`, `rehome`, `create_vessel`, one generic historization routine with an optional per-anchor lock.
- Tests: `tests/history.rs` (10) and `tests/app.rs` (2), plus a join-budget unit test that needs no database.

## Findings

### 1. Read strategy: rewrite beats the view

Steady state, 1 client, `pgbench -T 3`, 100k vessels, warm cache. Average latency per query.

| Query (logical) | View | Rewrite or alternative |
|---|---|---|
| name = X, select id + name | 0.094 ms | 0.030 ms (3x) |
| year_built = 1950, select ids only | 7.27 ms | 0.57 ms (13x) |
| name = X, all columns | 0.192 ms | n/a |
| find by id, all columns | 0.092 ms | n/a |
| first 50 by id, all columns | 0.383 ms | n/a |
| year range + order by name limit 20, all columns | 4.80 ms | not measured |
| point-in-time by id, all columns | 0.100 ms | n/a |
| point-in-time, filter by name | 8.19 ms | not measured |
| count over the view | 37 ms (`EXPLAIN`) | n/a |

Why the view loses: Postgres removes an unused left join only when it can prove the inner side unique. It does that for the primary-key join (`year_built`, the knot) but **not** for the open-row joins, even with a partial unique index `where upper_inf(valid_during)`. A view over N attributes therefore pays for every historized attribute and tie, whether the query reads them or not.

An alternative view built from scalar subqueries per attribute does the opposite. Unused columns vanish (id-only projection: 0.014 ms against 0.061 ms), but a filter on a subquery column evaluates it per vessel (name filter: 270 ms, year filter: 42 ms). It is useful only for pure projections.

**Recommendation:** the ORM read path rewrites logical queries and joins only the tables the selection, filters and ordering need. The prototype keeps the join count at 0 for id-only, 1 for name-only and 3 for name plus a knotted type (test `rewrite_stays_within_join_budget`). The view stays for SQL clients, and as a fallback.

Open point for Checkpoint 8: the point-in-time filter on `name` takes 8 ms because the existing value index is partial (`where upper_inf`). Historical value lookups need a non-partial index, or accepting the scan. Not designed yet.

### 2. Range types and the Rust stack

- `sea-query` 1.0.2 has `Value::Range` behind its `postgres-range` feature. **Enabling it breaks the build:** `sea-query-sqlx` 0.9.1 has the `Value::Range` binding commented out, so its `match` is non-exhaustive. `sea-orm` 2.0.4 does not forward the feature either. Ranges therefore cannot be bound as values today.
- **Workaround that works:** map the column as `String` with `column_type = "custom(\"tstzrange\")", select_as = "text", save_as = "tstzrange"`. A normal SeaORM `ActiveModel::insert` and `Entity::find` then round-trip it, and the overlap violation (SQLSTATE `23P01`, constraint `pk_vs_nam_vessel_name`) surfaces as an ordinary `DbErr`.
- The write planner avoids the problem by building ranges in SQL: `tstzrange($2, $4)` with a nullable timestamp for the open end.
- Upstream is a cheap contribution (uncomment the arm and add the feature), which is worth doing if text mapping proves awkward.

### 3. Pitfalls in generated SQL

- **`int4` literal against a `bigint` temporal key.** `where vs_id = 4999` cannot use the `WITHOUT OVERLAPS` index (btree_gist has no cross-type operators). The same query became a sequential scan (22.7 ms, 249999 rows filtered). With `4999::bigint` it is an index scan (0.1 ms). Application code binds `i64` through sqlx, so it is safe, but generated SQL and tests must always type their literals.
- **Function bodies and `search_path`.** `pvs_vessel` first failed to inline with `relation "vs_vessel" does not exist` for a caller whose `search_path` differs. Bodies must be schema-qualified. Adding `SET search_path` to the function would prevent inlining, so qualification is the only option.
- **"Latest" means the open row** (`upper_inf`), as scope §6 says. A row dated in the future counts as latest. Decide at Step 8 whether "latest" should instead mean "valid now".
- Partial unique index `... where upper_inf(valid_during)` is cheap and gives a second guarantee (exactly one open row), and the open-row lookups use it. Keep it.

### 4. Write path and historization rules

One routine serves attributes, knotted attributes and ties. Rules implemented and tested (`tests/history.rs`):

| Case | Behaviour | Test |
|---|---|---|
| `from` after the open row's start | open row is closed at `from`, new open row inserted | `rename_closes_open_row_and_opens_new_one` |
| `from` inside an earlier interval | that interval is closed at `from`, the new row ends where the next row starts | `backdated_write_between_intervals_ends_where_next_starts` |
| `from` before the first interval | the new row ends where the first row starts | `backdated_write_before_first_interval` |
| `from` equals an interval's start | that interval is replaced | `write_at_interval_start_replaces_that_interval` |
| value equals the one valid at `from` | no write | `identical_value_is_a_noop` |
| direct overlapping insert, or a second open row | rejected by the database | `database_rejects_overlapping_rows` |
| failure midway through `create_vessel` | whole transaction rolled back | `failed_create_rolls_back_everything` |
| historized tie | same rules, one home port at a time | `historized_tie_follows_the_same_rules` |

Not decided, to settle at Step 10: backdating a value equal to its *neighbour* leaves two adjacent equal rows (no coalescing), and a write after a closed interval leaves a gap. Delete semantics were not explored.

### 5. Concurrency

12 writers rename the same vessel at distinct valid times, each in its own transaction, repeated three times:

| Mode | Result |
|---|---|
| `SELECT ... FOR UPDATE` on the anchor row | 12 of 12 succeed every run, 1 open row, 0 gaps |
| no lock | 4 to 8 of 12 succeed, the rest fail with the exclusion or open-row unique violation, 1 open row, 0 gaps |

The constraint is a sound backstop: even with no lock, history is never corrupted, only transactions are lost. The lock makes writers serialise instead of failing. **Recommendation:** lock the anchor row by default, and let constraint violations surface as a retryable error for callers that opt out.

### 6. Transparency

`tests/app.rs` uses only `spike::logical` and `spike::write` and names no table, column, view or attribute table. Knot values appear as an enum, missing rows as `None`, and the home port as a plain `Option<i64>`.

Leaks and gaps found, to raise at later checkpoints:

- `Field` lists in `find_rewritten` expose which attributes get loaded. That is partial selection, and Step 9 should derive it from the `select` rather than ask for it.
- The write API takes a `lock: bool`. It should become a policy, not a parameter.
- `rehome` takes a harbour id, and there is no navigation (`vessel.home_port()`). That is Step 11.
- `as_of`, `history` and `changed_between` are not prototyped here (Steps 8 and 13).
- The static attribute and its "reject change" rule were only read, not exercised on the write side.

## Verification

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`: clean.
- `just test-integration` against the real database (default parallelism): 11 database tests pass, repeated 5 times in a row, plus the join-budget test that needs no database. One test (`failed_create_rolls_back_everything`) was flaky at first because it counted all vessels while other tests inserted in parallel. It now checks the specific vessel it created.

## Limits

Single machine, Docker on Apple silicon, one client, warm cache, 100k vessels. Numbers show relative cost, not absolute capacity. No concurrent read load, no `Option<knot>` ordering cases, no `p…`/`d…` difference function, no bitemporal columns.
