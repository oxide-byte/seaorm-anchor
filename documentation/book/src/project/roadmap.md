# Roadmap

The project is experimental. Nothing here is a promise, and any step can change the ones before it.

| Step | What | Status |
|---|---|---|
| 0 to 3 | Workspace, design decisions, dev environment, spike | done |
| 4 | Metamodel and validation | done |
| 5 | Naming strategies | done |
| 6 | Postgres DDL generation | done |
| 7 | Integration test harness | done |
| 8 | Views and functions: latest, point-in-time, difference | done |
| 9 | Runtime read path | done |
| 10 | Runtime write path and historization | done |
| 11 | Ties | done |
| 12 | Derive macros | done |
| 13 | Temporal query API | done |
| 14 | Migrations and schema evolution | done |
| 15 | CLI (optional) | done |
| 16 | Hardening, docs, release readiness | implementation complete; checkpoint decisions pending |

The reasoning behind each decision is in the [decision records](../design/adr/README.md).

Step 16 implementation does not mean a release is approved. Publication is undecided, and transaction time is not
implemented; [ADR 0018](../design/adr/0018-bitemporal-transaction-time.md) remains proposed. Other checkpoint items
include whether to remove the superseded `examples/spike` and how to handle stale test schemas after a crashed run.
The measured slower query paths are accepted for the current proof of concept; see [Performance](../reference/performance.md).
