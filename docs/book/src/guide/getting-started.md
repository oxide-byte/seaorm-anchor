# Getting started

The complete example is `examples/maritime`: a model, its migrations, historical data and every scenario of this
guide. This page walks through it. seaorm-anchor is experimental and not published, so depend on it by path or git.

## 1. A database

Postgres 18 or later, with the `btree_gist` extension (the migration creates it). The repository ships one:

```bash
just db-up           # postgres:18.6 from examples/docker-compose.yml
PGPORT=55432 just db-up   # if port 5432 is taken
```

## 2. The model

Describe knots, anchors and ties with the derive macros ([Defining a model](modeling.md)). The example's model is
`examples/maritime/src/model.rs`:

```rust,ignore
{{#include ../../../../examples/maritime/src/model.rs:2:47}}
```

## 3. Migrations

A list of model versions becomes `sea-orm-migration` migrations ([Migrations](migrations.md)):

```rust,ignore
{{#include ../../../../examples/maritime/src/migrator.rs:3:23}}
```

```bash
cargo run -p maritime -- migrate     # creates the schema and records the model version
```

## 4. Write history

Writes go through the logical entity and take the date the fact became true ([Writing](writes.md)):

```rust,ignore
let id = catalog.insert_entity(&kestrel).valid_from(date(1958, 6, 14)).exec(&db).await?;
catalog.update_entity(id, &renamed).valid_from(date(1974, 3, 1)).exec(&db).await?;
```

```bash
cargo run -p maritime -- seed
```

## 5. Read, filter, and travel in time

```rust,ignore
let old: Vec<Vessel> = catalog.find::<Vessel>().filter(vessel::Column::YearBuilt.lt(1980i16)).all(&db).await?;
let in_1975 = catalog.find_by_id::<Vessel>(id).as_of(date(1975, 1, 1)).one(&db).await?;
let story = catalog.find_by_id::<Vessel>(id).history().all(&db).await?;
```

```bash
cargo run -p maritime        # every scenario, printed
```

The output of the last command:

```text
== time travel
in 1975: Silver Dawn Trawler 48.2 m
1958-06-14 .. 1974-03-01  Kestrel      Trawler 48.2 m
1974-03-01 .. 1981-09-20  Silver Dawn  Trawler 48.2 m
1981-09-20 .. open        Silver Dawn  PurseSeiner 54.0 m
```

## Next

[Reading and filtering](queries.md), [Writing and history](writes.md), [Time travel](temporal-queries.md),
[Ties](ties.md), and [the command line tool](../reference/cli.md).
