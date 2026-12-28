# Introduction

<p align="center"><img src="images/seaorm-anchor.svg" alt="seaorm-anchor logo" width="200"></p>

seaorm-anchor brings [Anchor Modeling](https://en.wikipedia.org/wiki/Anchor_modeling) and sixth normal form (6NF) to SeaORM and PostgreSQL. You describe anchors, attributes, knots and ties; the framework generates a normalized schema with valid-time history, while application code works with logical entities instead of physical attribute and tie tables.

## What is implemented

The proof of concept includes model validation and derive macros, PostgreSQL schema generation, migrations and schema evolution, a logical read/write runtime, temporal queries, and a command-line tool. The maritime example demonstrates the model, migrations, writes, reads, ties and time-travel scenarios end to end.

The runtime supports current-state reads as well as `as_of`, `history` and `changed_between` queries. Writes record valid time. Transaction-time history is not implemented; [ADR 0018](design/adr/0018-bitemporal-transaction-time.md) is still proposed.

## Project status

This is experimental, pre-alpha software and is not production-ready or published. APIs, generated schemas and naming rules may change, and breaking changes are expected before a stable release. Do not use it for data you cannot regenerate. The project has not decided whether to publish a release or include transaction time in v0.1; see [Stability and releases](project/stability.md) and the [roadmap](project/roadmap.md).

Performance measurements are documented in the [performance reference](reference/performance.md). The measured slower paths for ordering a whole table by a historized field and counting by a field are accepted for the current proof of concept, not a production-scale performance guarantee.

## Where to go next

- Start with [Getting started](guide/getting-started.md), which walks through the complete maritime example.
- Learn the ideas behind [6NF](concepts/6nf.md), the [Anchor Model](concepts/anchor-model.md) and [temporal modeling](concepts/temporal.md).
- Continue with [Reading and filtering](guide/queries.md), [Writing and history](guide/writes.md), [Time travel](guide/temporal-queries.md) and the [query API reference](reference/query-api.md).
- Review the [design records](design/adr/README.md), [roadmap](project/roadmap.md) and [stability policy](project/stability.md).
- Find development commands and the project source in the [GitHub repository](https://github.com/oxide-byte/seaorm-anchor).
