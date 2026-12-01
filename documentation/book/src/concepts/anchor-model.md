# The Anchor Model

[Anchor Modeling](https://www.anchormodeling.com) is a way to model data in 6NF with history. It has four
constructs.

| Construct | Is | Example | Table |
|---|---|---|---|
| **Anchor** | The identity of a thing | `Vessel` | `vs_vessel(vs_id)` |
| **Attribute** | One property of an anchor, with or without history | `name`, `year_built` | `vs_nam_vessel_name(vs_id, value, valid_during)` |
| **Knot** | A small immutable lookup of values | `VesselType` | `vty_vessel_type(vty_id, value)` |
| **Tie** | A relationship between anchors (and knots) | `isHomePortOf` | `vs_is_home_port_of_hb(vs_id, hb_id, valid_during)` |

- An attribute is **historized** if its value changes over time and the changes matter (a vessel's name), and
  **static** if it never changes (the year it was built).
- An attribute can be **knotted**: it holds a key into a knot instead of a value (`vessel_type`).
- A tie's **identifier roles** decide which side of a relationship is unique. A vessel has one home port at a time,
  so the vessel identifies the tie, while a harbour has many vessels.
- Every anchor, attribute and knot has a **mnemonic** (`VS`, `NAM`, `VTY`) that is part of the physical name and
  never changes, and a **descriptor** (`Vessel`, `name`).

```mermaid
flowchart LR
    VS[Vessel VS] -- NAM historized --> N[name]
    VS -- TYP historized --> K[(VesselType VTY)]
    VS -- BLT static --> B[year built]
    VS -. isHomePortOf historized .-> HB[Harbour HB]
    TR[Trip TR] -. wasMadeBy .-> VS
    TR -. landedAt .-> HB
    CT[Catch CT] -. wasCaughtOn .-> TR
    CT -. isOf .-> SP[Species SP]
```

In seaorm-anchor you describe these constructs in Rust ([Defining a model](../guide/modeling.md)) and the
framework generates the tables, views and constraints. The naming rules are in
[Naming conventions](../reference/naming.md).
