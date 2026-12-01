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
    at: Option<crate::history::Instant>,
    strict: bool,
}

/// Which row of a historized table a read selects.
#[derive(Clone, Copy)]
enum Time {
    /// The open row.
    Latest,
    /// The row containing this instant.
    At(crate::history::Instant),
    /// The row containing the start of each state (`p.t`), see [`Select::all_states`].
    States,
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
            at: None,
            strict: false,
        }
    }

    /// Read the state as it was at this instant instead of the latest one: every historized
    /// field shows the value whose interval contains it, and a related query follows the
    /// links that held then. Where no value held, the field is missing (lenient, the
    /// default), or see [`strict`](Self::strict).
    #[must_use]
    pub fn as_of(mut self, at: crate::history::Instant) -> Self {
        let at = crate::history::to_micros(at);
        self.at = Some(at);
        self.linked = Linked::At(at);
        self
    }

    /// With [`as_of`](Self::as_of): fail if the instant precedes the first recorded value
    /// of an instance, instead of returning it with missing fields. An instance has no
    /// history before the earliest start among its historized fields. After the last
    /// interval ended (a closed instance) the read stays lenient.
    #[must_use]
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    /// Read at the same time as `other`: its `as_of` and `linked_at`.
    pub(crate) fn linked_like(mut self, other: &Select<'_>) -> Self {
        self.linked = other.linked;
        self.at = other.at;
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
        self.build_with(self.at.map_or(Time::Latest, Time::At))
    }

    /// Boundaries of every needed historized field, with the start of the next one.
    fn points(&self, needed: &[usize]) -> SelectStatement {
        let surface = self.entity.surface;
        let schema = self.entity_schema();
        let mut union: Option<SelectStatement> = None;
        for &i in needed {
            let s = &surface.columns[i].source;
            if !s.historized {
                continue;
            }
            for end in [false, true] {
                let f = if end { "upper" } else { "lower" };
                let mut q = Query::select();
                q.expr_as(Expr::col(Alias::new(&s.key_column)), Alias::new("k"))
                    .expr_as(
                        Expr::cust(format!("{f}(\"{}\")", surface.valid_time_column)),
                        Alias::new("t"),
                    )
                    .from((Alias::new(&schema), Alias::new(&s.table)));
                if end {
                    q.and_where(Expr::cust(format!(
                        "not upper_inf(\"{}\")",
                        surface.valid_time_column
                    )));
                }
                union = Some(match union {
                    None => q,
                    Some(mut u) => {
                        u.union(sea_orm::sea_query::UnionType::Distinct, q);
                        u
                    }
                });
            }
        }
        let mut outer = Query::select();
        outer
            .column(Alias::new("k"))
            .column(Alias::new("t"))
            .expr_as(
                Expr::cust("lead(t) over (partition by k order by t)"),
                Alias::new("t_end"),
            )
            .from_subquery(
                union.expect("a historized field was checked"),
                Alias::new("b"),
            );
        outer
    }

    fn build_with(&self, time: Time) -> Result<(SelectStatement, Vec<&'c ReadColumn>), ReadError> {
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
        if matches!(time, Time::States) {
            let historized: Vec<usize> = needed
                .iter()
                .copied()
                .filter(|&i| surface.columns[i].source.historized)
                .collect();
            if historized.is_empty() {
                return Err(ReadError::NoHistory {
                    entity: self.entity_name(),
                });
            }
            q.join_subquery(
                JoinType::InnerJoin,
                self.points(&needed),
                Alias::new("p"),
                Expr::col((Alias::new("p"), Alias::new("k")))
                    .equals((Alias::new("a"), Alias::new(&surface.key_column))),
            );
            q.expr_as(
                Expr::col((Alias::new("p"), Alias::new("t"))),
                Alias::new("__from"),
            );
            q.expr_as(
                Expr::col((Alias::new("p"), Alias::new("t_end"))),
                Alias::new("__to"),
            );
            // A state exists while at least one of the fields has a value.
            q.cond_where(historized.iter().fold(Cond::any(), |c, &i| {
                c.add(
                    Expr::col((
                        Alias::new(format!("t{i}")),
                        Alias::new(&surface.columns[i].source.key_column),
                    ))
                    .is_not_null(),
                )
            }));
        }

        for &i in &needed {
            let c = &surface.columns[i];
            let s = &c.source;
            let mut on = Cond::all().add(
                Expr::col((Alias::new(format!("t{i}")), Alias::new(&s.key_column)))
                    .equals((Alias::new("a"), Alias::new(&surface.key_column))),
            );
            if s.historized {
                let valid = &surface.valid_time_column;
                on = on.add(match time {
                    Time::Latest => Expr::cust(format!("upper_inf(t{i}.{valid})")),
                    Time::At(t) => {
                        Expr::cust_with_expr(format!("t{i}.\"{valid}\" @> $1"), Expr::val(t))
                    }
                    Time::States => Expr::cust(format!("t{i}.\"{valid}\" @> p.t")),
                });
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
        if matches!(time, Time::States) {
            q.order_by((Alias::new("p"), Alias::new("t")), Order::Asc);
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

    /// The history statement as SQL text.
    pub(crate) fn states_sql(&self) -> Result<String, ReadError> {
        Ok(self
            .build_with(Time::States)?
            .0
            .to_string(PostgresQueryBuilder))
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
        let rows: Vec<Row> = rows
            .iter()
            .map(|r| self.decode(r, &selected))
            .collect::<Result<_, _>>()?;
        if self.strict
            && let Some(at) = self.at
        {
            self.check_strict(db, at, &rows).await?;
        }
        Ok(rows)
    }

    /// The states of every matching instance over time: each row is a stretch of time in
    /// which none of the read fields changed, with its start and end. Stretches where no
    /// historized field has a value are left out, and equal neighbours are merged. The filter
    /// applies to each state, so only the states that match are returned.
    pub(crate) async fn all_states(
        &self,
        db: &impl ConnectionTrait,
    ) -> Result<
        Vec<(
            crate::history::Instant,
            Option<crate::history::Instant>,
            Row,
        )>,
        ReadError,
    > {
        let (q, selected) = self.build_with(Time::States)?;
        let rows = db
            .query_all_raw(self.statement(&q))
            .await
            .map_err(|e| self.db_error(e))?;
        let mut states: Vec<(
            crate::history::Instant,
            Option<crate::history::Instant>,
            Row,
        )> = Vec::new();
        for r in &rows {
            let from = r.try_get("", "__from").map_err(|e| self.db_error(e))?;
            let to = r
                .try_get::<Option<crate::history::Instant>>("", "__to")
                .map_err(|e| self.db_error(e))?;
            let row = self.decode(r, &selected)?;
            match states.last_mut() {
                Some((_, last_to, last)) if *last_to == Some(from) && *last == row => *last_to = to,
                _ => states.push((from, to, row)),
            }
        }
        Ok(states)
    }

    /// The same read of the same fields, without filter, order or paging.
    pub(crate) fn bare(&self) -> Self {
        Self {
            filter: None,
            order: Vec::new(),
            limit: None,
            offset: None,
            strict: false,
            ..self.clone()
        }
    }

    /// The same read with order and paging removed, keeping the filter.
    pub(crate) fn unpaged(&self) -> Self {
        Self {
            order: Vec::new(),
            limit: None,
            offset: None,
            strict: false,
            ..self.clone()
        }
    }

    /// Restrict to these keys.
    pub(crate) fn with_ids(self, ids: Vec<i64>) -> Self {
        self.filter(Filter::is_in(ID_FIELD, ids))
    }

    /// Whether any historized field of the row has a value. A row of a selection without
    /// historized fields always counts.
    pub(crate) fn has_history(&self, row: &Row) -> bool {
        let historized = |name: &str| {
            self.entity
                .surface
                .columns
                .iter()
                .any(|c| c.name == name && c.source.historized)
        };
        let mut any_historized = false;
        for (name, v) in row.fields() {
            if historized(name) {
                any_historized = true;
                if !v.is_null() {
                    return true;
                }
            }
        }
        !any_historized
    }

    /// Fail if `at` precedes the first recorded value of any returned instance.
    async fn check_strict(
        &self,
        db: &impl ConnectionTrait,
        at: crate::history::Instant,
        rows: &[Row],
    ) -> Result<(), ReadError> {
        let surface = self.entity.surface;
        let schema = self.entity_schema();
        let ids: Vec<i64> = rows.iter().map(Row::id).collect();
        let mut union: Option<SelectStatement> = None;
        for c in surface.columns.iter().filter(|c| c.source.historized) {
            let s = &c.source;
            let mut q = Query::select();
            q.expr_as(Expr::col(Alias::new(&s.key_column)), Alias::new("k"))
                .expr_as(
                    Expr::cust(format!("min(lower(\"{}\"))", surface.valid_time_column)),
                    Alias::new("lo"),
                )
                .expr_as(Expr::val(c.name.clone()), Alias::new("f"))
                .from((Alias::new(&schema), Alias::new(&s.table)))
                .and_where(Expr::col(Alias::new(&s.key_column)).is_in(ids.clone()))
                .group_by_col(Alias::new(&s.key_column));
            union = Some(match union {
                None => q,
                Some(mut u) => {
                    u.union(sea_orm::sea_query::UnionType::All, q);
                    u
                }
            });
        }
        let Some(union) = union else {
            return Ok(());
        };
        let found = db
            .query_all_raw(self.statement(&union))
            .await
            .map_err(|e| self.db_error(e))?;
        let mut earliest: std::collections::HashMap<i64, (crate::history::Instant, String)> =
            std::collections::HashMap::new();
        for r in &found {
            let k: i64 = r.try_get("", "k").map_err(|e| self.db_error(e))?;
            let lo: crate::history::Instant = r.try_get("", "lo").map_err(|e| self.db_error(e))?;
            let f: String = r.try_get("", "f").map_err(|e| self.db_error(e))?;
            let e = earliest.entry(k).or_insert((lo, f.clone()));
            if lo < e.0 {
                *e = (lo, f);
            }
        }
        for id in ids {
            let early = earliest.get(&id);
            if early.is_none_or(|(lo, _)| at < *lo) {
                return Err(ReadError::BeforeHistory {
                    entity: self.entity_name(),
                    id,
                    at: at.to_rfc3339(),
                    earliest: early.map_or_else(
                        || "anything, nothing is recorded".to_owned(),
                        |(lo, f)| format!("{} ({f})", lo.to_rfc3339()),
                    ),
                });
            }
        }
        Ok(())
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
            .ok_or_else(|| self.db_error(sea_orm::DbErr::Custom("count returned no row".into())))?;
        let n: i64 = row.try_get_by_index(0).map_err(|e| self.db_error(e))?;
        Ok(u64::try_from(n).unwrap_or_default())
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
        _ => {
            return Err(sea_orm::DbErr::Custom(
                "the field has a type this version cannot read".into(),
            ));
        }
    })
}
