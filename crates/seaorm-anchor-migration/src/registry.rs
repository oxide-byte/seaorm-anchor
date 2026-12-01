//! The record of which model version a database holds.
//!
//! Every migration inserts a row into `<schema>.anchor_model_history` with the model, its
//! fingerprint and the naming strategy, so the next evolution can diff against what is really
//! deployed, and a switch of strategy is detected instead of silently renaming objects.
use sea_orm_migration::sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement};
use seaorm_anchor_model::AnchorModel;

/// The table that holds the history of model versions.
pub const REGISTRY_TABLE: &str = "anchor_model_history";

fn qualified(schema: &str) -> String {
    format!("\"{schema}\".\"{REGISTRY_TABLE}\"")
}

pub(crate) fn create(schema: &str) -> String {
    format!(
        "create table {} (\n    version integer not null constraint pk_anchor_model_history primary key,\n    \
         model_fingerprint text not null,\n    naming text not null,\n    naming_fingerprint text not null,\n    \
         model jsonb not null,\n    applied_at timestamptz not null default now()\n);",
        qualified(schema)
    )
}

/// A dollar-quote tag that does not occur in `text`.
fn tag(text: &str) -> String {
    let mut n = 0;
    loop {
        let t = if n == 0 {
            "$anchor$".to_owned()
        } else {
            format!("$anchor{n}$")
        };
        if !text.contains(&t) {
            return t;
        }
        n += 1;
    }
}

pub(crate) fn record(
    schema: &str,
    model: &AnchorModel,
    naming: &str,
    naming_fingerprint: &str,
) -> String {
    let json = serde_json::to_string(model).expect("a model serializes");
    let t = tag(&json);
    format!(
        "insert into {} (version, model_fingerprint, naming, naming_fingerprint, model) values \
         ({}, '{}', {}, '{}', {t}{json}{t}::jsonb);",
        qualified(schema),
        model.version,
        model.fingerprint(),
        seaorm_anchor_postgres::sql_literal(naming),
        naming_fingerprint,
    )
}

pub(crate) fn forget(schema: &str, version: u32) -> String {
    format!(
        "delete from {} where version = {version};",
        qualified(schema)
    )
}

/// A model version as recorded in the database.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Recorded {
    /// The model version label.
    pub version: u32,
    /// The model.
    pub model: AnchorModel,
    /// The fingerprint of the model.
    pub model_fingerprint: String,
    /// The naming strategy id.
    pub naming: String,
    /// The fingerprint of every generated name.
    pub naming_fingerprint: String,
}

/// The latest model recorded in `schema`, or `None` if nothing was deployed there.
pub async fn recorded(db: &impl ConnectionTrait, schema: &str) -> Result<Option<Recorded>, DbErr> {
    let exists = db
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "select to_regclass('{}') is not null as e",
                qualified(schema).replace('\'', "''")
            ),
        ))
        .await?
        .map(|r| r.try_get::<bool>("", "e"))
        .transpose()?
        .unwrap_or(false);
    if !exists {
        return Ok(None);
    }
    let row = db
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "select version, model_fingerprint, naming, naming_fingerprint, model::text as model \
                 from {} order by version desc limit 1",
                qualified(schema)
            ),
        ))
        .await?;
    let Some(r) = row else { return Ok(None) };
    let json: String = r.try_get("", "model")?;
    let model = serde_json::from_str(&json)
        .map_err(|e| DbErr::Custom(format!("the recorded model cannot be read: {e}")))?;
    Ok(Some(Recorded {
        version: u32::try_from(r.try_get::<i32>("", "version")?)
            .map_err(|e| DbErr::Custom(e.to_string()))?,
        model,
        model_fingerprint: r.try_get("", "model_fingerprint")?,
        naming: r.try_get("", "naming")?,
        naming_fingerprint: r.try_get("", "naming_fingerprint")?,
    }))
}
