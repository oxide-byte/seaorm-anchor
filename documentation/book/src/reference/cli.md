# Command line

`seaorm-anchor` (crate `seaorm-anchor-cli`) works on model snapshots, so it needs no access to your code. The
design is in [ADR 0017](../design/adr/0017-command-line-tool.md).

Write a snapshot from Rust, for example in a test, and commit it next to your migrations:

```rust,ignore
std::fs::write("model/maritime.v2.json", model.to_json())?;
```

## Commands

```text
seaorm-anchor example [--revision 1|2|3]
seaorm-anchor generate MODEL [--naming anchor|readable] [-o FILE]
seaorm-anchor diff OLD NEW [--allow-drops] [--allow-historization-changes] [--allow-knot-value-edits]
                           [--naming N] [--new-naming N] [--sql [--down]]
seaorm-anchor check MODEL [--naming N] [--database-url URL]
```

**generate** prints the Postgres DDL of a model.

**diff** classifies each change between two versions and prints the migration, or explains why there is none.
`--sql` prints only the statements, so you can pipe them into `psql`, and with `--down` the rollback.

```text
$ seaorm-anchor diff v1.json v2.json
5 change(s):
  - new value "Tug" (id 8) of knot VesselType
  - new anchor Crew (CR) with 1 attribute(s)
  ...
-- model version 1 to 2

-- drop the view and functions of vs_vessel
...
-- the migration can be rolled back
```

```text
$ seaorm-anchor diff v1.json renamed.json
these model changes cannot be migrated:
  - renaming attribute Vessel.name to Vessel.title: names are identity, so this is a different object ...
$ echo $?
1
```

**check** validates a model and the names it produces (collisions, the 63 byte limit) and prints its
fingerprint. With `--database-url` it also checks that the database holds exactly this model with this naming.
The database is never contacted unless you pass the flag.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | The model, the change or the database has a problem: invalid model, rejected change, a force that is missing, a database that does not match |
| 2 | The command line or a file could not be used: bad arguments, unreadable file, no connection |

The tool applies nothing. Apply migrations with the application's `Migrator`
([Migrations](../guide/migrations.md)), or pipe `diff --sql` into your own process.
