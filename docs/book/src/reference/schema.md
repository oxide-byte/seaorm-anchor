# Generated schema

`seaorm_anchor_postgres::plan(&model, AnchorNaming)` returns a `Plan`: tables with columns,
constraints and indexes as data. `Plan::to_sql()` renders it as one script, and `Plan::statements()`
as separate statements. The rules are in [ADR 0009](../design/adr/0009-physical-schema-rules.md).

The output depends only on the model, not on declaration order. Knots and anchors are ordered by
mnemonic, attributes by mnemonic within their anchor, and ties by table name. Every object is
schema-qualified.

## What each construct becomes

| Construct | Table | Key | Extra |
|---|---|---|---|
| Knot | `vty_vessel_type` | `vty_id smallint` | `unique (value)`, seeded rows, no metadata |
| Anchor | `vs_vessel` | `vs_id bigint generated always as identity` | metadata columns |
| Static attribute | `vs_blt_vessel_year_built` | `primary key (vs_id)` | index on `value` |
| Historized attribute | `vs_nam_vessel_name` | `primary key (vs_id, valid_during without overlaps)` | `valid_during tstzrange`, check, one open row, partial index on `value` |
| Knotted attribute | `vs_typ_vessel_vessel_type` | as above | `vty_id smallint` instead of `value` |
| Tie | `vs_is_home_port_of_hb` | identifier roles (plus `valid_during` when historized) | foreign key and index per role |

Historized tables need the `btree_gist` extension, which the script creates when it is needed.

## Type mapping

| Model type | Postgres |
|---|---|
| `Text` | `text` |
| `Bool` | `boolean` |
| `SmallInt`, `Int`, `BigInt` | `smallint`, `integer`, `bigint` |
| `Decimal` | `numeric`, `numeric(p)`, `numeric(p,s)` |
| `Float`, `Double` | `real`, `double precision` |
| `Date`, `Timestamp` | `date`, `timestamptz` |
| `Uuid` | `uuid` |
| `Json` | `jsonb` |
| `Bytes` | `bytea` |
| `Custom(t)` | `t`, verbatim |

Anchor keys are `bigint`, knot keys `smallint`, valid time `tstzrange`.

## Indexes

Scalar attribute values get a B-tree index, partial on open rows when the attribute is historized.
`jsonb`, `bytea` and custom types are not indexed. Ties get an index on every role column that the
primary key does not lead with. Range predicates use the GiST index behind the temporal primary key.
