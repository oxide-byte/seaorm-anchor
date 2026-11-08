//! Ties: reading links, and linking and unlinking with history.
//!
//! A tie row is identified by its identifier roles. The other roles are its value, so linking
//! a vessel to a new harbour replaces the vessel's home port from that instant on. A
//! historized tie follows the same interval rules as an attribute (see [`history`](crate::history)),
//! a static tie is written once.
use crate::catalog::Catalog;
use crate::coerce::coerce_key;
use crate::error::{ReadError, WriteError};
use crate::history::{self, Instant, Interval, Op, to_micros};
use crate::value::Value;
use crate::write::{in_transaction, now, sqlstate, stmt};
use sea_orm::sea_query::{Alias, Cond, Expr, ExprTrait, Func, PostgresQueryBuilder, Query};
use sea_orm::{ConnectionTrait, DbErr, RuntimeErr, TransactionTrait};
use seaorm_anchor_model::RoleTarget;
use seaorm_anchor_postgres::TieSurface;

/// A tie of the model. Get one with [`Catalog::tie`].
#[derive(Clone, Copy, Debug)]
pub struct Tie<'c> {
    catalog: &'c Catalog,
    pub(crate) surface: &'c TieSurface,
}

/// A role of a tie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleInfo<'c> {
    /// Role name, used with [`Link::role`]. It is the role's explicit name, or the snake_case
    /// descriptor of the anchor or knot that plays it.
    pub name: &'c str,
    /// Whether the role is part of the tie's identifier.
    pub identifier: bool,
    /// Whether a knot plays the role, in which case values are knot labels.
    pub is_knot: bool,
}

impl<'c> Tie<'c> {
    pub(crate) fn new(catalog: &'c Catalog, surface: &'c TieSurface) -> Self {
        Self { catalog, surface }
    }

    /// The tie descriptor as written (`isHomePortOf`).
    pub fn name(&self) -> &'c str {
        self.surface.tie.as_str()
    }

    /// Whether the tie keeps history.
    pub fn is_historized(&self) -> bool {
        self.surface.historized
    }

    /// The roles in declared order.
    pub fn roles(&self) -> Vec<RoleInfo<'c>> {
        self.surface
            .roles
            .iter()
            .map(|r| RoleInfo {
                name: &r.name,
                identifier: r.identifier,
                is_knot: matches!(r.target, RoleTarget::Knot(_)),
            })
            .collect()
    }

    /// Start linking: give a value for every role.
    pub fn link(&self) -> Link<'c> {
        Link::new(*self)
    }

    /// Start unlinking: give a value for every role. Only historized ties can be unlinked.
    pub fn unlink(&self) -> Unlink<'c> {
        Unlink::new(*self)
    }

    /// Start a query for the links of this tie.
    pub fn find(&self) -> TieQuery<'c> {
        TieQuery::new(*self)
    }

    fn schema(&self) -> &'c str {
        &self.catalog.plan().schema
    }

    fn role_index(&self, name: &str) -> Result<usize, ReadError> {
        self.surface
            .roles
            .iter()
            .position(|r| r.name == name)
            .ok_or_else(|| ReadError::UnknownRole {
                tie: self.name().to_owned(),
                role: name.to_owned(),
                known: self.surface.roles.iter().map(|r| r.name.clone()).collect(),
            })
    }

    /// The form a role value is stored in: an anchor key, or a knot key for a label.
    fn stored(&self, idx: usize, v: &Value) -> Result<Value, ReadError> {
        let role = &self.surface.roles[idx];
        if v.is_null() {
            return Err(ReadError::TypeMismatch {
                entity: self.name().to_owned(),
                field: role.name.clone(),
                expected: "a value".into(),
                found: v.type_name(),
            });
        }
        match &role.target {
            RoleTarget::Anchor(_) => coerce_key(self.name(), &role.name, v),
            RoleTarget::Knot(m) => {
                let knot = self.catalog.model().knot(m).expect("validated model");
                let Value::Text(label) = v else {
                    return Err(ReadError::TypeMismatch {
                        entity: self.name().to_owned(),
                        field: role.name.clone(),
                        expected: "a knot label (text)".into(),
                        found: v.type_name(),
                    });
                };
                knot.values
                    .iter()
                    .find(|k| &k.value == label)
                    .map(|k| Value::SmallInt(k.id))
                    .ok_or_else(|| ReadError::UnknownKnotValue {
                        entity: self.name().to_owned(),
                        field: role.name.clone(),
                        value: label.clone(),
                        allowed: knot.values.iter().map(|k| k.value.clone()).collect(),
                    })
            }
        }
    }

    /// The label a stored knot key stands for.
    fn label(&self, idx: usize, key: i16) -> Value {
        let RoleTarget::Knot(m) = &self.surface.roles[idx].target else {
            return Value::SmallInt(key);
        };
        self.catalog
            .model()
            .knot(m)
            .and_then(|k| k.values.iter().find(|v| v.id == key))
            .map_or(Value::SmallInt(key), |v| Value::Text(v.value.clone()))
    }
}

/// Role values given by name.
#[derive(Clone, Debug)]
struct Given<'c> {
    tie: Tie<'c>,
    roles: Vec<(String, Value)>,
}

impl Given<'_> {
    fn set(&mut self, role: &str, value: Value) {
        self.roles.retain(|(r, _)| r != role);
        self.roles.push((role.to_owned(), value));
    }

    /// Stored values for every role in role order. Every role must be given.
    fn resolve_all(&self) -> Result<Vec<Value>, WriteError> {
        let mut by_role: Vec<Option<Value>> = vec![None; self.tie.surface.roles.len()];
        for (name, v) in &self.roles {
            let i = self.tie.role_index(name)?;
            by_role[i] = Some(self.tie.stored(i, v)?);
        }
        let missing: Vec<String> = by_role
            .iter()
            .zip(&self.tie.surface.roles)
            .filter(|(v, _)| v.is_none())
            .map(|(_, r)| r.name.clone())
            .collect();
        if !missing.is_empty() {
            return Err(WriteError::MissingRole {
                tie: self.tie.name().to_owned(),
                roles: missing,
            });
        }
        Ok(by_role.into_iter().flatten().collect())
    }
}

fn constraint(err: &DbErr) -> Option<String> {
    match err {
        DbErr::Exec(RuntimeErr::SqlxError(e)) | DbErr::Query(RuntimeErr::SqlxError(e)) => e
            .as_database_error()
            .and_then(|d| d.constraint().map(str::to_owned)),
        _ => None,
    }
}

struct Ctx<'a, 'c, C> {
    tie: Tie<'c>,
    db: &'a C,
}

impl<C: ConnectionTrait> Ctx<'_, '_, C> {
    fn s(&self) -> &TieSurface {
        self.tie.surface
    }

    fn table(&self) -> (Alias, Alias) {
        (Alias::new(self.tie.schema()), Alias::new(&self.s().table))
    }

    fn db_err(&self, source: DbErr) -> WriteError {
        let entity = self.tie.name().to_owned();
        match sqlstate(&source).as_deref() {
            Some("23503") => {
                let c = constraint(&source).unwrap_or_default();
                let role = self
                    .s()
                    .roles
                    .iter()
                    .find(|r| c.ends_with(&r.column))
                    .map_or("a role", |r| r.name.as_str());
                WriteError::ReferenceNotFound {
                    entity,
                    field: role.to_owned(),
                }
            }
            Some("23P01" | "23505") => WriteError::Conflict {
                entity,
                field: "link".into(),
            },
            _ => WriteError::Database { entity, source },
        }
    }

    fn identifier_columns(&self) -> impl Iterator<Item = usize> {
        self.s()
            .roles
            .iter()
            .enumerate()
            .filter(|(_, r)| r.identifier)
            .map(|(i, _)| i)
    }

    fn value_columns(&self) -> impl Iterator<Item = usize> {
        self.s()
            .roles
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.identifier)
            .map(|(i, _)| i)
    }

    fn key_condition(&self, vals: &[Value]) -> Cond {
        self.identifier_columns().fold(Cond::all(), |c, i| {
            c.add(Expr::col(Alias::new(&self.s().roles[i].column)).eq(vals[i].to_sea()))
        })
    }

    fn value_part(&self, vals: &[Value]) -> Vec<Value> {
        self.value_columns().map(|i| vals[i].clone()).collect()
    }

    /// Lock the first identifier anchor, so writers of one tie row take turns.
    async fn lock(&self, vals: &[Value]) -> Result<(), WriteError> {
        let (i, role) = self
            .s()
            .roles
            .iter()
            .enumerate()
            .find(|(_, r)| r.identifier && matches!(r.target, RoleTarget::Anchor(_)))
            .expect("a validated tie has an anchor identifier");
        let RoleTarget::Anchor(m) = &role.target else {
            unreachable!()
        };
        let reads = &self.tie.catalog.plan().reads;
        let surface = reads
            .iter()
            .find(|r| &r.anchor == m)
            .expect("every anchor has a read surface");
        let (sql, values) = Query::select()
            .column(Alias::new(&surface.key_column))
            .from((
                Alias::new(self.tie.schema()),
                Alias::new(&surface.anchor_table),
            ))
            .and_where(Expr::col(Alias::new(&surface.key_column)).eq(vals[i].to_sea()))
            .lock_exclusive()
            .build(PostgresQueryBuilder);
        let row = self
            .db
            .query_one_raw(stmt(sql, values))
            .await
            .map_err(|e| self.db_err(e))?;
        row.map(|_| ())
            .ok_or_else(|| WriteError::ReferenceNotFound {
                entity: self.tie.name().to_owned(),
                field: role.name.clone(),
            })
    }

    fn decode_value(&self, r: &sea_orm::QueryResult, i: usize) -> Result<Value, DbErr> {
        let col = &self.s().roles[i].column;
        Ok(match self.s().roles[i].target {
            RoleTarget::Anchor(_) => Value::BigInt(r.try_get("", col)?),
            RoleTarget::Knot(_) => Value::SmallInt(r.try_get("", col)?),
        })
    }

    async fn history(&self, vals: &[Value]) -> Result<Vec<Interval<Vec<Value>>>, WriteError> {
        let valid = &self.s().valid_time_column;
        let mut q = Query::select();
        q.expr_as(
            Expr::cust(format!("lower(\"{valid}\")")),
            Alias::new("__lo"),
        )
        .expr_as(
            Expr::cust(format!("upper(\"{valid}\")")),
            Alias::new("__hi"),
        )
        .from(self.table())
        .cond_where(self.key_condition(vals))
        .order_by_expr(
            Expr::cust(format!("lower(\"{valid}\")")),
            sea_orm::Order::Asc,
        );
        for i in self.value_columns() {
            q.column(Alias::new(&self.s().roles[i].column));
        }
        let (sql, values) = q.build(PostgresQueryBuilder);
        let rows = self
            .db
            .query_all_raw(stmt(sql, values))
            .await
            .map_err(|e| self.db_err(e))?;
        rows.iter()
            .map(|r| {
                Ok(Interval {
                    from: r.try_get("", "__lo")?,
                    to: r.try_get::<Option<Instant>>("", "__hi")?,
                    value: self
                        .value_columns()
                        .map(|i| self.decode_value(r, i))
                        .collect::<Result<_, DbErr>>()?,
                })
            })
            .collect::<Result<_, DbErr>>()
            .map_err(|e| self.db_err(e))
    }

    async fn run_op(&self, vals: &[Value], op: &Op<Vec<Value>>) -> Result<(), WriteError> {
        let valid = &self.s().valid_time_column;
        let at = |t: Instant| Expr::cust(format!("lower(\"{valid}\")")).eq(t);
        let (sql, values) = match op {
            Op::Delete { from } => Query::delete()
                .from_table(self.table())
                .cond_where(self.key_condition(vals))
                .and_where(at(*from))
                .build(PostgresQueryBuilder),
            Op::SetEnd { from, to } => Query::update()
                .table(self.table())
                .value(
                    Alias::new(valid),
                    Func::cust(Alias::new("tstzrange"))
                        .arg(Expr::cust(format!("lower(\"{valid}\")")))
                        .arg(Expr::val(sea_orm::Value::from(*to))),
                )
                .cond_where(self.key_condition(vals))
                .and_where(at(*from))
                .build(PostgresQueryBuilder),
            Op::Insert(i) => {
                let ids: Vec<usize> = self.identifier_columns().collect();
                let rest: Vec<usize> = self.value_columns().collect();
                let columns: Vec<Alias> = ids
                    .iter()
                    .map(|&n| Alias::new(&self.s().roles[n].column))
                    .chain(rest.iter().map(|&n| Alias::new(&self.s().roles[n].column)))
                    .chain([Alias::new(valid)])
                    .collect();
                let mut exprs: Vec<Expr> =
                    ids.iter().map(|&n| Expr::val(vals[n].to_sea())).collect();
                exprs.extend(i.value.iter().map(|v| Expr::val(v.to_sea())));
                exprs.push(
                    Func::cust(Alias::new("tstzrange"))
                        .arg(Expr::val(i.from))
                        .arg(Expr::val(sea_orm::Value::from(i.to)))
                        .into(),
                );
                Query::insert()
                    .into_table(self.table())
                    .columns(columns)
                    .values_panic(exprs)
                    .build(PostgresQueryBuilder)
            }
        };
        self.db
            .execute_raw(stmt(sql, values))
            .await
            .map(|_| ())
            .map_err(|e| self.db_err(e))
    }

    /// The stored value part for an identifier tuple of a static tie, if the row exists.
    async fn existing(&self, vals: &[Value]) -> Result<Option<Vec<Value>>, WriteError> {
        let mut q = Query::select();
        q.from(self.table()).cond_where(self.key_condition(vals));
        let ids: Vec<usize> = self.identifier_columns().collect();
        for &i in ids
            .iter()
            .chain(self.value_columns().collect::<Vec<_>>().iter())
        {
            q.column(Alias::new(&self.s().roles[i].column));
        }
        let (sql, values) = q.build(PostgresQueryBuilder);
        let row = self
            .db
            .query_one_raw(stmt(sql, values))
            .await
            .map_err(|e| self.db_err(e))?;
        row.map(|r| {
            self.value_columns()
                .map(|i| self.decode_value(&r, i))
                .collect::<Result<Vec<_>, DbErr>>()
        })
        .transpose()
        .map_err(|e| self.db_err(e))
    }
}

/// Create or change a link. See [`Tie::link`].
#[derive(Clone, Debug)]
pub struct Link<'c> {
    given: Given<'c>,
    valid_from: Option<Instant>,
}

impl<'c> Link<'c> {
    fn new(tie: Tie<'c>) -> Self {
        Self {
            given: Given {
                tie,
                roles: Vec::new(),
            },
            valid_from: None,
        }
    }

    /// Give a role its value: an anchor key, or a knot label.
    #[must_use]
    pub fn role(mut self, role: &str, value: impl Into<Value>) -> Self {
        self.given.set(role, value.into());
        self
    }

    /// The instant the link starts to hold (default: now). Static ties ignore it.
    #[must_use]
    pub fn valid_from(mut self, at: Instant) -> Self {
        self.valid_from = Some(to_micros(at));
        self
    }

    /// Link in one transaction. Returns whether anything changed: linking what already holds
    /// is a no-op. A historized link replaces the other roles' values for the same
    /// identifier from the start instant on.
    pub async fn exec(
        &self,
        db: &(impl ConnectionTrait + TransactionTrait),
    ) -> Result<bool, WriteError> {
        let tie = self.given.tie;
        let vals = self.given.resolve_all()?;
        let at = self.valid_from.unwrap_or_else(now);
        in_transaction(tie.name(), db, async |tx| {
            let ctx = Ctx { tie, db: tx };
            ctx.lock(&vals).await?;
            let value = ctx.value_part(&vals);
            if tie.is_historized() {
                let h = ctx.history(&vals).await?;
                let ops = history::plan_set(&h, at, Some(&value));
                for op in &ops {
                    ctx.run_op(&vals, op).await?;
                }
                return Ok(!ops.is_empty());
            }
            match ctx.existing(&vals).await? {
                Some(current) if current == value => Ok(false),
                Some(_) => Err(WriteError::StaticTie {
                    tie: tie.name().to_owned(),
                }),
                None => {
                    let columns: Vec<Alias> = ctx
                        .identifier_columns()
                        .chain(ctx.value_columns())
                        .map(|n| Alias::new(&tie.surface.roles[n].column))
                        .collect();
                    let exprs: Vec<Expr> = ctx
                        .identifier_columns()
                        .chain(ctx.value_columns())
                        .map(|n| Expr::val(vals[n].to_sea()))
                        .collect();
                    let (sql, values) = Query::insert()
                        .into_table(ctx.table())
                        .columns(columns)
                        .values_panic(exprs)
                        .build(PostgresQueryBuilder);
                    tx.execute_raw(stmt(sql, values))
                        .await
                        .map_err(|e| ctx.db_err(e))?;
                    Ok(true)
                }
            }
        })
        .await
    }
}

/// End a link. See [`Tie::unlink`].
#[derive(Clone, Debug)]
pub struct Unlink<'c> {
    given: Given<'c>,
    valid_from: Option<Instant>,
}

impl<'c> Unlink<'c> {
    fn new(tie: Tie<'c>) -> Self {
        Self {
            given: Given {
                tie,
                roles: Vec::new(),
            },
            valid_from: None,
        }
    }

    /// Give a role its value, as for [`Link::role`].
    #[must_use]
    pub fn role(mut self, role: &str, value: impl Into<Value>) -> Self {
        self.given.set(role, value.into());
        self
    }

    /// The instant the link stops holding (default: now).
    #[must_use]
    pub fn valid_from(mut self, at: Instant) -> Self {
        self.valid_from = Some(to_micros(at));
        self
    }

    /// End the link in one transaction. Returns whether anything changed. If nothing is
    /// linked for the identifier at that instant, nothing happens. If it is linked to
    /// different partners, that is [`WriteError::NotLinked`].
    pub async fn exec(
        &self,
        db: &(impl ConnectionTrait + TransactionTrait),
    ) -> Result<bool, WriteError> {
        let tie = self.given.tie;
        let vals = self.given.resolve_all()?;
        if !tie.is_historized() {
            return Err(WriteError::StaticTie {
                tie: tie.name().to_owned(),
            });
        }
        let at = self.valid_from.unwrap_or_else(now);
        in_transaction(tie.name(), db, async |tx| {
            let ctx = Ctx { tie, db: tx };
            ctx.lock(&vals).await?;
            let value = ctx.value_part(&vals);
            let h = ctx.history(&vals).await?;
            match h.iter().find(|i| i.contains(at)) {
                None => Ok(false),
                Some(c) if c.value != value => Err(WriteError::NotLinked {
                    tie: tie.name().to_owned(),
                    detail: "the identifier is linked to a different partner then".into(),
                }),
                Some(_) => {
                    for op in &history::plan_set(&h, at, None) {
                        ctx.run_op(&vals, op).await?;
                    }
                    Ok(true)
                }
            }
        })
        .await
    }
}

/// One link: the role values, and for a historized tie the interval it holds in.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkRow {
    /// `(role, value)` in role order. Knot roles hold the label.
    pub roles: Vec<(String, Value)>,
    /// Start of the interval, `None` for a static tie.
    pub from: Option<Instant>,
    /// End of the interval, `None` if open or static.
    pub to: Option<Instant>,
}

impl LinkRow {
    /// The value of a role.
    pub fn get(&self, role: &str) -> Option<&Value> {
        self.roles.iter().find(|(r, _)| r == role).map(|(_, v)| v)
    }
}

#[derive(Clone, Copy, Debug)]
enum When {
    Latest,
    At(Instant),
    History,
}

/// A query for the links of a tie. See [`Tie::find`].
#[derive(Clone, Debug)]
pub struct TieQuery<'c> {
    tie: Tie<'c>,
    filters: Vec<(String, Value)>,
    when: When,
}

impl<'c> TieQuery<'c> {
    fn new(tie: Tie<'c>) -> Self {
        Self {
            tie,
            filters: Vec::new(),
            when: When::Latest,
        }
    }

    /// Keep links where the role has this value (an anchor key, or a knot label).
    #[must_use]
    pub fn role(mut self, role: &str, value: impl Into<Value>) -> Self {
        self.filters.push((role.to_owned(), value.into()));
        self
    }

    /// The links that held at this instant instead of the current ones.
    #[must_use]
    pub fn linked_at(mut self, at: Instant) -> Self {
        self.when = When::At(to_micros(at));
        self
    }

    /// Every interval, oldest first, instead of only the current links.
    #[must_use]
    pub fn history(mut self) -> Self {
        self.when = When::History;
        self
    }

    /// Run the query. Static ties have no intervals, so the time options do not apply.
    pub async fn all(&self, db: &impl ConnectionTrait) -> Result<Vec<LinkRow>, ReadError> {
        let s = self.tie.surface;
        let valid = &s.valid_time_column;
        let mut q = Query::select();
        q.from((Alias::new(self.tie.schema()), Alias::new(&s.table)));
        for r in &s.roles {
            q.column(Alias::new(&r.column));
        }
        if s.historized {
            q.expr_as(
                Expr::cust(format!("lower(\"{valid}\")")),
                Alias::new("__lo"),
            )
            .expr_as(
                Expr::cust(format!("upper(\"{valid}\")")),
                Alias::new("__hi"),
            );
            match self.when {
                When::Latest => {
                    q.and_where(Expr::cust(format!("upper_inf(\"{valid}\")")));
                }
                When::At(t) => {
                    q.and_where(Expr::cust_with_expr(
                        format!("\"{valid}\" @> $1"),
                        Expr::val(t),
                    ));
                }
                When::History => {}
            }
        }
        for (role, v) in &self.filters {
            let i = self.tie.role_index(role)?;
            let stored = self.tie.stored(i, v)?;
            q.and_where(Expr::col(Alias::new(&s.roles[i].column)).eq(stored.to_sea()));
        }
        for r in &s.roles {
            q.order_by(Alias::new(&r.column), sea_orm::Order::Asc);
        }
        if s.historized {
            q.order_by_expr(
                Expr::cust(format!("lower(\"{valid}\")")),
                sea_orm::Order::Asc,
            );
        }
        let (sql, values) = q.build(PostgresQueryBuilder);
        let fail = |source| ReadError::Database {
            entity: self.tie.name().to_owned(),
            source,
        };
        let rows = db.query_all_raw(stmt(sql, values)).await.map_err(fail)?;
        rows.iter()
            .map(|r| {
                let mut roles = Vec::new();
                for (i, role) in s.roles.iter().enumerate() {
                    let v = match role.target {
                        RoleTarget::Anchor(_) => {
                            Value::BigInt(r.try_get("", &role.column).map_err(fail)?)
                        }
                        RoleTarget::Knot(_) => self
                            .tie
                            .label(i, r.try_get("", &role.column).map_err(fail)?),
                    };
                    roles.push((role.name.clone(), v));
                }
                let (from, to) = if s.historized {
                    (
                        Some(r.try_get("", "__lo").map_err(fail)?),
                        r.try_get::<Option<Instant>>("", "__hi").map_err(fail)?,
                    )
                } else {
                    (None, None)
                };
                Ok(LinkRow { roles, from, to })
            })
            .collect()
    }
}
