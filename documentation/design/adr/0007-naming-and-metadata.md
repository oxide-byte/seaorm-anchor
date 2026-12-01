# ADR 0007: Naming default and metadata columns

- Status: accepted
- Date: 2026-11-07
- Scope reference: §5.1, §11 items 8 and 9

## Context

§5.1 proposes the mnemonic-based `Anchor` strategy as default, a `Readable` preset, an n-ary tie pattern, and a `metadata_` column prefix. Item 9 asks whether the metadata column set is fixed or user-defined.

## Options

1. **Default `Anchor`** (`vs_nam_vessel_name`) or default `Readable` (`vessel_name`).
2. **N-ary ties:** `{am1}_{am2}_..._{tie}` (roles in declared order), or `{tie}` plus role suffixes.
3. **Metadata:** fixed set, or user-defined per model.

## Decision (recommended)

1. `Anchor` is the default, as in §5.1. Names group per entity and are stable under add-only evolution. `Readable` stays an option.
2. Keep the n-ary pattern from §5.1 (`ac_pr_ch_was_cast`).
3. Fixed set for v0.1, all with the `metadata_` prefix: `metadata_batch bigint`, `metadata_source text`, `metadata_loaded_at timestamptz default now()`. Columns are nullable except `metadata_loaded_at`. User-defined metadata is deferred, since it changes every generated table.

## Consequences

- Mnemonics are required in the model. Descriptors default from Rust names.
- The metadata set cannot be customised in v0.1, which keeps DDL snapshots small.
- Step 5 prints every generated name for review before it is locked.
