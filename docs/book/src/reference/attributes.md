# Attribute and role options

The derive macros take the options below ([ADR 0014](../design/adr/0014-derive-macro-syntax.md)). The builder API
has the same options as methods.

## `#[derive(Knot)]` on an enum

| Option | Where | Meaning |
|---|---|---|
| `mnemonic = "VTY"` | `#[knot(...)]` | Required. 2 to 5 ASCII letters or digits, starting with a letter. Part of the table name |
| `descriptor = "VesselType"` | `#[knot(...)]` | Default: the type name |
| `label = "Purse seiner"` | variant | The stored text. Default: the variant name in sentence case |

Ids are 1, 2, 3 in declaration order, so add new variants at the end.

## `#[derive(Anchor)]` on a struct

| Option | Where | Meaning |
|---|---|---|
| `mnemonic = "VS"` | `#[anchor(...)]` | Required |
| `descriptor = "Vessel"` | `#[anchor(...)]` | Default: the type name |
| `id: AnchorId` | field | The key. Required, never an attribute |

Per field, `#[attr(...)]`:

| Option | Meaning |
|---|---|
| `mnemonic = "NAM"` | Required. Unique within the anchor |
| `historized` or `static` | Exactly one. Historized keeps every value with its interval, static is written once |
| `knot = VesselType` | The field holds a knot value. The Rust type is the knot enum |
| `datatype = "..."` | The database type, when the Rust type does not decide it |
| `descriptor = "..."` | The logical field name. Default: the field name |

`Option<T>` fields are optional attributes. Any other type is required: it must be given on insert and cannot be
cleared.

### Rust types and database types

| Rust | Postgres | `datatype` |
|---|---|---|
| `String` | `text` | `text` |
| `bool` | `boolean` | `bool` |
| `i16`, `i32`, `i64` | `smallint`, `integer`, `bigint` | `smallint`, `int`, `bigint` |
| `Decimal` | `numeric` | `decimal`, `decimal(p,s)` |
| `f32`, `f64` | `real`, `double precision` | `float`, `double` |
| `NaiveDate` | `date` | `date` |
| `DateTime<Utc>` | `timestamptz` | `timestamp` |
| `Uuid` | `uuid` | `uuid` |
| `serde_json::Value` | `jsonb` | `json` |
| `Vec<u8>` | `bytea` | `bytes` |
| any, as `String` | the named type, read as text | `custom(point)` |

## `#[derive(Tie)]` on a struct

| Option | Where | Meaning |
|---|---|---|
| `descriptor = "isHomePortOf"` | `#[tie(...)]` | Default: the type name |
| `historized` | `#[tie(...)]` | The tie keeps history. Default: static |
| `anchor = Vessel` or `knot = Kind` | `#[role(...)]` | What plays the role. Exactly one |
| `identifier` | `#[role(...)]` | Part of what makes a link unique. At least one, and an anchor |
| `navigates = "home_port"` | `#[role(...)]` | A navigation on the role's anchor to the other partners |
| `name = "parent"` | `#[role(...)]` | Needed when the same anchor plays two roles |

A tie needs at least two roles. Role order is part of the table name.

## Columns

`vessel::Column` is generated for each anchor, with a variant per field in `PascalCase` plus `Id`. A column has
`eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `between`, `is_in`, `is_null`, `is_not_null` and `like`.
