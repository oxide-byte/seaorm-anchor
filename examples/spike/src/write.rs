//! Hand-written write planner for the spike: per-attribute historization.
//!
//! Rules implemented (see documentation/design/spike-report.md):
//! * `from` inside an existing interval: that interval is closed at `from`.
//! * `from` equal to an interval's start: that interval is replaced.
//! * `from` before the first interval: the new interval ends where the first one starts.
//! * A new interval always ends where the next existing one starts (or is open-ended).
//! * Writing the value that already holds at `from` is a no-op.
use crate::logical::VesselType;
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseBackend, DbErr, Statement, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Noop,
    Written,
}

/// Static description of one historized attribute or tie. Names are crate constants,
/// never user input.
struct Historized {
    table: &'static str,
    id_col: &'static str,
    value_col: &'static str,
    /// SQL expression for the new value, using `$3`.
    value_expr: &'static str,
}

const NAME: Historized = Historized {
    table: "spike.vs_nam_vessel_name",
    id_col: "vs_id",
    value_col: "value",
    value_expr: "$3",
};
const TYPE: Historized = Historized {
    table: "spike.vs_typ_vessel_type",
    id_col: "vs_id",
    value_col: "vty_id",
    value_expr: "(select vty_id from spike.vty_vessel_type where value = $3)",
};
const HOME_PORT: Historized = Historized {
    table: "spike.vs_is_home_port_of_hb",
    id_col: "vs_id",
    value_col: "hb_id",
    value_expr: "$3",
};

fn stmt(sql: String, values: Vec<Value>) -> Statement {
    Statement::from_sql_and_values(DatabaseBackend::Postgres, sql, values)
}

async fn set_historized(
    db: &impl ConnectionTrait,
    h: &Historized,
    id: i64,
    value: Value,
    from: DateTime<Utc>,
    lock: bool,
) -> Result<Outcome, DbErr> {
    if lock {
        // Serialize writers per anchor. The exclusion constraint stays as the backstop.
        let row = db
            .query_one_raw(stmt(
                "select vs_id from spike.vs_vessel where vs_id = $1 for update".into(),
                vec![id.into()],
            ))
            .await?;
        if row.is_none() {
            return Err(DbErr::Custom(format!("vessel {id} does not exist")));
        }
    }
    let (t, idc, vc, ve) = (h.table, h.id_col, h.value_col, h.value_expr);

    let covering = db
        .query_one_raw(stmt(
            format!(
                "select lower(valid_during) as lo, ({vc} is not distinct from {ve}) as same \
                 from {t} where {idc} = $1 and valid_during @> $2::timestamptz"
            ),
            vec![id.into(), from.into(), value.clone()],
        ))
        .await?;
    if let Some(row) = &covering {
        if row.try_get::<bool>("", "same")? {
            return Ok(Outcome::Noop);
        }
        let lo: DateTime<Utc> = row.try_get("", "lo")?;
        if lo == from {
            db.execute_raw(stmt(
                format!("delete from {t} where {idc} = $1 and lower(valid_during) = $2"),
                vec![id.into(), from.into()],
            ))
            .await?;
        } else {
            db.execute_raw(stmt(
                format!(
                    "update {t} set valid_during = tstzrange(lower(valid_during), $2) \
                     where {idc} = $1 and valid_during @> $2::timestamptz"
                ),
                vec![id.into(), from.into()],
            ))
            .await?;
        }
    }
    let next: Option<DateTime<Utc>> = db
        .query_one_raw(stmt(
            format!("select min(lower(valid_during)) as nx from {t} where {idc} = $1 and lower(valid_during) > $2"),
            vec![id.into(), from.into()],
        ))
        .await?
        .map(|r| r.try_get::<Option<DateTime<Utc>>>("", "nx"))
        .transpose()?
        .flatten();
    db.execute_raw(stmt(
        format!("insert into {t} ({idc}, {vc}, valid_during) values ($1, {ve}, tstzrange($2, $4))"),
        vec![id.into(), from.into(), value, next.into()],
    ))
    .await?;
    Ok(Outcome::Written)
}

pub async fn rename(
    db: &impl ConnectionTrait,
    id: i64,
    name: &str,
    from: DateTime<Utc>,
    lock: bool,
) -> Result<Outcome, DbErr> {
    set_historized(db, &NAME, id, name.into(), from, lock).await
}

pub async fn retype(
    db: &impl ConnectionTrait,
    id: i64,
    t: VesselType,
    from: DateTime<Utc>,
    lock: bool,
) -> Result<Outcome, DbErr> {
    set_historized(db, &TYPE, id, t.as_str().into(), from, lock).await
}

pub async fn rehome(
    db: &impl ConnectionTrait,
    id: i64,
    harbour: i64,
    from: DateTime<Utc>,
    lock: bool,
) -> Result<Outcome, DbErr> {
    set_historized(db, &HOME_PORT, id, harbour.into(), from, lock).await
}

#[derive(Clone, Debug, Default)]
pub struct NewVessel {
    pub name: Option<String>,
    pub year_built: Option<i32>,
    pub vessel_type: Option<VesselType>,
    pub home_port: Option<i64>,
}

/// Insert an anchor row plus one row per `Some` field. The caller supplies the transaction.
pub async fn create_vessel(
    db: &impl ConnectionTrait,
    new: &NewVessel,
    from: DateTime<Utc>,
) -> Result<i64, DbErr> {
    let row = db
        .query_one_raw(stmt(
            "insert into spike.vs_vessel default values returning vs_id".into(),
            vec![],
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("no row returned".into()))?;
    let id: i64 = row.try_get("", "vs_id")?;
    if let Some(n) = &new.name {
        rename(db, id, n, from, false).await?;
    }
    if let Some(y) = new.year_built {
        db.execute_raw(stmt(
            "insert into spike.vs_blt_vessel_year_built (vs_id, value) values ($1, $2)".into(),
            vec![id.into(), y.into()],
        ))
        .await?;
    }
    if let Some(t) = new.vessel_type {
        retype(db, id, t, from, false).await?;
    }
    if let Some(h) = new.home_port {
        rehome(db, id, h, from, false).await?;
    }
    Ok(id)
}

pub async fn create_harbour(
    db: &impl ConnectionTrait,
    name: &str,
    from: DateTime<Utc>,
) -> Result<i64, DbErr> {
    let row = db
        .query_one_raw(stmt(
            "insert into spike.hb_harbour default values returning hb_id".into(),
            vec![],
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("no row returned".into()))?;
    let id: i64 = row.try_get("", "hb_id")?;
    db.execute_raw(stmt(
        "insert into spike.hb_nam_harbour_name (hb_id, value, valid_during) values ($1, $2, tstzrange($3, null))".into(),
        vec![id.into(), name.into(), from.into()],
    ))
    .await?;
    Ok(id)
}
