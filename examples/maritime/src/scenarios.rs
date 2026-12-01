//! The scenarios of the scope (§3.2), each returning the lines it prints.
//! None of them names a table, a join or a relation for attribute data, except the
//! escape hatch at the end, which says so.
use crate::model::*;
use crate::physical::vessel_name;
use crate::seed::{Seeded, date};
use rust_decimal::Decimal;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder};
use seaorm_anchor::orm::{Change, Versioned};
use seaorm_anchor::prelude::*;
use std::error::Error;

type Lines = Vec<String>;

fn day(t: chrono::DateTime<chrono::Utc>) -> String {
    t.format("%Y-%m-%d").to_string()
}

fn text(row: &Row, field: &str) -> String {
    row.value::<String>(field)
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn metres(d: Option<Decimal>) -> String {
    d.map_or("?".into(), |d| d.to_string())
}

/// d) Read and filter: plain filters on logical columns, and a partial selection.
pub async fn read_and_filter(
    catalog: &Catalog,
    db: &DatabaseConnection,
) -> Result<Lines, Box<dyn Error>> {
    let mut out = vec!["== read and filter".to_owned()];
    let old: Vec<Vessel> = catalog
        .find::<Vessel>()
        .filter(vessel::Column::YearBuilt.lt(1980i16))
        .order_by_asc(vessel::Column::Name)
        .all(db)
        .await?;
    for v in &old {
        out.push(format!(
            "built before 1980: {} ({:?})",
            v.name, v.vessel_type
        ));
    }
    // Only the name and depth attribute tables of the harbours are touched.
    let depths = catalog
        .entity("Harbour")?
        .find()
        .select(["name", "depth_m"])
        .order_by_asc("name")
        .all(db)
        .await?;
    for h in &depths {
        out.push(format!(
            "harbour {} is {} m deep",
            text(h, "name"),
            metres(h.value::<Decimal>("depth_m")?)
        ));
    }
    Ok(out)
}

/// f) Temporal queries: the same struct as it was, its story, and what changed.
pub async fn time_travel(
    catalog: &Catalog,
    db: &DatabaseConnection,
    s: &Seeded,
) -> Result<Lines, Box<dyn Error>> {
    let mut out = vec!["== time travel".to_owned()];
    let in_1975 = catalog
        .find_by_id::<Vessel>(s.kestrel)
        .as_of(date(1975, 1, 1))
        .one(db)
        .await?
        .expect("Kestrel existed");
    out.push(format!(
        "in 1975: {} {:?} {} m",
        in_1975.name,
        in_1975.vessel_type,
        metres(in_1975.length_m)
    ));

    let story: Vec<Versioned<Vessel>> = catalog
        .find_by_id::<Vessel>(s.kestrel)
        .history()
        .all(db)
        .await?;
    for st in &story {
        out.push(format!(
            "{} .. {:<10}  {:<12} {:?} {} m",
            day(st.valid_from),
            st.valid_to.map_or("open".into(), day),
            st.value.name,
            st.value.vessel_type,
            metres(st.value.length_m)
        ));
    }

    let changes: Vec<Change<Vessel>> = catalog
        .find::<Vessel>()
        .changed_between(date(1970, 1, 1), date(1980, 1, 1))
        .all(db)
        .await?;
    for c in &changes {
        let name = c.after.as_ref().map_or("?", |v| v.name.as_str());
        out.push(format!(
            "changed 1970..1980: {name} ({})",
            c.changed.join(", ")
        ));
    }

    // Which harbours were at least 8 m deep in 1990, after the dredging?
    let deep = catalog
        .entity("Harbour")?
        .find()
        .as_of(date(1990, 1, 1))
        .filter(Filter::gte("depth_m", Decimal::from(8)))
        .select(["name"])
        .order_by_asc("name")
        .all(db)
        .await?;
    out.push(format!(
        "at least 8 m deep in 1990: {}",
        deep.iter()
            .map(|r| text(r, "name"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    Ok(out)
}

/// g) Ties as ordinary relations: navigation, eager loading and a total.
pub async fn relations(
    catalog: &Catalog,
    db: &DatabaseConnection,
    s: &Seeded,
) -> Result<Lines, Box<dyn Error>> {
    let mut out = vec!["== relations".to_owned()];
    let home = catalog.entity("Vessel")?.navigation("home_port")?;
    for (label, at) in [("1975", date(1975, 1, 1)), ("now", chrono::Utc::now())] {
        let port = home
            .find_related(s.kestrel)
            .as_of(at)
            .select(["name"])
            .one(db)
            .await?;
        out.push(format!(
            "Kestrel's home port in {label}: {}",
            port.map(|p| text(&p, "name")).unwrap_or_default()
        ));
    }

    // Trips with their catches: two queries however many trips there are.
    let trips = catalog.entity("Trip")?;
    let with_catches = trips
        .find()
        .select(["departed_at"])
        .with_related(&trips.navigation("catches")?)
        .select_related(["weight_kg"])
        .all(db)
        .await?;
    for (trip, catches) in &with_catches {
        out.push(format!(
            "trip {} landed {} catches",
            trip.id(),
            catches.len()
        ));
    }

    // Total landed per species. The aggregate runs in Rust over logical rows.
    let species = catalog.entity("Species")?;
    for sp in [s.cod, s.haddock] {
        let name = species
            .find_by_id(sp)
            .select(["common_name"])
            .one(db)
            .await?
            .map(|r| text(&r, "common_name"))
            .unwrap_or_default();
        let catches = species
            .navigation("catches")?
            .find_related(sp)
            .select(["weight_kg"])
            .all(db)
            .await?;
        let total: Decimal = catches
            .iter()
            .filter_map(|c| c.value::<Decimal>("weight_kg").ok().flatten())
            .sum();
        out.push(format!("total {name}: {total} kg"));
    }
    Ok(out)
}

/// Writes: an unchanged value writes nothing, a move is recorded at its date, a static field
/// cannot change.
pub async fn writes(
    catalog: &Catalog,
    db: &DatabaseConnection,
    s: &Seeded,
) -> Result<Lines, Box<dyn Error>> {
    let mut out = vec!["== writes".to_owned()];
    let v = catalog.entity("Vessel")?;
    let again = v
        .update(s.aurora)
        .set("name", "Aurora")
        .valid_from(date(1980, 1, 1))
        .exec(db)
        .await?;
    out.push(format!(
        "renaming Aurora to Aurora writes: {:?}",
        again.written
    ));
    let moved = v
        .navigation("home_port")?
        .link(s.aurora, s.aberdeen)
        .valid_from(date(1995, 6, 1))
        .exec(db)
        .await?;
    out.push(format!("Aurora re-homed to Aberdeen in 1995: {moved}"));
    let err = v
        .update(s.kestrel)
        .set("year_built", 1960)
        .exec(db)
        .await
        .unwrap_err();
    out.push(format!("changing a static field: {err}"));
    Ok(out)
}

/// h) The escape hatch: a generated table as a plain SeaORM entity. Opt-in and advanced.
pub async fn escape_hatch(db: &DatabaseConnection, s: &Seeded) -> Result<Lines, Box<dyn Error>> {
    let rows = vessel_name::Entity::find()
        .filter(vessel_name::Column::VsId.eq(s.kestrel))
        .order_by_asc(vessel_name::Column::ValidDuring)
        .all(db)
        .await?;
    let mut out = vec!["== escape hatch (a physical table as a SeaORM entity)".to_owned()];
    for r in rows {
        out.push(format!(
            "vs_nam_vessel_name: {} {}",
            r.value, r.valid_during
        ));
    }
    Ok(out)
}

/// Every scenario, in order.
pub async fn run_all(
    catalog: &Catalog,
    db: &DatabaseConnection,
    s: &Seeded,
) -> Result<Lines, Box<dyn Error>> {
    let mut out = read_and_filter(catalog, db).await?;
    out.extend(time_travel(catalog, db, s).await?);
    out.extend(relations(catalog, db, s).await?);
    out.extend(writes(catalog, db, s).await?);
    out.extend(escape_hatch(db, s).await?);
    Ok(out)
}
