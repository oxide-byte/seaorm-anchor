# ADR 0010: Read surface of an anchor

- Status: accepted
- Date: 2026-11-08
- Scope reference: §5.1 rule 4, §6, spike report open item on "latest"

## Context

Step 8 generates, per anchor, a latest view, a point-in-time function and a difference function. The spike left open what "latest" means, and the scope does not define the columns of the difference function or which ties appear.

## Decision

1. **Latest is the open row** (`upper_inf(valid_during)`). A row that starts in the future and is still open counts as latest. "Valid now" is `p…(now())`. The open row is what the partial unique index serves, and the write path closes and opens rows at that boundary.
2. **Point in time `p…(ts)`** selects the row whose range contains `ts`. Ranges are half-open, so the new value applies at the instant of the change. It never rejects a time: an instant with no row gives `NULL` (lenient as-of, ADR 0008).
3. **Columns.** The key, then one column per attribute named by its snake_case descriptor (a knotted attribute shows the knot's text value, never its key), ordered by attribute mnemonic. Static attributes show their value in every state, since they have no valid time.
4. **Ties.** A tie adds a column `{navigation}_id` only if it is binary and the anchor's role is the tie's only identifier (a to-one navigation, like a vessel's home port). To-many navigations, n-ary ties and ties without a navigation name add no column and are read through the tie table.
5. **All anchors appear**, with `NULL` for anything not recorded. The views do not filter anchors by existence at a time.
6. **Difference `d…(t1, t2)`** returns one row per anchor with at least one column that differs between `p…(t1)` and `p…(t2)`: the key, then `{column}_before` and `{column}_after` for every column. Comparison is `is distinct from`, so `NULL` to a value is a change. Custom types without an equality operator (such as `point`) are compared by their text form. An anchor with no columns has a difference function that never returns rows.
7. Function bodies are schema-qualified and use positional parameters (`$1`, `$2`), so they do not depend on `search_path` or clash with column names.

## Consequences

- Plans measured on 100k vessels (Checkpoint 8): lookups by key take 0.02 to 0.06 ms and a lookup by latest name uses the value index. A point-in-time filter on a value scans the history table (7 ms), because no index covers a value at an arbitrary time. A difference over all anchors reads both states in full (54 ms for 50 rows out of 100k).
- A view joins every attribute whether or not the query reads it. The runtime layer rewrites queries to join only what is needed (spike report), and keeps the view for SQL clients.
- Adding an attribute adds a column to the view and functions, which changes their signature. Evolution (Step 14) must replace them.
