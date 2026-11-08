# Naming conventions

Every physical name comes from a `NamingStrategy` in `seaorm-anchor-model`. The rules are in the
[project scope, section 5.1](../project/scope.md), and the decision record is
[ADR 0007](../../../design/adr/0007-naming-and-metadata.md). This page covers how the code applies them.

## Presets

| Object | `AnchorNaming` (default) | `ReadableNaming` |
|---|---|---|
| Anchor | `vs_vessel` | `vessel` |
| Attribute | `vs_nam_vessel_name` | `vessel_name` |
| Knotted attribute | `vs_typ_vessel_vessel_type` | `vessel_vessel_type` |
| Knot | `vty_vessel_type` | `vessel_type` |
| Binary tie | `vs_is_home_port_of_hb` | `vessel_is_home_port_of_harbour` |
| N-ary tie | `ac_pr_ch_was_cast` | `actor_production_character_was_cast` |
| Key column | `vs_id` | `vessel_id` |
| Latest view, point-in-time, difference | `lvs_vessel`, `pvs_vessel`, `dvs_vessel` | `vessel_latest`, `vessel_at`, `vessel_diff` |

The knotted attribute follows the attribute pattern `{am}_{atm}_{anchor}_{attr}` literally, so an
attribute called `vessel_type` on `Vessel` gives `vs_typ_vessel_vessel_type`. Name the attribute
`type` to get `vs_typ_vessel_type`.

Constraint names (`pk_`, `fk_`, `ex_`, `ix_`), the `value` and `valid_during` columns and the
`metadata_batch`, `metadata_source`, `metadata_loaded_at` set are the same in both presets.

## Length limit

Postgres cuts identifiers at 63 bytes. `shorten` keeps names of up to 63 bytes as they are. A longer
name is cut to 54 bytes and gets `_` plus the first 8 hex characters of the SHA-256 of the full name.
Constraint names are built from the already shortened table name, then shortened again.

## Collisions

`Namer::new(&model, strategy)` names every object and returns an error listing each pair that would
share a name. Tables, views and the constraints that create indexes share one namespace. Functions have
their own. Foreign key names are scoped to their table. Two roles of one tie must also get different
columns.

## Recording the strategy

`Namer::fingerprint()` hashes the strategy id, the schema and every generated name. Store it next to
`AnchorModel::fingerprint()`. If it differs while the model fingerprint is the same, the naming changed
and physical objects would be renamed, which is a breaking change.

To print every name for the maritime model: `cargo run -p seaorm-anchor-model --example names`.
