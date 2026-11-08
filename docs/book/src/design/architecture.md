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
    P --> R[Runtime layer, planned]
```

## Crates

| Crate | Status | Role |
|---|---|---|
| `seaorm-anchor-model` | working | Metamodel, builders, validation, fingerprint, naming strategies |
| `seaorm-anchor-postgres` | working | Physical plan and DDL for Postgres 18 or later |
| `seaorm-anchor-testing` | working, not published | One isolated schema per test, for real-database tests |
| `seaorm-anchor-orm` | skeleton | Runtime reads and writes over SeaORM |
| `seaorm-anchor-macros` | skeleton | Derive macros that build the model |
| `seaorm-anchor-migration` | skeleton | `sea-orm-migration` integration |
| `seaorm-anchor` | skeleton | Facade and prelude |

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
