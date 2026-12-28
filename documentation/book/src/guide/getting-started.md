# Getting started

The complete example is `examples/maritime`: a model, its migrations, historical data and every scenario of this
guide. This page walks through it. seaorm-anchor is experimental and not published, so depend on it by path or git.
Run the commands below from the workspace root. You need Rust 1.99.1 (the repository's pinned toolchain), Docker, and
[`just`](https://github.com/casey/just). The supported `postgres` service uses PostgreSQL 18.6; `postgres-rs` is a
separate alternative test service. PostgreSQL 18 or later is the supported target.

## 1. A database

The example uses PostgreSQL with the `btree_gist` extension (the migration creates it). Start the supported PostgreSQL
service from the workspace root:

```bash
just db-up
PGPORT=55432 just db-up  # override the PostgreSQL host port
```

For the optional pgrust alternative, run its separate Compose project:

```bash
just pgrust-up
PGPORT_RS=55433 just pgrust-up  # override the pgrust host port independently
```

PostgreSQL is available on host port `5432` by default, and pgrust on `5433`. Each service has a separate data volume;
`just db-down` and `just pgrust-down` stop only their respective service and preserve its data. The example commands
below connect to PostgreSQL by setting `DATABASE_URL` in your shell:

```bash
export DATABASE_URL="postgres://anchor:anchor@localhost:${PGPORT:-5432}/maritime"
```

To run a direct `cargo` command against pgrust, set `DATABASE_URL` to
`postgres://anchor:anchor@localhost:${PGPORT_RS:-5433}/maritime` instead. `PGPORT_RS` alone does not change the
connection string used by direct `cargo run` commands. The root `just test-integration` recipe constructs
`DATABASE_URL` using `PGPORT`; to run it against pgrust, use `PGPORT=5433 just test-integration` (or set `PGPORT` to
the pgrust host port you chose with `PGPORT_RS`).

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
cargo run -p maritime -- migrate  # creates the schema and records the model version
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

## Clean up

Stop and remove the database containers and their networks when you are done:

```bash
just db-down
just pgrust-down  # only if you started the alternative service
```

These commands keep their respective named data volumes, so data remains available when the services are started
again. `just pgrust-reset` explicitly deletes and recreates only the pgrust volume.
