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

## Read surface

Every anchor gets a view and two functions ([ADR 0010](../design/adr/0010-read-surface.md)):

| Object | Example | Returns |
|---|---|---|
| Latest view | `lvs_vessel` | One row per vessel from the open rows |
| Point in time | `pvs_vessel(ts)` | The same columns as of `ts` (ranges are `[from, to)`) |
| Difference | `dvs_vessel(t1, t2)` | Vessels that changed, with `{column}_before` and `{column}_after` |

Columns are the key, then each attribute by its snake_case descriptor (knotted attributes show the knot
value), then to-one tie navigations as `{navigation}_id` (`home_port_id`). Anything not recorded is `NULL`,
and every anchor appears. The functions are `stable` SQL functions with schema-qualified bodies.

```sql
select name, vessel_type, home_port_id from maritime.lvs_vessel where vs_id = 1;
select * from maritime.pvs_vessel('1975-06-01') where vs_id = 1;
select vs_id, name_before, name_after from maritime.dvs_vessel('1970-01-01', '1980-01-01');
```

The views join every attribute table. The runtime layer rewrites queries to join only the tables it
needs, so the view is meant for SQL clients and as a fallback.
