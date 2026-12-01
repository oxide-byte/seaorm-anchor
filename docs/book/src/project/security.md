# Security and robustness review

A review of where text becomes SQL, and of panics reachable from user input. It was done for the 0.1 release
candidate and is repeated before each release.

## Where SQL text is built

Application values never become SQL text: every value in a read or write is a bound parameter, and `like` patterns
are data.

| Place | What goes into the text | Why it is safe |
|---|---|---|
| Table, column, view, function names | Mnemonics and descriptors from the model, through a naming strategy | Mnemonics are ASCII letters and digits, descriptors are letters, digits and single underscores. The `Namer` rejects any name a strategy produces that is not lower-case ASCII letters, digits and underscores. Reserved words are quoted |
| Column types | Types from the data type mapping, and `custom(...)` text | A custom type may only contain letters, digits, spaces and `_(),.[]"`, so it cannot contain `;`, `--` or `/*` |
| Knot values in seed rows | Labels | `sql_literal` doubles quotes and switches to an escape string with doubled backslashes when there is one, so it is the same under any `standard_conforming_strings`. NUL characters are rejected by model validation |
| The model history row | The model as JSON, the naming id | The JSON is dollar-quoted with a tag chosen so that it does not occur in the text. The naming id goes through `sql_literal` |
| Migration statements | Names from the plans, knot labels | The same names and `sql_literal` |
| Runtime queries | Field names, values | Field names are checked against the entity and mapped to plan names. Values are bound |
| Command line | Files and arguments | Models are read through `from_json`, which validates them. The database is only contacted with `--database-url` |

Tests: hostile text (quotes, backslashes, `$$`, the registry's own dollar tag, newlines, Unicode, SQL fragments,
`like` wildcards) is pushed through DDL, the model history, writes, reads and filters against a real database
(`crates/seaorm-anchor-migration/tests/hostile.rs`), and the literal function has unit and snapshot tests.

## Panics on user input

Library code has no `unwrap` or `expect` that user input can reach. The remaining `expect`s state invariants that a
validated model guarantees (the plan is built only from a validated model), and `Catalog::find::<T>()` documents that
it panics if `T` is not part of the model. Two panics that depended on database behaviour were turned into errors.

## Concurrency

Writers to one instance take turns on the anchor row, and the temporal primary key is the backstop
([ADR 0012](../design/adr/0012-write-path-and-history-rules.md)). A test runs 12 concurrent writers.

## Not covered

- The security of the database itself: roles, grants and network access are the application's.
- Data written through the escape hatch bypasses the interval rules.
