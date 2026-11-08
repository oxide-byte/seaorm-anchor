# seaorm-anchor — Project Scope (DRAFT)

Status: draft v0.1 · Owner: Mike Schilling · Date: 2026-11-07

## 1. Vision

A Rust framework that extends [SeaORM](https://www.sea-ql.org/SeaORM/) with first-class support for **Anchor Modeling** and **sixth normal form (6NF)** schemas. Developers describe a domain as a conceptual Anchor model (anchors, attributes, ties, knots). The framework generates and manages the 6NF physical schema, and exposes a normal, ergonomic SeaORM-style API over it, including **bitemporal/temporal** queries.

First target: **PostgreSQL** with native temporal fields (`timestamptz`, `tstzrange`, range types, exclusion constraints).

## 2. Background

- **6NF**: every table holds a primary key plus at most one non-key attribute (plus temporal columns). This eliminates update anomalies and null storage, and makes history tracking uniform.
- **Anchor Model** (Rönnbäck et al.) constructs:
  - **Anchor**: entity identity (surrogate key only), e.g. `VS_Vessel`.
  - **Attribute**: one table per property, `(anchor_id, value [, valid_from], metadata)`; may be *static* or *historized*.
  - **Tie**: relationship between 2+ anchors (and optionally knots), static or historized.
  - **Knot**: small, immutable lookup/enumeration type (e.g. vessel type), referenced by attributes/ties.
  - **Metadata**: per-row provenance (e.g. `metadata_<name>` batch/source id).
- Conventional Anchor practice generates **views** over the 6NF tables: *latest* view, *point-in-time* function, *difference* function, plus *insert/update triggers* (`im_`, `lt_`, `pt_`, `dt_`). We can reproduce these natively in Postgres.
- **SeaORM** is entity-per-table with `Model`/`ActiveModel`/`Entity`, relations, a query builder (`Select`), and a migration system (`sea-orm-migration`, `sea-schema`, `sea-query`). It has no concept of one logical entity spread across many tables.

## 3. Goals

1. **Declarative Anchor model** in Rust (derive macros and/or a builder DSL) as the single source of truth.
2. **Schema generation**: 6NF tables, knots, ties, constraints, indexes, for Postgres, delivered as `sea-orm-migration` migrations.
3. **Logical entity API**: treat an anchor plus its attributes as one logical record (read, create, update) while persisting across many tables, in transactions.
4. **Temporal semantics**: valid-time (historized attributes/ties) and optionally transaction/record-time (bitemporal), with as-of and range queries.
5. **SeaORM interop**: the generated physical tables are ordinary SeaORM entities. Users can drop down to `sea-query`/`Entity` at any point.
6. **Schema evolution**: Anchor modeling's non-destructive evolution (add-only; never alter existing tables) expressed as diffs between model versions.

### 3.1 Central Design Principle: Normalization Transparency

The 6NF decomposition is a **storage concern only**. A developer using the framework works with one logical entity per anchor, as if the data lived in a single denormalized table. Attribute tables, knot tables, tie tables, and temporal bookkeeping are never visible in application code.

Requirements:

1. **One struct per logical entity.** `Vessel { id, name, vessel_type, length_m, year_built, ... }`. Attributes are plain fields. There are no child models, no per-attribute entities, and no join handling in user code.
2. **Knots are values, not relations.** A knotted attribute is an ordinary Rust enum/value field (`vessel_type: VesselType`). The knot FK and lookup join are internal.
3. **Ties are navigations.** Relationships are exposed as ordinary related-entity access (`vessel.home_port()`, `find_related`), not as tie-table rows with role columns.
4. **Reads look like SeaORM reads.** `Vessel::find().filter(vessel::Column::Name.eq("x")).all(db)` resolves to the required attribute-table joins/lateral subqueries automatically. Filtering, ordering, and projection work on logical columns.
5. **Writes look like SeaORM writes.** `insert`/`update`/`delete` on an `ActiveModel` fans out to the anchor, attribute, and tie tables in one transaction. Only changed attributes are written.
6. **Partial models are free.** Selecting a subset of fields only touches the attribute tables for those fields.
7. **Temporal behavior is opt-in and uniform.** Default calls return the *latest* state. History is accessed by an explicit modifier (`.as_of(ts)`, `.history()`) and returns the same logical struct, never raw history rows. Historization on write (close old row, open new row) is automatic.
8. **Absence is `Option`.** Because 6NF stores no nulls, a missing attribute row maps to `None` automatically. The developer never deals with missing child rows.
9. **Errors speak the logical model.** Constraint violations and validation failures reference entity and field names, not physical tables.
10. **Escape hatch, not the default.** The physical tables remain reachable as plain SeaORM entities (goal 5), but this is an advanced, explicitly opted-into path. The normal API never requires it.

Implications for the architecture: the `orm` crate needs a query-rewriting layer (logical column to physical join plan), a write planner (diff of `ActiveModel` to per-table operations), and generated per-entity views to keep read plans simple. This is the main technical risk (see §10) and should be proven in M0.

Acceptance test for the principle: an application module can be written with no reference to any attribute, knot, or tie table, and no `JoinType` or manual `Relation` for attribute data.

```mermaid
flowchart LR
    subgraph APP["Application code"]
        S["Vessel struct<br/>one logical entity"]
    end
    subgraph FW["seaorm-anchor runtime"]
        QR["Query rewriter<br/>logical column to join plan"]
        WP["Write planner<br/>ActiveModel diff to per-table ops"]
        TM["Temporal layer<br/>latest, as_of, history"]
    end
    subgraph PG["PostgreSQL, 6NF storage"]
        V["Generated views and functions"]
        T["Anchor, attribute, knot<br/>and tie tables"]
    end
    S -->|find, filter| QR
    S -->|insert, update, link| WP
    S -->|as_of, history| TM
    QR --> V
    TM --> V
    V --> T
    WP --> T
```

### 3.2 Developer Experience Samples (illustrative, API not final)

The running example is a maritime history and fisheries dataset: vessels that get renamed, converted and re-homed over decades, harbours that get dredged, and catches landed by fishing trips. It suits Anchor modeling because almost every interesting fact about a vessel or harbour changes over time, while some facts (year built, IMO number) never do.

All names and syntax are provisional and depend on the open questions in §11.

#### a) Defining the model

```rust,ignore
use seaorm_anchor::prelude::*;

// Knots: small immutable lookups, stored in their own tables, seeded from the enums.
#[derive(Knot, Clone, Copy, Debug, PartialEq)]
#[knot(mnemonic = "VTY", descriptor = "VesselType")]
pub enum VesselType { Trawler, Longliner, PurseSeiner, Drifter, Ferry, Cargo, Sailing }

#[derive(Knot, Clone, Copy, Debug, PartialEq)]
#[knot(mnemonic = "GTY", descriptor = "GearType")]
pub enum GearType { Trawl, Longline, PurseSeine, Pot, Gillnet }

// Anchor: one logical entity. Each field becomes its own 6NF attribute table.
#[derive(Anchor, Clone, Debug)]
#[anchor(mnemonic = "VS", descriptor = "Vessel")]
pub struct Vessel {
    pub id: AnchorId,

    #[attr(mnemonic = "NAM", historized)]                   // vessels get renamed
    pub name: String,

    #[attr(mnemonic = "TYP", knot = VesselType, historized)] // vessels get converted
    pub vessel_type: VesselType,

    #[attr(mnemonic = "FLG", historized)]                   // vessels get reflagged
    pub flag: Option<String>,

    #[attr(mnemonic = "LEN", historized)]                   // vessels get lengthened
    pub length_m: Option<Decimal>,

    #[attr(mnemonic = "BLT", r#static)]                     // never changes: no history
    pub year_built: Option<i16>,

    #[attr(mnemonic = "IMO", r#static)]
    pub imo_number: Option<String>,
}

#[derive(Anchor, Clone, Debug)]
#[anchor(mnemonic = "HB", descriptor = "Harbour")]
pub struct Harbour {
    pub id: AnchorId,

    #[attr(mnemonic = "NAM", historized)]
    pub name: String,

    #[attr(mnemonic = "LOC", r#static)]                     // UN/LOCODE, e.g. "GBGRY"
    pub locode: Option<String>,

    #[attr(mnemonic = "DEP", historized)]                   // dredging changes depth
    pub depth_m: Option<Decimal>,

    #[attr(mnemonic = "POS", r#static)]
    pub position: Option<GeoPoint>,
}

#[derive(Anchor, Clone, Debug)]
#[anchor(mnemonic = "SP", descriptor = "Species")]
pub struct Species {
    pub id: AnchorId,
    #[attr(mnemonic = "NAM", historized)] pub common_name: String,   // names drift over time
    #[attr(mnemonic = "LAT", r#static)]   pub latin_name: Option<String>,
}

#[derive(Anchor, Clone, Debug)]
#[anchor(mnemonic = "TR", descriptor = "Trip")]
pub struct Trip {
    pub id: AnchorId,
    #[attr(mnemonic = "DEP", r#static)]                       pub departed_at: DateTime,
    #[attr(mnemonic = "RET", r#static)]                       pub returned_at: Option<DateTime>,
    #[attr(mnemonic = "GER", knot = GearType, r#static)]      pub gear: Option<GearType>,
}

#[derive(Anchor, Clone, Debug)]
#[anchor(mnemonic = "CT", descriptor = "Catch")]
pub struct Catch {
    pub id: AnchorId,
    #[attr(mnemonic = "WGT", historized)]                     // landing weights get corrected
    pub weight_kg: Decimal,
}

// Ties: relationships between anchors, exposed as navigation on both sides.
#[derive(Tie)]
#[tie(descriptor = "isHomePortOf", historized)]               // vessels change home port
pub struct HomePort {
    #[role(anchor = Vessel,  identifier, navigates = "home_port")]
    pub vessel: AnchorId,
    #[role(anchor = Harbour, navigates = "home_fleet")]
    pub harbour: AnchorId,
}

#[derive(Tie)] #[tie(descriptor = "wasMadeBy")]               // static: a trip never changes vessel
pub struct TripVessel {
    #[role(anchor = Trip,   identifier, navigates = "vessel")] pub trip: AnchorId,
    #[role(anchor = Vessel, navigates = "trips")]              pub vessel: AnchorId,
}

#[derive(Tie)] #[tie(descriptor = "landedAt")]
pub struct TripLanding {
    #[role(anchor = Trip,    identifier, navigates = "landing_harbour")] pub trip: AnchorId,
    #[role(anchor = Harbour, navigates = "landings")]                    pub harbour: AnchorId,
}

#[derive(Tie)] #[tie(descriptor = "wasCaughtOn")]
pub struct CatchTrip {
    #[role(anchor = Catch, identifier, navigates = "trip")]    pub catch: AnchorId,
    #[role(anchor = Trip,  navigates = "catches")]             pub trip: AnchorId,
}

#[derive(Tie)] #[tie(descriptor = "isOf")]
pub struct CatchSpecies {
    #[role(anchor = Catch,   identifier, navigates = "species")] pub catch: AnchorId,
    #[role(anchor = Species, navigates = "catches")]             pub species: AnchorId,
}
```

#### b) What the framework generates (hidden from the developer)

```text
vs_vessel(vs_id)                                            -- anchor
vs_nam_vessel_name(vs_id, value, valid_during, meta...)     -- historized attribute
vs_typ_vessel_vessel_type(vs_id, vty_id, valid_during, meta...)    -- knotted + historized
vs_flg_vessel_flag / vs_len_vessel_length(...)              -- historized
vs_blt_vessel_year_built(vs_id, value, meta...)              -- static attribute
vty_vessel_type(vty_id, value)                               -- knot, seeded from the enum
hb_harbour / hb_nam_harbour_name / hb_dep_harbour_depth ...
tr_trip / ct_catch / sp_species ...
vs_is_home_port_of_hb(vs_id, hb_id, valid_during)              -- historized tie
tr_was_made_by_vs, tr_landed_at_hb, ct_was_caught_on_tr, ct_is_of_sp   -- static ties

lvs_vessel          -- view: latest state, one row per vessel (used for reads)
pvs_vessel(ts)      -- function: point-in-time state
dvs_vessel(t1, t2)  -- function: differences between two points
```

The developer never writes or sees any of these names.

```mermaid
erDiagram
    VS_VESSEL {
        bigint vs_id PK
    }
    VS_NAM_VESSEL_NAME {
        bigint vs_id FK
        text value
        tstzrange valid_during
    }
    VS_TYP_VESSEL_TYPE {
        bigint vs_id FK
        smallint vty_id FK
        tstzrange valid_during
    }
    VS_BLT_VESSEL_YEAR_BUILT {
        bigint vs_id PK
        smallint value
    }
    VTY_VESSEL_TYPE {
        smallint vty_id PK
        text value
    }
    VS_IS_HOME_PORT_OF_HB {
        bigint vs_id FK
        bigint hb_id FK
        tstzrange valid_during
    }
    HB_HARBOUR {
        bigint hb_id PK
    }
    HB_DEP_HARBOUR_DEPTH {
        bigint hb_id FK
        numeric value
        tstzrange valid_during
    }
    VS_VESSEL ||--o{ VS_NAM_VESSEL_NAME : "name history"
    VS_VESSEL ||--o{ VS_TYP_VESSEL_TYPE : "type history"
    VS_VESSEL ||--o| VS_BLT_VESSEL_YEAR_BUILT : "static"
    VTY_VESSEL_TYPE ||--o{ VS_TYP_VESSEL_TYPE : "classifies"
    VS_VESSEL ||--o{ VS_IS_HOME_PORT_OF_HB : "home port history"
    HB_HARBOUR ||--o{ VS_IS_HOME_PORT_OF_HB : "home of"
    HB_HARBOUR ||--o{ HB_DEP_HARBOUR_DEPTH : "depth history"
```

Other attributes (flag, length, locode, and so on) follow the same pattern and are omitted for readability.

#### c) Create, including backdated history

```rust,ignore
// Load a vessel as it was first registered. Valid time is set explicitly,
// because this is historical data, not something that happened "now".
let kestrel = vessel::ActiveModel {
    name: Set("Kestrel".into()),
    vessel_type: Set(VesselType::Trawler),
    flag: Set(Some("GB".into())),
    length_m: Set(Some(dec!(48.2))),
    year_built: Set(Some(1958)),
    ..Default::default()
}
.valid_from(date(1958, 6, 14))
.insert(&db)
.await?;
// One transaction: 1 anchor row + 5 attribute rows. imo_number is None, so no row is written.
```

#### d) Read and filter

```rust,ignore
// Plain SeaORM style. Resolves to the latest-state view with the joins it needs.
let trawlers: Vec<Vessel> = Vessel::find()
    .filter(vessel::Column::VesselType.eq(VesselType::Trawler))
    .filter(vessel::Column::LengthM.gt(40))
    .order_by_asc(vessel::Column::Name)
    .all(&db)
    .await?;

// Partial select: only touches the harbour name and depth attribute tables.
let depths: Vec<(String, Option<Decimal>)> = Harbour::find()
    .select_only()
    .column(harbour::Column::Name)
    .column(harbour::Column::DepthM)
    .into_tuple()
    .all(&db)
    .await?;
```

#### e) Update (history is automatic)

```rust,ignore
// 1974: the vessel is sold and renamed. Only the name table is touched.
let mut v: vessel::ActiveModel = kestrel.into();
v.name = Set("Silver Dawn".into());
v.update(&db).valid_from(date(1974, 3, 1)).await?;

// 1981: converted from trawler to purse seiner and lengthened. Two tables, one transaction.
v.vessel_type = Set(VesselType::PurseSeiner);
v.length_m = Set(Some(dec!(54.0)));
v.update(&db).valid_from(date(1981, 9, 20)).await?;

// Re-asserting an unchanged value writes nothing.
```

#### f) Temporal queries (same struct, explicit modifier)

```rust,ignore
// The vessel as it was in 1975. Returns the same `Vessel` type, with the name
// "Silver Dawn", type Trawler, and length 48.2.
let in_1975: Option<Vessel> = Vessel::find_by_id(id)
    .as_of(date(1975, 1, 1))
    .one(&db)
    .await?;

// Full life story as a sequence of logical states.
let timeline: Vec<Versioned<Vessel>> = Vessel::find_by_id(id).history().all(&db).await?;
for s in &timeline {
    println!("{} .. {:?}  {:<12} {:?} {:?} m",
        s.valid_from, s.valid_to, s.value.name, s.value.vessel_type, s.value.length_m);
}
// 1958-06-14 .. 1974-03-01  Kestrel      Trawler      48.2 m
// 1974-03-01 .. 1981-09-20  Silver Dawn  Trawler      48.2 m
// 1981-09-20 .. open        Silver Dawn  PurseSeiner  54.0 m

// What changed across the 1970s, per vessel.
let changes: Vec<Change<Vessel>> = Vessel::find()
    .changed_between(date(1970, 1, 1), date(1980, 1, 1))
    .all(&db)
    .await?;

// Which harbours had a draught of at least 8 m in 1990 (after the dredging)?
let deep: Vec<Harbour> = Harbour::find()
    .as_of(date(1990, 1, 1))
    .filter(harbour::Column::DepthM.gte(8))
    .all(&db)
    .await?;
```

#### g) Ties as ordinary relations

```rust,ignore
// Where was the vessel based in 1975? No tie table is mentioned.
let port: Option<Harbour> = silver_dawn
    .find_related(Harbour)
    .as_of(date(1975, 1, 1))
    .one(&db)
    .await?;

// Move the home port, with the move recorded at its historical date.
silver_dawn.link::<HomePort>(&peterhead).valid_from(date(1979, 5, 2)).await?;

// Eager loading, like SeaORM `find_with_related`: trips with their catches.
let trips: Vec<(Trip, Vec<Catch>)> = Trip::find()
    .find_with_related(Catch)
    .all(&db)
    .await?;

// Aggregate on logical columns: total landed cod per harbour for one year.
let totals: Vec<(String, Decimal)> = Catch::find()
    .filter(catch::Column::Species.eq("Atlantic cod"))
    .filter(catch::Column::TripLanding.between(date(1965, 1, 1), date(1965, 12, 31)))
    .group_by(catch::Column::LandingHarbourName)
    .select_only()
    .column(catch::Column::LandingHarbourName)
    .column_as(catch::Column::WeightKg.sum(), "total_kg")
    .into_tuple()
    .all(&db)
    .await?;
```

#### h) Transactions and escape hatch

```rust,ignore
// Record a trip, its landing, and its catches atomically.
db.transaction(|txn| Box::pin(async move {
    let trip = trip::ActiveModel {
        departed_at: Set(ts("1965-02-03T04:30:00Z")),
        returned_at: Set(Some(ts("1965-02-17T18:00:00Z"))),
        gear: Set(Some(GearType::Trawl)),
        ..Default::default()
    }.insert(txn).await?;

    trip.link::<TripVessel>(&kestrel).await?;
    trip.link::<TripLanding>(&grimsby).await?;

    for (species, kg) in [(&cod, dec!(18400)), (&haddock, dec!(6200))] {
        let c = catch::ActiveModel { weight_kg: Set(kg), ..Default::default() }
            .insert(txn).await?;
        c.link::<CatchTrip>(&trip).await?;
        c.link::<CatchSpecies>(species).await?;
    }
    Ok::<_, DbErr>(())
})).await?;

// Advanced and opt-in only: drop to the physical attribute table.
use seaorm_anchor::physical::vessel_name;
let rows = vessel_name::Entity::find().all(&db).await?;
```

#### Talking points

- The same `Vessel` struct a developer would write for a flat table gets 6NF storage, per-attribute history and constraints, with no normalization visible in application code.
- Renaming a ship touches one small table. Nothing else is rewritten, and every earlier state stays queryable.
- Historical research data (backdated valid time) and live operational data use the same API.

## 4. Non-Goals (v0.x)

- Backends other than PostgreSQL (MySQL/SQLite deferred; keep the abstraction clean).
- A graphical modeling tool or XML import. (Anchor's XML format may be an import later.)
- Replacing SeaORM or forking it. We depend on it and extend it.
- Distributed/temporal-table-as-a-service features, CDC, or data-vault style loaders.
- Query optimization beyond sane indexes and generated views.

## 5. Core Concepts → Rust Mapping (proposed)

| Anchor concept | Rust representation | Physical (Postgres) |
|---|---|---|
| Anchor | `#[derive(Anchor)] struct Vessel` with mnemonic `VS` | `vs_vessel(vs_id bigint identity PK, metadata_*)` |
| Attribute | field annotated `#[attr(historized)]` | `vs_nam_vessel_name(vs_id FK, value, valid_during tstzrange, metadata_*)` |
| Static attribute | `#[attr(static)]` | `(vs_id PK/FK, value, metadata_*)` |
| Knot | `#[derive(Knot)] enum VesselType` | `vty_vessel_type(vty_id smallint PK, value, ...)` seeded from enum |
| Tie | `#[derive(Tie)] struct HomePort` with role fields | `vs_is_home_port_of_hb(vs_id, hb_id, valid_during)` with composite key |
| Knotted attribute/tie | field typed by a knot | FK to knot table |

Naming follows Anchor conventions (mnemonics + descriptors), normalized to lowercase snake_case for Postgres. The full rules are in §5.1.

### 5.1 Naming Convention for Tables and Other Objects

Goals: names are predictable (a developer can derive any table name from the model), sortable (related tables group together), valid unquoted in Postgres, and stable (a name never changes once released, because evolution is add-only).

**Building blocks**

| Part | Meaning | Example |
|---|---|---|
| `{am}` | Anchor mnemonic, 2 letters by convention | `vs` (Vessel) |
| `{atm}` | Attribute mnemonic, 3 letters, unique within its anchor | `nam` (name) |
| `{km}` | Knot mnemonic, 3 letters | `vty` (VesselType) |
| `{anchor}` | Anchor descriptor, snake_case | `vessel` |
| `{attr}` | Attribute descriptor, snake_case | `name` |
| `{knot}` | Knot descriptor, snake_case | `vessel_type` |
| `{tie}` | Tie descriptor, snake_case | `is_home_port_of` |

**Rules**

1. **Case and characters.** Everything is lowercase `snake_case`, ASCII, unquoted. Descriptors written in Rust or model files in Anchor style (`isHomePortOf`, `VesselType`) are converted (`is_home_port_of`, `vessel_type`). This avoids Postgres case-folding surprises, where unquoted `isHomePortOf` silently becomes `ishomeportof`.
2. **Tables by construct.**

   | Construct | Pattern | Example |
   |---|---|---|
   | Anchor | `{am}_{anchor}` | `vs_vessel` |
   | Attribute (static or historized) | `{am}_{atm}_{anchor}_{attr}` | `vs_nam_vessel_name` |
   | Knotted attribute | `{am}_{atm}_{anchor}_{attr}` | `vs_typ_vessel_vessel_type` |
   | Knot | `{km}_{knot}` | `vty_vessel_type` |
   | Tie, binary | `{am1}_{tie}_{am2}` | `vs_is_home_port_of_hb` |
   | Tie, n-ary | `{am1}_{am2}_..._{tie}` (roles in declared order) | `ac_pr_ch_was_cast` |

   The anchor mnemonic comes first, so every table of an entity sorts together (`vs_vessel`, `vs_blt_...`, `vs_flg_...`, `vs_len_...`).
3. **Columns.**
   - Anchor key: `{am}_id` (`vs_id`). Knot key: `{km}_id` (`vty_id`).
   - Attribute value column: `value`. Knotted attributes store `{km}_id` instead of `value`.
   - Tie role columns: `{am}_id`. If one anchor plays two roles in the same tie, the role name is appended: `vs_id_parent`, `vs_id_child`. Knotted roles use `{km}_id`.
   - Valid time: `valid_during` (`tstzrange`). Transaction time, once supported: `recorded_during`.
   - Metadata: `metadata_` prefix (`metadata_batch`, `metadata_source`, `metadata_loaded_at`).
4. **Generated views and functions.** Latest view `l{am}_{anchor}` (`lvs_vessel`), point-in-time function `p{am}_{anchor}(ts)`, difference function `d{am}_{anchor}(t1, t2)`. The prefix letters follow classic Anchor tooling.
5. **Constraints and indexes** (deterministic, so migrations can drop them by name):

   | Object | Pattern | Example |
   |---|---|---|
   | Primary key | `pk_{table}` | `pk_vs_vessel` |
   | Foreign key | `fk_{table}_{column}` | `fk_vs_nam_vessel_name_vs_id` |
   | Exclusion (no overlapping history) | `ex_{table}_valid` | `ex_vs_nam_vessel_name_valid` |
   | Index | `ix_{table}_{columns}` | `ix_vs_nam_vessel_name_value` |

6. **Length limit.** Postgres truncates identifiers at 63 bytes. A name longer than that is shortened deterministically (truncate, then append `_` and 8 hex characters of a hash of the full name). Model validation fails if two names collide after shortening.
7. **Schema.** All generated objects go in one Postgres schema, set in the model (`schema = "maritime"`). Names are not prefixed with the schema or model name.
8. **Mnemonics are explicit, descriptors are derived.** Mnemonics are never inferred, because they are part of the physical name and must not shift when someone renames a field. Descriptors default to the Rust name converted to snake_case and can be overridden (`descriptor = "..."`).
9. **Names are identity.** Changing a mnemonic or descriptor is a different object, not a rename. Under add-only evolution (§3, goal 6) it creates new tables, and the old ones stay until an explicit, forced migration removes them.
10. **Rust side.** Logical fields keep ordinary Rust names (`vessel.name`, `vessel.vessel_type`). Tie navigations come from the `navigates` role option (`vessel.home_port()`, `harbour.home_fleet()`). None of the physical names appear in application code (§3.1).

**Worked example (maritime model)**

| Model object | Physical name(s) |
|---|---|
| Anchor `Vessel` (`VS`) | `vs_vessel(vs_id, metadata_*)` |
| Attribute `name`, historized (`NAM`) | `vs_nam_vessel_name(vs_id, value, valid_during, metadata_*)` |
| Knotted attribute `vessel_type` (`TYP`, knot `VTY`) | `vs_typ_vessel_vessel_type(vs_id, vty_id, valid_during, metadata_*)` |
| Attribute `year_built`, static (`BLT`) | `vs_blt_vessel_year_built(vs_id, value, metadata_*)` |
| Knot `VesselType` (`VTY`) | `vty_vessel_type(vty_id, value)` |
| Tie `HomePort`, historized | `vs_is_home_port_of_hb(vs_id, hb_id, valid_during, metadata_*)` |
| Tie `CatchSpecies`, static | `ct_is_of_sp(ct_id, sp_id, metadata_*)` |
| Latest view / point-in-time / diff | `lvs_vessel`, `pvs_vessel(ts)`, `dvs_vessel(t1, t2)` |

**Configurability.** Naming is a `NamingStrategy` trait in the model crate. Presets: `Anchor` (the rules above, the default), `Readable` (no mnemonics: `vessel`, `vessel_name`, `vessel_type`, `vessel_home_port_harbour`), and custom. Whatever strategy is chosen is recorded with the model version, so a later switch is detected and treated as a breaking change.

## 6. Temporal Design (PostgreSQL)

- **Valid time**: `valid_during tstzrange` per historized attribute/tie row (alternative: `valid_from timestamptz` as in classic Anchor, with end derived via `lead()`). *Decision needed — see §11.*
- **Integrity**: `EXCLUDE USING gist (anchor_id WITH =, valid_during WITH &&)` prevents overlapping history per anchor. Requires `btree_gist`.
- **Transaction time (optional, phase 3)**: `recorded_during tstzrange` / system-period; bitemporal queries on both axes.
- **Query surface**:
  - `as_of(ts)` → point-in-time view (Anchor "PIT").
  - `between(t1, t2)` → history within range.
  - `latest()` → current rows (`upper_inf(valid_during)`).
  - `diff(t1, t2)` → changes between two points.
- **Write semantics for historized attributes**: updating closes the open row at `now()` (or a supplied valid time) and inserts a new row; idempotent re-assertion of same value is a no-op (Anchor's "restatement" handling, configurable).
- **Postgres-native pieces**: range types, GiST indexes, generated views/functions (`l<Anchor>`, `p<Anchor>(ts)`, `d<Anchor>(t1,t2)`), optional triggers for view-based writes.

Example: how the vessel from §3.2 looks across the attribute tables. Each attribute keeps its own independent history, so a rename never rewrites the type or length rows.

```mermaid
gantt
    title Vessel history by attribute
    dateFormat YYYY-MM-DD
    axisFormat %Y
    section Name
    Kestrel                 :n1, 1958-06-14, 1974-03-01
    Silver Dawn             :n2, 1974-03-01, 2000-01-01
    section Type
    Trawler                 :t1, 1958-06-14, 1981-09-20
    Purse seiner            :t2, 1981-09-20, 2000-01-01
    section Length
    48.2 m                  :l1, 1958-06-14, 1981-09-20
    54.0 m                  :l2, 1981-09-20, 2000-01-01
    section Home port
    Grimsby                 :h1, 1958-06-14, 1979-05-02
    Peterhead               :h2, 1979-05-02, 2000-01-01
```

Write path for a historized attribute update (`vessel.name = "Silver Dawn"` effective 1974-03-01):

```mermaid
sequenceDiagram
    participant Dev as Application
    participant WP as Write planner
    participant PG as PostgreSQL
    Dev->>WP: update(vessel) with valid_from 1974-03-01
    WP->>WP: diff against current state, only name changed
    WP->>PG: BEGIN
    WP->>PG: close open row in vs_nam_vessel_name at 1974-03-01
    WP->>PG: insert new row valid from 1974-03-01 to infinity
    PG-->>WP: exclusion constraint satisfied, no overlap
    WP->>PG: COMMIT
    WP-->>Dev: updated Vessel
```

## 7. Architecture

Cargo workspace (names tentative):

- `seaorm-anchor` — facade crate, re-exports.
- `seaorm-anchor-model` — metamodel: `AnchorModel`, `Anchor`, `Attribute`, `Tie`, `Knot`, validation, versioning, naming strategies. Backend-agnostic, no DB dependency.
- `seaorm-anchor-macros` — derive macros producing the metamodel and the SeaORM entities.
- `seaorm-anchor-postgres` — Postgres DDL generation (via `sea-query` + raw where needed), views/functions, temporal constraints, type mapping.
- `seaorm-anchor-migration` — integration with `sea-orm-migration`; model-diff → migration steps.
- `seaorm-anchor-orm` — runtime: logical entity loader/saver, temporal query builders, transactions, joins across attribute tables.
- `seaorm-anchor-cli` (later) — `generate`, `diff`, `check` commands.

Data flow: Rust model → metamodel (validated) → physical plan (per backend) → migrations + SeaORM entities → runtime API.

```mermaid
flowchart LR
    M["Rust model<br/>derive macros or builder"] --> MM["Metamodel<br/>validated"]
    MM --> PP["Physical plan<br/>per backend"]
    PP --> MIG["Migrations<br/>sea-orm-migration"]
    PP --> ENT["Generated SeaORM<br/>entities and views"]
    ENT --> RT["Runtime API<br/>logical entities"]
    MIG --> DB[("PostgreSQL")]
    RT --> DB
```

### 7.1 Repository Layout (proposed)

The repo currently holds a single `seaorm-anchor` crate. It becomes a Cargo workspace at M0/M1, with the existing crate turned into the facade.

```text
seaorm-anchor/
├── Cargo.toml                      # [workspace], shared deps and lints
├── rust-toolchain.toml
├── justfile                        # project tasks: build, test, lint, db-up, db-down, examples
├── .gitignore
├── scope.local/
│   └── project_scope.md            # this document
├── docs/
│   ├── book/                       # the documentation, an mdBook (see §7.3)
│   │   ├── book.toml
│   │   ├── theme/                  # optional CSS and mermaid init
│   │   └── src/
│   │       ├── SUMMARY.md
│   │       ├── introduction.md
│   │       ├── concepts/           # 6NF, Anchor Model, temporal modeling primer
│   │       ├── guide/              # tutorial using the maritime example
│   │       ├── reference/          # attributes, knots, ties, query API, migrations
│   │       ├── design/             # architecture and ADRs
│   │       └── project/            # scope, roadmap (this document's successor)
│   └── presentation/               # slides and demo notes
├── crates/
│   ├── seaorm-anchor/              # facade: prelude, re-exports
│   │   └── src/lib.rs
│   ├── seaorm-anchor-model/        # backend-agnostic metamodel
│   │   └── src/
│   │       ├── anchor.rs
│   │       ├── attribute.rs
│   │       ├── knot.rs
│   │       ├── tie.rs
│   │       ├── naming.rs           # mnemonic/descriptor naming strategies
│   │       ├── validate.rs
│   │       └── version.rs          # model versions and diffs
│   ├── seaorm-anchor-macros/       # proc-macros: Anchor, Knot, Tie, attr, role
│   │   └── src/
│   ├── seaorm-anchor-postgres/     # physical planning and DDL for Postgres
│   │   └── src/
│   │       ├── plan.rs             # metamodel → physical plan
│   │       ├── ddl.rs              # tables, constraints, indexes
│   │       ├── views.rs            # latest / point-in-time / diff views and functions
│   │       ├── types.rs            # type mapping, tstzrange support
│   │       └── sql/                # SQL templates (if used)
│   ├── seaorm-anchor-orm/          # runtime layer over SeaORM
│   │   └── src/
│   │       ├── entity.rs           # logical Entity / Model / ActiveModel
│   │       ├── select.rs           # query rewriting: logical → physical
│   │       ├── write.rs            # write planner: ActiveModel diff → per-table ops
│   │       ├── temporal.rs         # as_of / history / changed_between
│   │       ├── tie.rs              # relations and find_related
│   │       └── physical.rs         # opt-in escape hatch to physical entities
│   ├── seaorm-anchor-migration/    # sea-orm-migration integration
│   │   └── src/                    # model diff → migration steps
│   └── seaorm-anchor-cli/          # (later) generate, diff, check
│       └── src/main.rs
├── examples/
│   ├── justfile                    # example tasks: db-up, db-down, migrate, seed, run
│   ├── docker-compose.yml          # PostgreSQL 19 RC1 for the examples
│   ├── maritime/                   # the vessels/harbours/fishing sample from §3.2
│   │   ├── Cargo.toml
│   │   ├── src/main.rs
│   │   └── seed/                   # historical data (vessels, harbours, trips, catches)
│   └── bitemporal/                 # (M5)
├── tests/
│   ├── integration/                # Postgres via testcontainers
│   ├── snapshots/                  # insta SQL snapshots
│   └── property/                   # historization invariants
├── benches/                        # logical load vs. denormalized baseline
└── .github/workflows/              # CI: fmt, clippy, tests against Postgres
```

Dependency direction (no cycles): `model` ← `postgres` ← `orm`, `migration`; `macros` ← `model`; `seaorm-anchor` (facade) depends on all of them. `model` has no database or SeaORM dependency, which keeps other backends possible later.

```mermaid
flowchart TD
    FAC["seaorm-anchor<br/>facade"] --> ORM["seaorm-anchor-orm"]
    FAC --> MAC["seaorm-anchor-macros"]
    FAC --> MIG["seaorm-anchor-migration"]
    CLI["seaorm-anchor-cli<br/>later"] --> MIG
    ORM --> PGC["seaorm-anchor-postgres"]
    MIG --> PGC
    PGC --> MOD["seaorm-anchor-model<br/>no DB dependency"]
    MAC --> MOD
    ORM --> SO["sea-orm"]
    MIG --> SOM["sea-orm-migration"]
    PGC --> SQ["sea-query"]
```

### 7.2 Examples Tooling (proposed)

Both justfiles use [`just`](https://github.com/casey/just). The root justfile drives the workspace. The examples justfile owns the database lifecycle so examples are one command away.

`examples/docker-compose.yml`:

```yaml
services:
  postgres:
    image: postgres:18.6             # ADR 0006; verified on Docker Hub
    container_name: seaorm-anchor-pg
    environment:
      POSTGRES_USER: anchor
      POSTGRES_PASSWORD: anchor
      POSTGRES_DB: maritime
    ports:
      - "${PGPORT:-5432}:5432"   # override if 5432 is taken
    volumes:
      - pgdata:/var/lib/postgresql   # 18+ images expect the parent directory
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U anchor -d maritime"]
      interval: 2s
      timeout: 3s
      retries: 30

volumes:
  pgdata:
```

`examples/justfile`:

```just
export DATABASE_URL := "postgres://anchor:anchor@localhost:" + env("PGPORT", "5432") + "/maritime"

default:
    @just --list

db-up:
    docker compose up -d --wait

db-down:
    docker compose down

db-reset:
    docker compose down -v
    docker compose up -d --wait

migrate:
    cargo run -p maritime -- migrate

seed: migrate
    cargo run -p maritime -- seed

run: db-up seed
    cargo run -p maritime
```

Root `justfile` (sketch): `build`, `test` (unit and snapshot), `test-integration` (needs the examples database or testcontainers), `lint` (`cargo fmt --check` and `clippy -D warnings`), `db-up`/`db-down` (delegating to `examples/`), `docs-build`/`docs-serve`/`docs-test` (mdBook, see §7.3), and `check` (everything CI runs).

Notes:
- Postgres 18+ images keep data in a version subdirectory, so the volume mounts `/var/lib/postgresql`, not `.../data`. Mounting `.../data` makes the container exit on start.
- Set `PGPORT` when 5432 is already in use. Compose and both justfiles honour it.
- Minimum Postgres is 18 (ADR 0006). Examples and CI pin `postgres:18.6`, with a non-blocking CI job on `postgres:19rc1`. Move to the final 19 tag once it ships.
- Because `btree_gist` is required for exclusion constraints (§6), the first migration runs `CREATE EXTENSION IF NOT EXISTS btree_gist`. If PG 19 features replace this, revisit §6.

### 7.3 Documentation (mdBook)

All project documentation is an [mdBook](https://rust-lang.github.io/mdBook/) in `docs/book/`, the standard for Rust projects. The API reference stays in `rustdoc` and is linked from the book. The book is the narrative: concepts, tutorial, design and decisions.

Structure (`src/SUMMARY.md`, proposed):

```text
# Summary

[Introduction](introduction.md)

# Concepts
- [Sixth normal form](concepts/6nf.md)
- [The Anchor Model](concepts/anchor-model.md)
- [Temporal modeling](concepts/temporal.md)

# User Guide
- [Getting started](guide/getting-started.md)
- [Defining a model: the maritime example](guide/modeling.md)
- [Reading and filtering](guide/queries.md)
- [Writing and history](guide/writes.md)
- [Time travel: as_of, history, diff](guide/temporal-queries.md)
- [Ties and relations](guide/ties.md)
- [Migrations and schema evolution](guide/migrations.md)
- [Escape hatch: physical tables](guide/physical.md)

# Reference
- [Attribute and role options](reference/attributes.md)
- [Generated schema](reference/schema.md)
- [Naming conventions](reference/naming.md)
- [Query API](reference/query-api.md)

# Design
- [Architecture](design/architecture.md)
- [Decision records](design/adr/README.md)

# Project
- [Scope](project/scope.md)
- [Roadmap](project/roadmap.md)
```

Setup:
- **Mermaid:** the docs use Mermaid diagrams, which mdBook does not render by default. Use the `mdbook-mermaid` preprocessor (`mdbook-mermaid install docs/book` adds the JS and `book.toml` entries).
- **`book.toml` (sketch):**

```toml
[book]
title = "seaorm-anchor"
authors = ["Mike Schilling"]
language = "en"
src = "src"

[build]
build-dir = "../../target/book"

[preprocessor.mermaid]
command = "mdbook-mermaid"

[output.html]
git-repository-url = "https://example.invalid/seaorm-anchor"   # fill in
edit-url-template = "https://example.invalid/seaorm-anchor/edit/main/docs/book/{path}"
additional-js = ["mermaid.min.js", "mermaid-init.js"]
```

- **Code samples:** the book's Rust samples start as `ignore` or `no_run` because the API is not built yet. Once the crates exist, `mdbook test` compiles them against the workspace, so the docs cannot drift from the API. The examples crate (`examples/maritime`) is the source of truth, and book chapters include code from it with `{{#include}}` and anchors instead of copy-pasting.
- **Tasks:** `just docs-build`, `just docs-serve` (live reload), and `just docs-test`.
- **CI:** build and test the book on every pull request. Publish to GitHub Pages from the main branch.
- **Migration of this document:** `scope.local/project_scope.md` is the working draft. At M0 it moves into the book as `project/scope.md`, and its diagrams and samples seed the Concepts and User Guide chapters.

Milestone mapping: M0 spike lives in `examples/` and a scratch crate. M1 adds `model` and `postgres`. M2 adds `macros` and `orm`. M3 fills in `temporal.rs`, `views.rs` and the integration tests. M4 adds `migration` and `cli`. The book skeleton (§7.3) is created at M0 and grows with each milestone: Concepts at M0, the User Guide chapters as M2 to M4 land.

## 8. Milestones

```mermaid
flowchart LR
    M0["M0 Foundations<br/>spike, decisions"] --> M1["M1 Metamodel<br/>and DDL"]
    M1 --> M2["M2 SeaORM<br/>integration"]
    M2 --> M3["M3 Temporal<br/>queries"]
    M3 --> M4["M4 Evolution<br/>and migrations"]
    M4 --> M5["M5 Bitemporal<br/>and polish"]
```

**M0 — Foundations (spike)**
- Hand-write one anchor, one historized attribute, one knot, one tie in Postgres + SeaORM; prove the temporal read/write approach and exclusion constraints.
- Decide valid-time representation and ID strategy.

**M1 — Metamodel + DDL**
- Metamodel types and validation (mnemonic uniqueness, role cardinalities, knot references).
- Postgres DDL generation for anchors, static/historized attributes, knots, ties.
- Snapshot tests of generated SQL.

**M2 — SeaORM integration**
- Generated `Entity`/`Model`/`ActiveModel` per physical table; relations wired.
- Logical entity read: load anchor with selected attributes (single query via joins or lateral subqueries).
- Logical entity write: create/update in a transaction with historization logic.

**M3 — Temporal queries**
- `latest`, `as_of`, `between`, `diff`; generated Postgres views/functions.
- Integration tests against real Postgres (testcontainers).

**M4 — Evolution & migrations**
- Model versioning, diff engine (additive-only), emit `sea-orm-migration` migrations.
- Guardrails: reject destructive changes unless explicitly forced.

**M5 — Bitemporal & polish**
- Transaction-time axis, metadata columns, docs, examples, crates.io release.

## 9. Testing & Quality

- Unit tests on metamodel validation and SQL snapshot tests (`insta`).
- Integration tests on Postgres (docker/testcontainers), including overlap rejection, as-of correctness, and concurrent writers.
- Property tests for historization invariants (no gaps/overlaps, exactly one open row).
- Benchmarks comparing logical-entity load vs. equivalent denormalized table.

## 10. Risks

| Risk | Mitigation |
|---|---|
| Transparency leaks (users forced to see attribute/tie tables, N+1 queries, partial-write surprises) | Make §3.1 the acceptance test; query-rewriting layer and write planner proven in M0; tests that assert generated SQL stays within join/query budgets |
| Join explosion / performance on wide anchors | Generated latest/PIT views, selective attribute loading, lateral joins, benchmark early (M0/M3) |
| SeaORM API churn (1.x → 2.x) | Pin versions; isolate integration in one crate; track upstream |
| Derive-macro complexity | Start with builder DSL + codegen; macros as sugar over the metamodel |
| Range types vs. `sea-query` support | Use custom column types / raw expressions; contribute upstream if cheap |
| Semantics mismatch with classic Anchor (valid_from-only) | Document divergence; consider supporting both representations |
| Concurrent historization races | Serializable or advisory locks per anchor; exclusion constraint as backstop |

## 11. Open Questions

> Items 1 to 5, 8 and 9 and the strict as-of mode are decided in `docs/design/adr/0001..0008` (accepted 2026-11-07). Postgres 18 is the minimum and replaces the 19rc1 default. Items 6 (bitemporal) and 7 (triggers) remain open.

1. **Valid-time representation**: `tstzrange` (cleaner constraints) vs. classic `valid_from` only (closer to Anchor, simpler views)?
2. **Model definition**: derive macros on Rust structs, a builder DSL, or an external file (TOML/YAML/Anchor XML) with codegen?
3. **Codegen vs. runtime**: emit checked-in entity source (like `sea-orm-cli generate`), or generate at compile time via proc-macro?
4. **IDs**: `bigint identity` vs. UUIDv7 surrogate keys? Impact on ties and cross-system loading.
5. **SeaORM version target**: 1.x stable or 2.x?
6. **Bitemporal in v1** or defer past M4?
7. **Write path**: ORM-level historization logic only, or also DB triggers/views so non-Rust clients behave correctly?
8. **Naming**: §5.1 proposes the mnemonic-based `Anchor` strategy as the default and a mnemonic-free `Readable` preset as an option. Confirm the default, the tie pattern for n-ary ties, and whether metadata columns use the `metadata_` prefix.
9. **Metadata columns**: fixed set (batch id, source, loaded_at) or user-defined per model?

## 12. Success Criteria (v0.1)

- Define a model with ≥3 anchors, historized and static attributes, a knot, and a historized tie in Rust.
- Generate and apply Postgres migrations that create the 6NF schema with temporal constraints.
- Create, update (with history), and read a logical entity via the API, including an `as_of` query, with passing integration tests.
- Generated tables usable as plain SeaORM entities.

## 13. References

- Anchor Modeling: https://www.anchormodeling.com — Rönnbäck, Regardt, Bergholtz, Johannesson, Wohed, *Anchor Modeling – Agile Information Modeling in Evolving Data Environments* (2010).
- SeaORM: https://www.sea-ql.org/SeaORM/ · `sea-query`, `sea-schema`, `sea-orm-migration`
- PostgreSQL range types and exclusion constraints; `btree_gist`.
- SQL:2011 temporal tables (for bitemporal terminology).
