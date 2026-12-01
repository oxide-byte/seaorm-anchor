# ADR 0017: Command line tool

- Status: accepted
- Date: 2026-12-01
- Scope reference: §7 (`seaorm-anchor-cli`), plan Step 15

## Context

The plan lists an optional CLI with `generate`, `diff` and `check`. The tool is a separate binary, so it cannot load a model that is defined in the user's Rust code.

## Decision

1. **The input is a JSON snapshot of the model**, the form `AnchorModel::to_json` writes and the migration history already records. `AnchorModel::from_json` validates it, so a hand-edited file is checked the same way as a built model. A project writes the snapshot from its code (a test or a small `main`), and commits it next to its migrations.
2. **Commands.**
   - `generate MODEL [--naming anchor|readable] [-o FILE]`: the Postgres DDL.
   - `diff OLD NEW [--naming N] [--new-naming N] [--allow-drops] [--allow-historization-changes] [--allow-knot-value-edits] [--sql [--down]]`: the classified changes and the migration. `--sql` prints only statements, to pipe into `psql`.
   - `check MODEL [--naming N] [--database-url URL]`: validates the model and the names it produces, and with a URL checks that the database holds exactly this model with this naming.
   - `example [--revision 1|2|3]`: the maritime example, to try the tool.
3. **The database is only touched when asked.** `--database-url` is a flag, never read from the environment, so a `DATABASE_URL` that is set for other tools cannot make `check` connect somewhere.
4. **Exit codes.** `0` success. `1` a problem with the model, the change or the database (invalid model, rejected change, missing force, drift). `2` the command line or a file could not be used (unreadable file, bad arguments, no connection). Messages go to stderr, results to stdout.
5. **The same code as the library.** The tool calls `AnchorModel::from_json`, `plan`, `evolve` and `verify`, and adds no rules of its own.

## Consequences

- The tool applies no migration. Applying is done by the application's `Migrator` or by piping `diff --sql`.
- The JSON format follows the model's serde form, which is not stable before 1.0. A snapshot written by an older version may not read.
- The tool cannot see Rust-only information, such as derive macro attributes. It sees what the model contains.
