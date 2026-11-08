use crate::catalog::{Entity, ID_FIELD};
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
        }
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
        let mismatch = |expected: &str| ReadError::TypeMismatch {
            entity: self.entity_name(),
            field: field.to_owned(),
            expected: expected.to_owned(),
            found: v.type_name(),
        };
        if v.is_null() {
            return Err(ReadError::NullComparison {
                entity: self.entity_name(),
                field: field.to_owned(),
            });
        }
        let int = |lo: i64, hi: i64, name: &str| match v.as_i64() {
            Some(n) if (lo..=hi).contains(&n) => Ok(n),
            _ => Err(mismatch(name)),
        };
        let Kind::Column(c) = kind else {
            return Ok(int(i64::MIN, i64::MAX, "the entity key (a bigint)")?.into());
        };
        match &c.read_type {
            ReadType::Knot(m) => {
                let Value::Text(label) = v else {
                    return Err(mismatch("a knot label (text)"));
                };
                let knot = self.entity.catalog_knot(m);
                if !knot.contains(label) {
                    return Err(ReadError::UnknownKnotValue {
                        entity: self.entity_name(),
                        field: field.to_owned(),
                        value: label.clone(),
                        allowed: knot,
                    });
                }
                Ok(label.clone().into())
            }
            ReadType::Reference(t) => match t {
                seaorm_anchor_model::RoleTarget::Anchor(_) => {
                    Ok(int(i64::MIN, i64::MAX, "a reference (bigint)")?.into())
                }
                seaorm_anchor_model::RoleTarget::Knot(_) => Ok(i16::try_from(int(
                    i16::MIN.into(),
                    i16::MAX.into(),
                    "a knot key (smallint)",
                )?)
                .expect("range checked")
                .into()),
            },
            ReadType::Data(t) => self.coerce_data(t, v, &mismatch),
        }
    }

    fn coerce_data(
        &self,
        t: &DataType,
        v: &Value,
        mismatch: &impl Fn(&str) -> ReadError,
    ) -> Result<sea_orm::Value, ReadError> {
        use rust_decimal::Decimal;
        let range = |lo: i64, hi: i64, name: &str| match v.as_i64() {
            Some(n) if (lo..=hi).contains(&n) => Ok(n),
            _ => Err(mismatch(name)),
        };
        Ok(match (t, v) {
            (DataType::Text | DataType::Custom(_), Value::Text(s)) => s.clone().into(),
            (DataType::Bool, Value::Bool(b)) => (*b).into(),
            (DataType::SmallInt, _) => {
                i16::try_from(range(i16::MIN.into(), i16::MAX.into(), "a smallint")?)
                    .expect("range checked")
                    .into()
            }
            (DataType::Int, _) => {
                i32::try_from(range(i32::MIN.into(), i32::MAX.into(), "an integer")?)
                    .expect("range checked")
                    .into()
            }
            (DataType::BigInt, _) => range(i64::MIN, i64::MAX, "a bigint")?.into(),
            (DataType::Decimal { .. }, Value::Decimal(d)) => (*d).into(),
            (DataType::Decimal { .. }, _) => {
                Decimal::from(range(i64::MIN, i64::MAX, "a decimal")?).into()
            }
            (DataType::Float, Value::Float(f)) => (*f).into(),
            (DataType::Double, Value::Double(f)) => (*f).into(),
            (DataType::Double, Value::Float(f)) => f64::from(*f).into(),
            (DataType::Date, Value::Date(d)) => (*d).into(),
            (DataType::Timestamp, Value::Timestamp(t)) => (*t).into(),
            (DataType::Uuid, Value::Uuid(u)) => (*u).into(),
            (DataType::Json, Value::Json(j)) => j.clone().into(),
            (DataType::Bytes, Value::Bytes(b)) => b.clone().into(),
            _ => return Err(mismatch(&type_label(t))),
        })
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
            let v = decode_value(r, c).map_err(|source| ReadError::Decode {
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

fn type_label(t: &DataType) -> String {
    match t {
        DataType::Text => "text".into(),
        DataType::Bool => "a boolean".into(),
        DataType::SmallInt => "a smallint".into(),
        DataType::Int => "an integer".into(),
        DataType::BigInt => "a bigint".into(),
        DataType::Decimal { .. } => "a decimal".into(),
        DataType::Float => "a float".into(),
        DataType::Double => "a double".into(),
        DataType::Date => "a date".into(),
        DataType::Timestamp => "a timestamp".into(),
        DataType::Uuid => "a uuid".into(),
        DataType::Json => "json".into(),
        DataType::Bytes => "bytes".into(),
        DataType::Custom(_) => "text".into(),
    }
}

fn decode_value(r: &QueryResult, c: &ReadColumn) -> Result<Value, sea_orm::DbErr> {
    macro_rules! get {
        ($ty:ty) => {
            r.try_get::<Option<$ty>>("", &c.name)?
                .map_or(Value::Null, Value::from)
        };
    }
    Ok(match &c.read_type {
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
