//! The write path: inserts, updates, closing and purging, with per-field historization.
use crate::catalog::{Entity, ID_FIELD};
use crate::coerce::coerce_column;
use crate::error::{ReadError, WriteError};
use crate::history::{self, Instant, Interval, Op, to_micros};
use crate::select::decode_value;
use crate::value::Value;
use chrono::Utc;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func, PostgresQueryBuilder, Query};
use sea_orm::{
    ConnectionTrait, DatabaseBackend, DbErr, RuntimeErr, Statement, TransactionSession,
    TransactionTrait,
};
use seaorm_anchor_model::DataType;
use seaorm_anchor_postgres::{ReadColumn, ReadType, TableKind};

/// What a write did, by field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WriteReport {
    /// Fields whose stored history changed.
    pub written: Vec<String>,
    /// Fields that already held the requested value, so nothing was written.
    pub unchanged: Vec<String>,
}

/// What a purge removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PurgeReport {
    /// Rows deleted from attribute and tie tables, not counting the anchor row.
    pub rows: u64,
}

pub(crate) fn now() -> Instant {
    to_micros(Utc::now())
}

pub(crate) fn sqlstate(err: &DbErr) -> Option<String> {
    match err {
        DbErr::Exec(RuntimeErr::SqlxError(e)) | DbErr::Query(RuntimeErr::SqlxError(e)) => e
            .as_database_error()
            .and_then(|d| d.code().map(|c| c.to_string())),
        _ => None,
    }
}

/// Shared state of one write: the entity and where it executes.
struct Ctx<'a, 'c, C> {
    entity: Entity<'c>,
    db: &'a C,
}

pub(crate) fn stmt(sql: String, values: sea_orm::sea_query::Values) -> Statement {
    Statement::from_sql_and_values(DatabaseBackend::Postgres, sql, values.0)
}

fn table(entity: &Entity<'_>, name: &str) -> (Alias, Alias) {
    (Alias::new(entity.schema()), Alias::new(name))
}

fn display(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "nothing".into(),
        Some(Value::Text(s)) => format!("{s:?}"),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::SmallInt(n)) => n.to_string(),
        Some(Value::Int(n)) => n.to_string(),
        Some(Value::BigInt(n)) => n.to_string(),
        Some(Value::Decimal(d)) => d.to_string(),
        Some(Value::Float(f)) => f.to_string(),
        Some(Value::Double(f)) => f.to_string(),
        Some(Value::Date(d)) => d.to_string(),
        Some(Value::Timestamp(t)) => t.to_rfc3339(),
        Some(Value::Uuid(u)) => u.to_string(),
        Some(other) => other.type_name().to_owned(),
    }
}

impl<C: ConnectionTrait> Ctx<'_, '_, C> {
    fn name(&self) -> String {
        self.entity.name().to_owned()
    }

    fn db_err(&self, field: Option<&str>, source: DbErr) -> WriteError {
        let entity = self.name();
        let field = field.unwrap_or("id").to_owned();
        match sqlstate(&source).as_deref() {
            Some("23503") => WriteError::ReferenceNotFound { entity, field },
            Some("23P01" | "23505") => WriteError::Conflict { entity, field },
            _ => WriteError::Database { entity, source },
        }
    }

    async fn exec(
        &self,
        field: Option<&str>,
        sql: String,
        values: sea_orm::sea_query::Values,
    ) -> Result<u64, WriteError> {
        self.db
            .execute_raw(stmt(sql, values))
            .await
            .map(|r| r.rows_affected())
            .map_err(|e| self.db_err(field, e))
    }

    /// Lock the anchor row so writers of one instance run one after another. The temporal
    /// primary key stays as the backstop.
    async fn lock(&self, id: i64) -> Result<(), WriteError> {
        let s = self.entity.surface;
        let (sql, values) = Query::select()
            .column(Alias::new(&s.key_column))
            .from(table(&self.entity, &s.anchor_table))
            .and_where(Expr::col(Alias::new(&s.key_column)).eq(id))
            .lock_exclusive()
            .build(PostgresQueryBuilder);
        let row = self
            .db
            .query_one_raw(stmt(sql, values))
            .await
            .map_err(|e| self.db_err(None, e))?;
        row.map(|_| ()).ok_or_else(|| WriteError::NotFound {
            entity: self.name(),
            id,
        })
    }

    /// The bound form of a value for a field's value column.
    fn bound(&self, c: &ReadColumn, v: &Value) -> Expr {
        match (&c.read_type, v) {
            (ReadType::Knot(m), Value::Text(label)) => {
                let key = self.entity.knot_key(m, label).expect("label was validated");
                Expr::val(key)
            }
            (ReadType::Data(DataType::Custom(_)), Value::Text(s)) => {
                Expr::cust_with_expr(format!("CAST($1 AS {})", c.ty), s.clone())
            }
            _ => Expr::val(v.to_sea()),
        }
    }

    /// The stored intervals of one field of one instance, oldest first.
    async fn history(&self, c: &ReadColumn, id: i64) -> Result<Vec<Interval<Value>>, WriteError> {
        let s = self.entity.surface;
        let src = &c.source;
        let valid = &s.valid_time_column;
        let value = match &src.knot {
            Some(k) => Expr::col((Alias::new("k"), Alias::new(&k.value_column))),
            None => Expr::col((Alias::new("t"), Alias::new(&src.value_column))),
        };
        let value = match &c.read_type {
            ReadType::Data(DataType::Custom(_)) => value.cast_as(Alias::new("text")),
            _ => value,
        };
        let mut q = Query::select();
        q.expr_as(
            Expr::cust(format!("lower(t.\"{valid}\")")),
            Alias::new("lo"),
        )
        .expr_as(
            Expr::cust(format!("upper(t.\"{valid}\")")),
            Alias::new("hi"),
        )
        .expr_as(value, Alias::new("v"))
        .from_as(table(&self.entity, &src.table), Alias::new("t"))
        .and_where(Expr::col((Alias::new("t"), Alias::new(&src.key_column))).eq(id))
        .order_by_expr(
            Expr::cust(format!("lower(t.\"{valid}\")")),
            sea_orm::Order::Asc,
        );
        if let Some(k) = &src.knot {
            q.join_as(
                sea_orm::JoinType::LeftJoin,
                table(&self.entity, &k.table),
                Alias::new("k"),
                Expr::col((Alias::new("k"), Alias::new(&k.key_column)))
                    .equals((Alias::new("t"), Alias::new(&src.value_column))),
            );
        }
        let (sql, values) = q.build(PostgresQueryBuilder);
        let rows = self
            .db
            .query_all_raw(stmt(sql, values))
            .await
            .map_err(|e| self.db_err(Some(&c.name), e))?;
        rows.iter()
            .map(|r| {
                Ok(Interval {
                    from: r.try_get("", "lo")?,
                    to: r.try_get::<Option<Instant>>("", "hi")?,
                    value: decode_value(r, "v", &c.read_type)?,
                })
            })
            .collect::<Result<_, DbErr>>()
            .map_err(|e| self.db_err(Some(&c.name), e))
    }

    async fn run_op(&self, c: &ReadColumn, id: i64, op: &Op<Value>) -> Result<(), WriteError> {
        let s = self.entity.surface;
        let src = &c.source;
        let valid = &s.valid_time_column;
        let key = Expr::col(Alias::new(&src.key_column)).eq(id);
        let at = |t: Instant| Expr::cust(format!("lower(\"{valid}\")")).eq(t);
        let (sql, values) = match op {
            Op::Delete { from } => Query::delete()
                .from_table(table(&self.entity, &src.table))
                .and_where(key)
                .and_where(at(*from))
                .build(PostgresQueryBuilder),
            Op::SetEnd { from, to } => Query::update()
                .table(table(&self.entity, &src.table))
                .value(
                    Alias::new(valid),
                    Func::cust(Alias::new("tstzrange"))
                        .arg(Expr::cust(format!("lower(\"{valid}\")")))
                        .arg(Expr::val(sea_orm::Value::from(*to))),
                )
                .and_where(key)
                .and_where(at(*from))
                .build(PostgresQueryBuilder),
            Op::Insert(i) => Query::insert()
                .into_table(table(&self.entity, &src.table))
                .columns([
                    Alias::new(&src.key_column),
                    Alias::new(&src.value_column),
                    Alias::new(valid),
                ])
                .values_panic([
                    Expr::val(id),
                    self.bound(c, &i.value),
                    Func::cust(Alias::new("tstzrange"))
                        .arg(Expr::val(i.from))
                        .arg(Expr::val(sea_orm::Value::from(i.to)))
                        .into(),
                ])
                .build(PostgresQueryBuilder),
        };
        self.exec(Some(&c.name), sql, values).await.map(|_| ())
    }

    /// Set or clear one field from `at`. Returns whether anything was written.
    async fn set_field(
        &self,
        c: &ReadColumn,
        id: i64,
        at: Instant,
        value: Option<&Value>,
    ) -> Result<bool, WriteError> {
        if c.source.historized {
            let history = self.history(c, id).await?;
            let ops = history::plan_set(&history, at, value);
            for op in &ops {
                self.run_op(c, id, op).await?;
            }
            return Ok(!ops.is_empty());
        }

        // A static field is written once.
        let current = self.history_static(c, id).await?;
        match (current, value) {
            (None, None) => Ok(false),
            (None, Some(v)) => {
                let (sql, values) = Query::insert()
                    .into_table(table(&self.entity, &c.source.table))
                    .columns([
                        Alias::new(&c.source.key_column),
                        Alias::new(&c.source.value_column),
                    ])
                    .values_panic([Expr::val(id), self.bound(c, v)])
                    .build(PostgresQueryBuilder);
                self.exec(Some(&c.name), sql, values).await?;
                Ok(true)
            }
            (Some(cur), Some(v)) if &cur == v => Ok(false),
            (Some(cur), v) => Err(WriteError::StaticChange {
                entity: self.name(),
                field: c.name.clone(),
                current: display(Some(&cur)),
                attempted: display(v),
            }),
        }
    }

    async fn history_static(&self, c: &ReadColumn, id: i64) -> Result<Option<Value>, WriteError> {
        let src = &c.source;
        let value = match &src.knot {
            Some(k) => Expr::col((Alias::new("k"), Alias::new(&k.value_column))),
            None => Expr::col((Alias::new("t"), Alias::new(&src.value_column))),
        };
        let value = match &c.read_type {
            ReadType::Data(DataType::Custom(_)) => value.cast_as(Alias::new("text")),
            _ => value,
        };
        let mut q = Query::select();
        q.expr_as(value, Alias::new("v"))
            .from_as(table(&self.entity, &src.table), Alias::new("t"))
            .and_where(Expr::col((Alias::new("t"), Alias::new(&src.key_column))).eq(id));
        if let Some(k) = &src.knot {
            q.join_as(
                sea_orm::JoinType::LeftJoin,
                table(&self.entity, &k.table),
                Alias::new("k"),
                Expr::col((Alias::new("k"), Alias::new(&k.key_column)))
                    .equals((Alias::new("t"), Alias::new(&src.value_column))),
            );
        }
        let (sql, values) = q.build(PostgresQueryBuilder);
        let row = self
            .db
            .query_one_raw(stmt(sql, values))
            .await
            .map_err(|e| self.db_err(Some(&c.name), e))?;
        row.map(|r| decode_value(&r, "v", &c.read_type))
            .transpose()
            .map_err(|e| self.db_err(Some(&c.name), e))
    }
}

/// Look a field up and check a value for it. `None` means clear.
fn resolve<'c>(
    entity: &Entity<'c>,
    field: &str,
    value: Option<&Value>,
) -> Result<(&'c ReadColumn, Option<Value>), WriteError> {
    if field == ID_FIELD {
        return Err(WriteError::KeyIsGenerated {
            entity: entity.name().to_owned(),
        });
    }
    let c = entity
        .surface
        .columns
        .iter()
        .find(|c| c.name == field)
        .ok_or_else(|| ReadError::UnknownField {
            entity: entity.name().to_owned(),
            field: field.to_owned(),
            known: entity.known_fields(),
        })?;
    let value = match value {
        None | Some(Value::Null) => None,
        Some(v) => Some(coerce_column(entity, field, c, v)?),
    };
    Ok((c, value))
}

/// Run `f` in a transaction (a savepoint if `db` already is one).
pub(crate) async fn in_transaction<C, T, F>(name: &str, db: &C, f: F) -> Result<T, WriteError>
where
    C: ConnectionTrait + TransactionTrait,
    F: AsyncFnOnce(&C::Transaction) -> Result<T, WriteError>,
{
    let wrap = |source| WriteError::Database {
        entity: name.to_owned(),
        source,
    };
    let tx = db.begin().await.map_err(wrap)?;
    match f(&tx).await {
        Ok(v) => {
            tx.commit().await.map_err(wrap)?;
            Ok(v)
        }
        Err(e) => {
            // The original error matters more than a failed rollback.
            let _ = tx.rollback().await;
            Err(e)
        }
    }
}

/// Create an instance with initial values. See [`Entity::insert`].
#[derive(Clone, Debug)]
pub struct Insert<'c> {
    entity: Entity<'c>,
    sets: Vec<(String, Value)>,
    valid_from: Option<Instant>,
}

impl<'c> Insert<'c> {
    pub(crate) fn new(entity: Entity<'c>) -> Self {
        Self {
            entity,
            sets: Vec::new(),
            valid_from: None,
        }
    }

    /// Give a field its first value. A `Null` value is the same as not setting it.
    #[must_use]
    pub fn set(mut self, field: &str, value: impl Into<Value>) -> Self {
        self.sets.retain(|(f, _)| f != field);
        self.sets.push((field.to_owned(), value.into()));
        self
    }

    /// The instant the values start to hold (default: now). Static fields ignore it.
    #[must_use]
    pub fn valid_from(mut self, at: Instant) -> Self {
        self.valid_from = Some(to_micros(at));
        self
    }

    /// Insert the anchor row and a row per given field in one transaction. Returns the key.
    pub async fn exec(
        &self,
        db: &(impl ConnectionTrait + TransactionTrait),
    ) -> Result<i64, WriteError> {
        let mut resolved = Vec::new();
        for (field, v) in &self.sets {
            let (c, v) = resolve(&self.entity, field, Some(v))?;
            if let Some(v) = v {
                resolved.push((c, v));
            }
        }
        let missing: Vec<String> = self
            .entity
            .surface
            .columns
            .iter()
            .filter(|c| c.required && !resolved.iter().any(|(r, _)| std::ptr::eq(*r, *c)))
            .map(|c| c.name.clone())
            .collect();
        if !missing.is_empty() {
            return Err(WriteError::MissingRequired {
                entity: self.entity.name().to_owned(),
                fields: missing,
            });
        }
        let at = self.valid_from.unwrap_or_else(now);
        in_transaction(self.entity.name(), db, async |tx| {
            let ctx = Ctx {
                entity: self.entity,
                db: tx,
            };
            let s = ctx.entity.surface;
            let (sql, values) = Query::insert()
                .into_table(table(&ctx.entity, &s.anchor_table))
                .or_default_values()
                .returning_col(Alias::new(&s.key_column))
                .build(PostgresQueryBuilder);
            let row = tx
                .query_one_raw(stmt(sql, values))
                .await
                .map_err(|e| ctx.db_err(None, e))?
                .ok_or_else(|| {
                    ctx.db_err(None, DbErr::Custom("the insert returned no key".into()))
                })?;
            let id: i64 = row
                .try_get("", &s.key_column)
                .map_err(|e| ctx.db_err(None, e))?;
            for (c, v) in &resolved {
                ctx.set_field(c, id, at, Some(v)).await?;
            }
            Ok(id)
        })
        .await
    }
}

/// Change fields of an instance. See [`Entity::update`].
#[derive(Clone, Debug)]
pub struct Update<'c> {
    entity: Entity<'c>,
    id: i64,
    changes: Vec<(String, Option<Value>)>,
    valid_from: Option<Instant>,
}

impl<'c> Update<'c> {
    pub(crate) fn new(entity: Entity<'c>, id: i64) -> Self {
        Self {
            entity,
            id,
            changes: Vec::new(),
            valid_from: None,
        }
    }

    /// Set a field. A `Null` value clears it. A field you do not mention is left alone.
    #[must_use]
    pub fn set(mut self, field: &str, value: impl Into<Value>) -> Self {
        let v = value.into();
        self.changes.retain(|(f, _)| f != field);
        self.changes
            .push((field.to_owned(), (!v.is_null()).then_some(v)));
        self
    }

    /// Remove a field's value from the start instant on.
    #[must_use]
    pub fn clear(mut self, field: &str) -> Self {
        self.changes.retain(|(f, _)| f != field);
        self.changes.push((field.to_owned(), None));
        self
    }

    /// The instant the new values start to hold (default: now). It may lie in the past or
    /// between existing intervals, see [`history`](crate::history) for the rules.
    #[must_use]
    pub fn valid_from(mut self, at: Instant) -> Self {
        self.valid_from = Some(to_micros(at));
        self
    }

    /// Apply the changes in one transaction. Only fields whose value differs are written.
    pub async fn exec(
        &self,
        db: &(impl ConnectionTrait + TransactionTrait),
    ) -> Result<WriteReport, WriteError> {
        let mut resolved = Vec::new();
        for (field, v) in &self.changes {
            let (c, v) = resolve(&self.entity, field, v.as_ref())?;
            if v.is_none() && c.required {
                return Err(WriteError::ClearRequired {
                    entity: self.entity.name().to_owned(),
                    field: field.clone(),
                });
            }
            resolved.push((c, v));
        }
        let at = self.valid_from.unwrap_or_else(now);
        in_transaction(self.entity.name(), db, async |tx| {
            let ctx = Ctx {
                entity: self.entity,
                db: tx,
            };
            ctx.lock(self.id).await?;
            let mut report = WriteReport::default();
            for (c, v) in &resolved {
                if ctx.set_field(c, self.id, at, v.as_ref()).await? {
                    report.written.push(c.name.clone());
                } else {
                    report.unchanged.push(c.name.clone());
                }
            }
            Ok(report)
        })
        .await
    }
}

/// End an instance's history. See [`Entity::close`].
///
/// Every historized field stops holding from the instant on. The instance, its static fields
/// and everything before the instant stay, so `as_of` queries before it still work.
#[derive(Clone, Debug)]
pub struct Close<'c> {
    entity: Entity<'c>,
    id: i64,
    valid_from: Option<Instant>,
}

impl<'c> Close<'c> {
    pub(crate) fn new(entity: Entity<'c>, id: i64) -> Self {
        Self {
            entity,
            id,
            valid_from: None,
        }
    }

    /// The instant history ends (default: now).
    #[must_use]
    pub fn valid_from(mut self, at: Instant) -> Self {
        self.valid_from = Some(to_micros(at));
        self
    }

    /// Clear every historized field from the instant on, in one transaction.
    pub async fn exec(
        &self,
        db: &(impl ConnectionTrait + TransactionTrait),
    ) -> Result<WriteReport, WriteError> {
        let at = self.valid_from.unwrap_or_else(now);
        in_transaction(self.entity.name(), db, async |tx| {
            let ctx = Ctx {
                entity: self.entity,
                db: tx,
            };
            ctx.lock(self.id).await?;
            let mut report = WriteReport::default();
            for c in self
                .entity
                .surface
                .columns
                .iter()
                .filter(|c| c.source.historized)
            {
                if ctx.set_field(c, self.id, at, None).await? {
                    report.written.push(c.name.clone());
                } else {
                    report.unchanged.push(c.name.clone());
                }
            }
            Ok(report)
        })
        .await
    }
}

/// Physically remove an instance and its history. See [`Entity::purge`].
///
/// Deletes the anchor row and every attribute and tie row that refers to it, including ties
/// where it is the partner of other instances. It cannot be undone. Use [`Close`] to end an
/// instance and keep its history.
#[derive(Clone, Debug)]
pub struct Purge<'c> {
    entity: Entity<'c>,
    id: i64,
}

impl<'c> Purge<'c> {
    pub(crate) fn new(entity: Entity<'c>, id: i64) -> Self {
        Self { entity, id }
    }

    /// Delete everything about the instance in one transaction.
    pub async fn exec(
        &self,
        db: &(impl ConnectionTrait + TransactionTrait),
    ) -> Result<PurgeReport, WriteError> {
        in_transaction(self.entity.name(), db, async |tx| {
            let ctx = Ctx {
                entity: self.entity,
                db: tx,
            };
            ctx.lock(self.id).await?;
            let s = self.entity.surface;
            let mut rows = 0;
            for t in &self.entity.catalog().plan().tables {
                if !matches!(t.kind, TableKind::Attribute | TableKind::Tie) {
                    continue;
                }
                for fk in t.foreign_keys.iter().filter(|f| f.table == s.anchor_table) {
                    let (sql, values) = Query::delete()
                        .from_table(table(&self.entity, &t.name))
                        .and_where(Expr::col(Alias::new(&fk.column)).eq(self.id))
                        .build(PostgresQueryBuilder);
                    rows += ctx.exec(None, sql, values).await?;
                }
            }
            let (sql, values) = Query::delete()
                .from_table(table(&self.entity, &s.anchor_table))
                .and_where(Expr::col(Alias::new(&s.key_column)).eq(self.id))
                .build(PostgresQueryBuilder);
            ctx.exec(None, sql, values).await?;
            Ok(PurgeReport { rows })
        })
        .await
    }
}
