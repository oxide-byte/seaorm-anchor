# ADR 0018: Transaction time (bitemporal)

- Status: proposed
- Date: 2026-12-01
- Scope reference: §6 (transaction time, phase 3), plan Step 16 item 7

## Context

The model has one time axis, **valid time**: when a fact is true in the world. **Transaction time** is when the database held the fact, so that a query can ask what the database said on a past date, even for facts that were later corrected. Scope §6 lists it as optional and later. This record proposes a design so that the decision for 0.1 can be made.

## Options

1. **Out of 0.1.** Valid time only. Corrections overwrite. A later version adds transaction time.
2. **`recorded_during tstzrange` on every historized table**, written by the runtime. Rows are never updated or deleted, only closed in transaction time, so each correction becomes a close plus an insert, and the primary key becomes `(key, valid_during WITHOUT OVERLAPS)` per transaction-time slice (two periods).
3. **System-versioned tables with triggers**: a history table per historized table filled by `before update/delete` triggers. Works for clients that bypass the runtime, and costs a second table and trigger per table.

## What each needs

- Option 2 changes the interval rules (ADR 0012): every write becomes "close the visible row in transaction time, insert the new fact", and merging of equal neighbours needs a rule about which transaction-time slice it applies to. Postgres has no built-in two-period key, so uniqueness per slice needs an exclusion constraint on `(key, valid_during, recorded_during)`. Every read gains a transaction-time predicate (`recorded_during @> now()` by default), and `as_of` gains a second argument. Migrations (ADR 0016) would need a column and a key change on every historized table, which is a forced change today.
- Option 3 keeps the model and the runtime as they are, adds `{table}_history` tables and triggers, and exposes a read API over them. It is additive, and it is the closest to adding it later without touching what exists.

## Recommendation

**Out of 0.1** (option 1). The valid-time model is complete and consistent without it, and the API reserves room for it: `as_of` is the valid-time instant, and a transaction-time instant would be a separate modifier (`.recorded_at(t)`), not a change of what `as_of` means.

If transaction time is wanted later, prefer option 3 for the first version, because it is additive and works for writers that bypass the runtime, and revisit option 2 for a bitemporal primary key when the interval rules can be redesigned.

## Consequences of "out"

- A correction replaces the earlier value. Who changed what and when is only in the `metadata_*` columns (`metadata_loaded_at`, and a batch and source if the caller sets them).
- Applications that need an audit trail keep their own, or use Postgres logical decoding, until transaction time exists.
