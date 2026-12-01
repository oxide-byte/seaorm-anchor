# Query API

A reference of the runtime API in `seaorm-anchor-orm` (re-exported as `seaorm_anchor::orm`). The guides explain
how it fits together.

## Catalog and entities

| | |
|---|---|
| `Catalog::new(model, naming)` | Plan a model for use. Build it once |
| `catalog.entity("Vessel")` | An `Entity`, by descriptor, snake_case or mnemonic |
| `catalog.tie("isHomePortOf")` | A `Tie`, by descriptor or snake_case |
| `catalog.find::<T>()`, `find_by_id::<T>(id)` | A typed query for a derived struct |
| `catalog.insert_entity(&t)`, `update_entity(id, &t)` | A typed write |
| `entity.find()`, `find_by_id(id)` | An untyped `Select` |
| `entity.insert()`, `update(id)`, `close(id)`, `purge(id)` | Writes |
| `entity.navigation("home_port")`, `navigations()` | Navigations through binary ties |

## Select

| Method | |
|---|---|
| `select([..])` | Only these fields |
| `filter(Filter)` | Combine with `and` |
| `order_by_asc(f)`, `order_by_desc(f)`, `limit(n)`, `offset(n)` | Order and page. Results always end in `id` |
| `as_of(t)`, `strict()` | The state at `t`. `strict` fails before the first record |
| `all(db)`, `one(db)`, `count(db)` | Run |
| `all_as::<T>(db)`, `one_as::<T>(db)` | Run for exactly the fields of a `FromRow` type |
| `history()`, `changed_between(t1, t2)` | States over time, and what changed |
| `with_related(&nav)` | Load partners in one more query |
| `join_count()`, `sql()` | Inspect |

## Filter

`eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `between`, `is_in`, `is_null`, `is_not_null`, `like`, combined with `and`, `or`,
`negate`. The key is the field `id`. A knot field is compared with its label. Comparisons follow SQL, so a missing
value matches neither `eq` nor `ne`.

## Rows and values

`Row::id()`, `Row::get(field)`, `Row::value::<T>(field)` (`None` for a missing value), `Row::knot::<E>(field)`.
`Value` is `Null`, `Bool`, `SmallInt`, `Int`, `BigInt`, `Decimal`, `Float`, `Double`, `Text`, `Date`, `Timestamp`,
`Uuid`, `Json` or `Bytes`. Knot values and custom types are read as `Text`.

## Writes

| | |
|---|---|
| `Insert::set(f, v)`, `valid_from(t)`, `exec(db)` | Returns the new key |
| `Update::set(f, v)`, `clear(f)`, `valid_from(t)`, `exec(db)` | Returns a `WriteReport` of written and unchanged fields |
| `Close::valid_from(t)`, `exec(db)` | End the history from `t` |
| `Purge::exec(db)` | Physically remove an instance and its history |

## Ties

| | |
|---|---|
| `tie.link()`, `unlink()` | `.role(name, value)`, `.valid_from(t)`, `.exec(db)` |
| `tie.find()` | `.role(..)`, `.linked_at(t)`, `.history()`, `.all(db)` |
| `nav.find_related(id)` | A `Select` over the partner entity |
| `nav.link(id, partner)`, `nav.unlink(id, partner)` | Link builders |

## Errors

`ReadError`, `WriteError` and `CatalogError` name entities and fields, never tables. They are
`#[non_exhaustive]`, so match with a wildcard arm.
