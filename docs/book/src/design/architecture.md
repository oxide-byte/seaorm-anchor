# Architecture

The model is the single source of truth. Everything else is generated from it
([ADR 0003](adr/0003-codegen-strategy.md)).

```mermaid
flowchart LR
    B[Builder or derive macros] --> M[AnchorModel]
    M -->|validate| M
    M --> N[NamingStrategy]
    N --> P[Plan]
    P --> S[SQL script]
    P --> R[Runtime reads and writes]
```

## Crates

| Crate | Status | Role |
|---|---|---|
| `seaorm-anchor-model` | working | Metamodel, builders, validation, fingerprint, naming strategies |
| `seaorm-anchor-postgres` | working | Physical plan and DDL for Postgres 18 or later |
| `seaorm-anchor-testing` | working, not published | One isolated schema per test, for real-database tests |
| `seaorm-anchor-orm` | reads and writes working | Runtime reads, writes and history rules over SeaORM |
| `seaorm-anchor-macros` | working | `Knot`, `Anchor` and `Tie` derives that describe the model |
| `seaorm-anchor-migration` | working | Model diff, evolution plan, `sea-orm-migration` integration |
| `seaorm-anchor-cli` | working | `generate`, `diff` and `check` on JSON model snapshots |
| `seaorm-anchor` | working | Facade, prelude and re-exports |

## From model to SQL

1. **Build and validate.** `AnchorModel::builder` collects anchors, knots and ties and reports every
   problem at once. A valid model has a stable fingerprint (SHA-256) over its structure.
2. **Name.** `Namer` applies a `NamingStrategy` (`AnchorNaming` or `ReadableNaming`), shortens names
   over 63 bytes, and rejects collisions. See [Naming conventions](../reference/naming.md).
3. **Plan.** `seaorm_anchor_postgres::plan` returns a `Plan`: tables, columns, constraints and indexes
   as data, in a stable order that does not depend on declaration order.
4. **Render.** `Plan::to_sql` or `Plan::statements`. See [Generated schema](../reference/schema.md).

The plan is data so later steps (migrations, diffs) can compare plans instead of parsing SQL.

## Testing

- Unit and snapshot tests (`just test`) cover the model, naming and the generated SQL (`insta`).
- Integration tests (`just test-integration`, needs `just db-up`) apply the SQL to Postgres and check
  that the constraints reject bad history. Each test gets its own schema, so they run in parallel, and
  a leftover schema from a crashed run is removed by `just db-reset`.

## Reading

`Catalog` holds the model and its plan. A query names logical fields, and the runtime builds SQL that joins only
the attribute tables those fields need, instead of querying the latest view. See
[Reading and filtering](../guide/queries.md).

## Writing

Writes validate against the model, lock the instance's anchor row, and apply the interval rules in
`history::plan_set`, a pure function that returns the table operations. Because it is pure, property tests
check the rules against thousands of write sequences, and a database test checks that the real tables end
up as the rules predict. See [Writing and history](../guide/writes.md).

## Ties

A `Tie` handle links and lists any tie by role name. A `Navigation` (the `navigates` option of a role) turns a
binary tie into `find_related`, `link`, `unlink` and eager loading. A related query is an ordinary `Select` over
the partner entity restricted by a subquery on the tie. See [Ties and relations](../guide/ties.md).

## Time travel

`as_of` swaps "the open row" for "the row containing the instant" in every join of a query. `history` joins a
subquery of all interval boundaries of the fields read, and each stretch between two boundaries is a state.
`changed_between` compares the states at two instants. See [Time travel](../guide/temporal-queries.md).

## Derive macros

The derives are sugar over the builder: they implement `KnotDef`, `AnchorDef` and `TieDef`, which return the
same builders. A test requires the macro form of the maritime model to have the same fingerprint, canonical form
and DDL as the builder form. They also generate `FromRow`, a column module and `LogicalEntity` for typed reads
and writes. See [Defining a model](../guide/modeling.md).

## Evolution

`diff` compares two model versions and classifies each change (additive, derived, forced, rejected). `evolve`
turns them into steps built from the two physical plans: drop the changed views, drop removed tables, create new
ones, rewrite historization, edit knot values, recreate the views, record the version. `AnchorMigration` runs the
steps inside a `sea-orm-migration` `Migrator`. See [Migrations](../guide/migrations.md).
