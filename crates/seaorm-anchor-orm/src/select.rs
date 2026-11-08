use crate::catalog::{Entity, ID_FIELD};
use crate::coerce::{coerce_column, coerce_key};
use crate::error::ReadError;
use crate::filter::{Filter, Op};
use crate::row::{FromRow, Row};
use crate::value::Value;
use sea_orm::sea_query::{
    Alias, Cond, Expr, ExprTrait, Order, PostgresQueryBuilder, Query, SelectStatement, SimpleExpr,
};
use sea_orm::{ConnectionTrait, DatabaseBackend, JoinType, QueryResult, Statement};
use seaorm_anchor_model::DataType;
use seaorm_anchor_postgres::{ReadColumn, ReadType};
use std::collections::BTreeSet;

const OWNER_ALIAS: &str = "__owner";

/// A read of one entity: which fields, which instances, in which order.
///
/// Only the attribute tables behind the selected, filtered and ordered fields are joined.
/// Build one with [`Entity::find`].
#[derive(Clone, Debug)]
pub struct Select<'c> {
    entity: Entity<'c>,
    fields: Option<Vec<String>>,
    filter: Option<Filter>,
    order: Vec<(String, Order)>,
    limit: Option<u64>,
    offset: Option<u64>,
    related: Option<RelatedScope>,
    linked: Linked,
}

/// Which instances own the ties a related query follows.
#[derive(Clone, Debug)]
pub(crate) enum Owners {
    One(i64),
    Many(Vec<i64>),
}

/// Restricts a query to instances linked, through one tie, to given owners.
#[derive(Clone, Debug)]
pub(crate) struct RelatedScope {
    pub table: String,
    pub owner_column: String,
    pub partner_column: String,
    pub historized: bool,
    pub valid_column: String,
    pub owners: Owners,
}

/// Which links of a historized tie a related query follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Linked {
    Latest,
    At(crate::history::Instant),
}

/// The type a field has, for checking values.
#[derive(Clone, Copy)]
enum Kind<'a> {
    Key,
    Column(&'a ReadColumn),
}

impl<'c> Select<'c> {
    pub(crate) fn new(entity: Entity<'c>) -> Self {
        Self {
            entity,
            fields: None,
            filter: None,
            order: Vec::new(),
            limit: None,
            offset: None,
            related: None,
            linked: Linked::Latest,
        }
    }

    /// Follow the same links as `other` (current, or as of its `linked_at`).
    pub(crate) fn linked_like(mut self, other: &Select<'_>) -> Self {
        self.linked = other.linked;
        self
    }

    pub(crate) fn related(mut self, scope: RelatedScope) -> Self {
        self.related = Some(scope);
        self
    }

    /// For a related query: follow the links that held at this instant instead of the
    /// current ones. Only the tie is read as of then, the partners' own fields are current.
    /// A static tie has no history, so it ignores this.
    #[must_use]
    pub fn linked_at(mut self, at: crate::history::Instant) -> Self {
        self.linked = Linked::At(crate::history::to_micros(at));
        self
    }

    /// Select only these fields (the default is all of them).
    #[must_use]
    pub fn select<'f>(mut self, fields: impl IntoIterator<Item = &'f str>) -> Self {
        self.fields = Some(fields.into_iter().map(str::to_owned).collect());
        self
    }

    /// Keep instances matching the condition. Repeated calls combine with `and`.
    #[must_use]
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filter = Some(match self.filter.take() {
            Some(existing) => existing.and(filter),
            None => filter,
        });
        self
    }

    /// Order ascending by a field. Missing values sort last.
    #[must_use]
    pub fn order_by_asc(mut self, field: &str) -> Self {
        self.order.push((field.to_owned(), Order::Asc));
        self
    }

    /// Order descending by a field. Missing values sort first.
    #[must_use]
    pub fn order_by_desc(mut self, field: &str) -> Self {
        self.order.push((field.to_owned(), Order::Desc));
        self
    }

    /// Return at most this many instances.
    #[must_use]
    pub fn limit(mut self, n: u64) -> Self {
        self.limit = Some(n);
        self
    }

    /// Skip this many instances.
    #[must_use]
    pub fn offset(mut self, n: u64) -> Self {
        self.offset = Some(n);
        self
    }

    fn entity_name(&self) -> String {
        self.entity.name().to_owned()
    }

    fn kind(&self, field: &str) -> Result<Kind<'c>, ReadError> {
        if field == ID_FIELD {
            return Ok(Kind::Key);
        }
        self.entity
            .surface
            .columns
            .iter()
            .find(|c| c.name == field)
            .map(Kind::Column)
            .ok_or_else(|| ReadError::UnknownField {
                entity: self.entity_name(),
                field: field.to_owned(),
                known: self.entity.known_fields(),
            })
    }

    /// Fields to return, in order.
    fn selected(&self) -> Result<Vec<&'c ReadColumn>, ReadError> {
        match &self.fields {
            None => Ok(self.entity.surface.columns.iter().collect()),
            Some(names) => names
                .iter()
                .filter(|n| *n != ID_FIELD)
                .map(|n| match self.kind(n)? {
                    Kind::Column(c) => Ok(c),
                    Kind::Key => unreachable!("the key is filtered out"),
                })
                .collect(),
        }
    }

    /// Columns that need a join, in field order, without duplicates.
    fn needed(&self, selected: &[&ReadColumn]) -> Result<Vec<usize>, ReadError> {
        let mut names: Vec<&str> = selected.iter().map(|c| c.name.as_str()).collect();
        if let Some(f) = &self.filter {
            f.fields(&mut names);
        }
        names.extend(self.order.iter().map(|(n, _)| n.as_str()));
        let mut idx = BTreeSet::new();
        for n in names {
            if let Kind::Column(c) = self.kind(n)? {
                idx.insert(
                    self.entity
                        .surface
                        .columns
                        .iter()
                        .position(|x| std::ptr::eq(x, c))
                        .expect("column belongs to the surface"),
                );
            }
        }
        Ok(idx.into_iter().collect())
    }

    /// The SQL expression that holds a field's value.
    fn expr(&self, idx_of: &impl Fn(&ReadColumn) -> usize, kind: Kind<'_>) -> SimpleExpr {
        match kind {
            Kind::Key => Expr::col((Alias::new("a"), Alias::new(&self.entity.surface.key_column))),
            Kind::Column(c) => {
                let i = idx_of(c);
                let col = match &c.source.knot {
                    Some(k) => {
                        Expr::col((Alias::new(format!("k{i}")), Alias::new(&k.value_column)))
                    }
                    None => Expr::col((
                        Alias::new(format!("t{i}")),
                        Alias::new(&c.source.value_column),
                    )),
                };
                match &c.read_type {
                    ReadType::Data(DataType::Custom(_)) => col.cast_as(Alias::new("text")),
                    _ => col,
                }
            }
        }
    }

    fn build(&self) -> Result<(SelectStatement, Vec<&'c ReadColumn>), ReadError> {
        let selected = self.selected()?;
        let needed = self.needed(&selected)?;
        let surface = self.entity.surface;
        let schema = &self.entity_schema();
        let idx_of = |c: &ReadColumn| {
            surface
                .columns
                .iter()
                .position(|x| std::ptr::eq(x, c))
                .expect("column belongs to the surface")
        };

        let mut q = Query::select();
        q.from_as(
            (Alias::new(schema), Alias::new(&surface.anchor_table)),
            Alias::new("a"),
        );
        for &i in &needed {
            let c = &surface.columns[i];
            let s = &c.source;
            let mut on = Cond::all().add(
                Expr::col((Alias::new(format!("t{i}")), Alias::new(&s.key_column)))
                    .equals((Alias::new("a"), Alias::new(&surface.key_column))),
            );
            if s.historized {
                on = on.add(Expr::cust(format!(
                    "upper_inf(t{i}.{})",
                    surface.valid_time_column
                )));
            }
            q.join_as(
                JoinType::LeftJoin,
                (Alias::new(schema), Alias::new(&s.table)),
                Alias::new(format!("t{i}")),
                on,
            );
            if let Some(k) = &s.knot {
                q.join_as(
                    JoinType::LeftJoin,
                    (Alias::new(schema), Alias::new(&k.table)),
                    Alias::new(format!("k{i}")),
                    Expr::col((Alias::new(format!("k{i}")), Alias::new(&k.key_column)))
                        .equals((Alias::new(format!("t{i}")), Alias::new(&s.value_column))),
                );
            }
        }

        if let Some(scope) = &self.related {
            let rt = |c: &str| (Alias::new("rt"), Alias::new(c));
            let link_time = scope.historized.then(|| match self.linked {
                Linked::Latest => Expr::cust(format!("upper_inf(rt.\"{}\")", scope.valid_column)),
                Linked::At(t) => Expr::cust_with_expr(
                    format!("rt.\"{}\" @> $1", scope.valid_column),
                    Expr::val(t),
                ),
            });
            let tie_table = (Alias::new(schema), Alias::new(&scope.table));
            let key = Expr::col((Alias::new("a"), Alias::new(&surface.key_column)));
            match &scope.owners {
                Owners::One(id) => {
                    let mut sub = Query::select();
                    sub.column(rt(&scope.partner_column))
                        .from_as(tie_table, Alias::new("rt"))
                        .and_where(Expr::col(rt(&scope.owner_column)).eq(*id));
                    if let Some(t) = link_time {
                        sub.and_where(t);
                    }
                    q.and_where(key.in_subquery(sub));
                }
                Owners::Many(ids) => {
                    let mut on = Cond::all()
                        .add(
                            Expr::col(rt(&scope.partner_column))
                                .equals((Alias::new("a"), Alias::new(&surface.key_column))),
                        )
                        .add(Expr::col(rt(&scope.owner_column)).is_in(ids.clone()));
                    if let Some(t) = link_time {
                        on = on.add(t);
                    }
                    q.join_as(JoinType::InnerJoin, tie_table, Alias::new("rt"), on);
                    q.expr_as(Expr::col(rt(&scope.owner_column)), Alias::new(OWNER_ALIAS));
                }
            }
        }

        q.expr_as(self.expr(&idx_of, Kind::Key), Alias::new(ID_FIELD));
        for c in &selected {
            q.expr_as(self.expr(&idx_of, Kind::Column(c)), Alias::new(&c.name));
        }
        if let Some(f) = &self.filter {
            q.and_where(self.condition(&idx_of, f)?);
        }
        for (name, dir) in &self.order {
            let e = self.expr(&idx_of, self.kind(name)?);
            q.order_by_expr(e, dir.clone());
        }
        // A stable tie-breaker, so paging and `one` are deterministic.
        if !self.order.iter().any(|(n, _)| n == ID_FIELD) {
            q.order_by_expr(self.expr(&idx_of, Kind::Key), Order::Asc);
        }
        if let Some(n) = self.limit {
            q.limit(n);
        }
        if let Some(n) = self.offset {
            q.offset(n);
        }
        Ok((q, selected))
    }

    fn entity_schema(&self) -> String {
        self.entity.schema().to_owned()
    }

    fn condition(
        &self,
        idx_of: &impl Fn(&ReadColumn) -> usize,
        f: &Filter,
    ) -> Result<SimpleExpr, ReadError> {
        Ok(match f {
            Filter::Cmp(field, op, v) => {
                let kind = self.kind(field)?;
                let e = self.expr(idx_of, kind);
                let v = self.coerce(field, kind, v)?;
                match op {
                    Op::Eq => e.eq(v),
                    Op::Ne => e.ne(v),
                    Op::Lt => e.lt(v),
                    Op::Lte => e.lte(v),
                    Op::Gt => e.gt(v),
                    Op::Gte => e.gte(v),
                }
            }
            Filter::In(field, values) => {
                let kind = self.kind(field)?;
                let e = self.expr(idx_of, kind);
                let vs = values
                    .iter()
                    .map(|v| self.coerce(field, kind, v))
                    .collect::<Result<Vec<_>, _>>()?;
                if vs.is_empty() {
                    Expr::cust("false")
                } else {
                    e.is_in(vs)
                }
            }
            Filter::IsNull(field) => self.expr(idx_of, self.kind(field)?).is_null(),
            Filter::IsNotNull(field) => self.expr(idx_of, self.kind(field)?).is_not_null(),
            Filter::Like(field, pattern) => {
                let kind = self.kind(field)?;
                let text = matches!(
                    kind,
                    Kind::Column(ReadColumn {
                        read_type: ReadType::Knot(_)
                            | ReadType::Data(DataType::Text | DataType::Custom(_)),
                        ..
                    })
                );
                if !text {
                    return Err(ReadError::NotText {
                        entity: self.entity_name(),
                        field: field.clone(),
                    });
                }
                self.expr(idx_of, kind).like(pattern.clone())
            }
            Filter::And(all) => all
                .iter()
                .try_fold(Cond::all(), |c, f| Ok(c.add(self.condition(idx_of, f)?)))
                .map(Into::into)?,
            Filter::Or(any) => any
                .iter()
                .try_fold(Cond::any(), |c, f| Ok(c.add(self.condition(idx_of, f)?)))
                .map(Into::into)?,
            Filter::Not(f) => self.condition(idx_of, f)?.not(),
        })
    }

    /// Check `v` against the field's type and convert it for binding.
    fn coerce(&self, field: &str, kind: Kind<'_>, v: &Value) -> Result<sea_orm::Value, ReadError> {
        if v.is_null() {
            return Err(ReadError::NullComparison {
                entity: self.entity_name(),
                field: field.to_owned(),
            });
        }
        match kind {
            Kind::Column(c) => coerce_column(&self.entity, field, c, v),
            Kind::Key => coerce_key(&self.entity_name(), field, v),
        }
        .map(|v| v.to_sea())
    }

    /// The statement as SQL text with its parameters inlined. For logging and tests.
    pub fn sql(&self) -> Result<String, ReadError> {
        Ok(self.build()?.0.to_string(PostgresQueryBuilder))
    }

    /// How many tables the statement joins. Reading `n` fields costs at most `n` joins
    /// (two for a knotted one), however many attributes the entity has.
    pub fn join_count(&self) -> Result<usize, ReadError> {
        Ok(self.sql()?.matches(" JOIN ").count())
    }

    fn statement(&self, q: &SelectStatement) -> Statement {
        let (sql, values) = q.build(PostgresQueryBuilder);
        Statement::from_sql_and_values(DatabaseBackend::Postgres, sql, values.0)
    }

    fn db_error(&self, source: sea_orm::DbErr) -> ReadError {
        ReadError::Database {
            entity: self.entity_name(),
            source,
        }
    }

    /// Run the query and return the rows.
    pub async fn all(&self, db: &impl ConnectionTrait) -> Result<Vec<Row>, ReadError> {
        let (q, selected) = self.build()?;
        let rows = db
            .query_all_raw(self.statement(&q))
            .await
            .map_err(|e| self.db_error(e))?;
        rows.iter().map(|r| self.decode(r, &selected)).collect()
    }

    /// Run a related query that follows several owners, and return each row with its owner.
    pub(crate) async fn all_through(
        &self,
        db: &impl ConnectionTrait,
    ) -> Result<Vec<(i64, Row)>, ReadError> {
        let (q, selected) = self.build()?;
        let rows = db
            .query_all_raw(self.statement(&q))
            .await
            .map_err(|e| self.db_error(e))?;
        rows.iter()
            .map(|r| {
                let owner: i64 = r.try_get("", OWNER_ALIAS).map_err(|e| self.db_error(e))?;
                Ok((owner, self.decode(r, &selected)?))
            })
            .collect()
    }

    /// Run the query and return the first row, if any.
    pub async fn one(&self, db: &impl ConnectionTrait) -> Result<Option<Row>, ReadError> {
        Ok(self.clone().limit(1).all(db).await?.into_iter().next())
    }

    /// Count the instances that match, ignoring `select`, order, limit and offset.
    pub async fn count(&self, db: &impl ConnectionTrait) -> Result<u64, ReadError> {
        let mut counting = self.clone();
        counting.fields = Some(Vec::new());
        counting.order.clear();
        counting.limit = None;
        counting.offset = None;
        let (mut q, _) = counting.build()?;
        q.clear_selects().clear_order_by();
        q.expr(Expr::cust("count(*)"));
        let row = db
            .query_one_raw(self.statement(&q))
            .await
            .map_err(|e| self.db_error(e))?
            .expect("count returns a row");
        let n: i64 = row.try_get_by_index(0).map_err(|e| self.db_error(e))?;
        Ok(u64::try_from(n).expect("a count is not negative"))
    }

    /// Run the query for exactly the fields `T` needs and build a `T` from each row.
    pub async fn all_as<T: FromRow>(&self, db: &impl ConnectionTrait) -> Result<Vec<T>, ReadError> {
        let rows = self
            .clone()
            .select(T::FIELDS.iter().copied())
            .all(db)
            .await?;
        rows.iter().map(T::from_row).collect()
    }

    /// Like [`one`](Self::one), building a `T` from the row.
    pub async fn one_as<T: FromRow>(
        &self,
        db: &impl ConnectionTrait,
    ) -> Result<Option<T>, ReadError> {
        self.clone()
            .select(T::FIELDS.iter().copied())
            .one(db)
            .await?
            .as_ref()
            .map(T::from_row)
            .transpose()
    }

    fn decode(&self, r: &QueryResult, selected: &[&ReadColumn]) -> Result<Row, ReadError> {
        let id: i64 = r.try_get("", ID_FIELD).map_err(|e| self.db_error(e))?;
        let mut fields = Vec::with_capacity(selected.len());
        for c in selected {
            let v = decode_value(r, &c.name, &c.read_type).map_err(|source| ReadError::Decode {
                entity: self.entity_name(),
                field: c.name.clone(),
                source,
            })?;
            fields.push((c.name.clone(), v));
        }
        Ok(Row {
            entity: self.entity_name(),
            id,
            fields,
        })
    }
}

pub(crate) fn decode_value(
    r: &QueryResult,
    alias: &str,
    read_type: &ReadType,
) -> Result<Value, sea_orm::DbErr> {
    macro_rules! get {
        ($ty:ty) => {
            r.try_get::<Option<$ty>>("", alias)?
                .map_or(Value::Null, Value::from)
        };
    }
    Ok(match read_type {
        ReadType::Knot(_) | ReadType::Data(DataType::Text | DataType::Custom(_)) => get!(String),
        ReadType::Data(DataType::Bool) => get!(bool),
        ReadType::Data(DataType::SmallInt) => get!(i16),
        ReadType::Data(DataType::Int) => get!(i32),
        ReadType::Data(DataType::BigInt) => get!(i64),
        ReadType::Data(DataType::Decimal { .. }) => get!(rust_decimal::Decimal),
        ReadType::Data(DataType::Float) => get!(f32),
        ReadType::Data(DataType::Double) => get!(f64),
        ReadType::Data(DataType::Date) => get!(chrono::NaiveDate),
        ReadType::Data(DataType::Timestamp) => get!(chrono::DateTime<chrono::Utc>),
        ReadType::Data(DataType::Uuid) => get!(uuid::Uuid),
        ReadType::Data(DataType::Json) => get!(serde_json::Value),
        ReadType::Data(DataType::Bytes) => get!(Vec<u8>),
        ReadType::Reference(seaorm_anchor_model::RoleTarget::Anchor(_)) => get!(i64),
        ReadType::Reference(seaorm_anchor_model::RoleTarget::Knot(_)) => get!(i16),
    })
}
