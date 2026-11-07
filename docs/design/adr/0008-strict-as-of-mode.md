# ADR 0008: Strict as-of mode for historized entities

- Status: accepted
- Date: 2026-11-07
- Scope reference: §3.2 f (not specified there), plan Step 13

## Context

`as_of(t)` can ask for an instant before an entity or attribute has any history. The scope does not say what that returns. In a 6NF model an attribute row can be absent either because the value is unknown or because it did not exist yet, and a logical `Option` cannot tell them apart.

## Options

1. **Lenient only.** Missing history gives `None` for that field. The entity is returned if its anchor row exists.
2. **Strict only.** An error if `t` precedes the first valid time of the entity.
3. **Lenient by default, strict opt-in** per query (`.as_of(t).strict()`), and optionally per model.

## Decision (recommended)

Option 3. Lenient is the default so reads stay simple and match `Option` semantics. Strict returns an error naming the logical field and instant. The anchor row carries no valid time, so "before the entity existed" is defined by the earliest valid-from among its historized attributes. Exact semantics are finalised in Step 13.

## Consequences

- Steps 8 and 13 need tests for before-first-record and after-close in both modes.
- The model carries no extra column, so this is a query-layer decision only.
