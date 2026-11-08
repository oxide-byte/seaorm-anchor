//! The logical `Vessel`: what application code sees. No physical table or attribute names.
use sea_orm::sea_query::{
    Alias, Expr, ExprTrait, Order, PostgresQueryBuilder, Query, SelectStatement, SimpleExpr,
};
use sea_orm::{ConnectionTrait, DatabaseBackend, DbErr, FromQueryResult, Statement, Value};
use std::str::FromStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VesselType {
    Trawler,
    PurseSeiner,
    Longliner,
}

impl VesselType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trawler => "Trawler",
            Self::PurseSeiner => "Purse seiner",
            Self::Longliner => "Longliner",
        }
    }
}

impl FromStr for VesselType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        [Self::Trawler, Self::PurseSeiner, Self::Longliner]
            .into_iter()
            .find(|t| t.as_str() == s)
            .ok_or_else(|| format!("unknown vessel type {s:?}"))
    }
}

#[derive(Clone, Debug, PartialEq, FromQueryResult)]
pub struct VesselRow {
    pub id: i64,
    pub name: Option<String>,
    pub year_built: Option<i32>,
    pub vessel_type: Option<String>,
    pub home_port_id: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vessel {
    pub id: i64,
    pub name: Option<String>,
    pub year_built: Option<i32>,
    pub vessel_type: Option<VesselType>,
    pub home_port_id: Option<i64>,
}

impl TryFrom<VesselRow> for Vessel {
    type Error = DbErr;
    fn try_from(r: VesselRow) -> Result<Self, DbErr> {
        Ok(Self {
            id: r.id,
            name: r.name,
            year_built: r.year_built,
            vessel_type: r
                .vessel_type
                .map(|s| s.parse().map_err(DbErr::Custom))
                .transpose()?,
            home_port_id: r.home_port_id,
        })
    }
}

/// Logical fields a query can select or filter on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    YearBuilt,
    VesselType,
    HomePort,
}

#[derive(Clone, Debug)]
pub enum Filter {
    NameEq(String),
    YearBetween(i32, i32),
    TypeEq(VesselType),
}

impl Filter {
    fn field(&self) -> Field {
        match self {
            Self::NameEq(_) => Field::Name,
            Self::YearBetween(..) => Field::YearBuilt,
            Self::TypeEq(_) => Field::VesselType,
        }
    }
}

/// Strategy (a): read through the generated latest view.
pub async fn find_via_view(
    db: &impl ConnectionTrait,
    filter: Option<&Filter>,
    order_by_name: bool,
    limit: u64,
) -> Result<Vec<Vessel>, DbErr> {
    let mut q = Query::select();
    q.expr_as(Expr::col(Alias::new("vs_id")), Alias::new("id"))
        .column(Alias::new("name"))
        .column(Alias::new("year_built"))
        .column(Alias::new("vessel_type"))
        .column(Alias::new("home_port_id"))
        .from((Alias::new("spike"), Alias::new("lvs_vessel")));
    if let Some(f) = filter {
        q.and_where(view_pred(f));
    }
    q.order_by(
        Alias::new(if order_by_name { "name" } else { "vs_id" }),
        Order::Asc,
    )
    .limit(limit);
    run(db, &q).await
}

fn view_pred(f: &Filter) -> SimpleExpr {
    match f {
        Filter::NameEq(n) => Expr::col(Alias::new("name")).eq(n.clone()),
        Filter::YearBetween(a, b) => Expr::col(Alias::new("year_built")).between(*a, *b),
        Filter::TypeEq(t) => Expr::col(Alias::new("vessel_type")).eq(t.as_str()),
    }
}

/// Strategy (b): rewrite. Joins only the attribute tables the selection or filter needs.
pub fn build_rewritten(
    select: &[Field],
    filter: Option<&Filter>,
    order_by_name: bool,
    limit: u64,
) -> SelectStatement {
    let mut needed: Vec<Field> = select.to_vec();
    if let Some(f) = filter {
        needed.push(f.field());
    }
    if order_by_name {
        needed.push(Field::Name);
    }
    let has = |f: Field| needed.contains(&f);
    let s = |t: &str| (Alias::new("spike"), Alias::new(t));
    let open = |a: &str| Expr::cust(format!("upper_inf({a}.valid_during)"));

    let mut q = Query::select();
    q.expr_as(Expr::col(("v", "vs_id")), Alias::new("id"))
        .from_as(s("vs_vessel"), Alias::new("v"));
    let sel = |f: Field| select.contains(&f);
    let null = |ty: &str| Expr::cust(format!("NULL::{ty}"));
    if has(Field::Name) {
        q.join_as(
            sea_orm::JoinType::LeftJoin,
            s("vs_nam_vessel_name"),
            Alias::new("nam"),
            Expr::col(("nam", "vs_id"))
                .equals(("v", "vs_id"))
                .and(open("nam")),
        );
    }
    if has(Field::YearBuilt) {
        q.join_as(
            sea_orm::JoinType::LeftJoin,
            s("vs_blt_vessel_year_built"),
            Alias::new("blt"),
            Expr::col(("blt", "vs_id")).equals(("v", "vs_id")),
        );
    }
    if has(Field::VesselType) {
        q.join_as(
            sea_orm::JoinType::LeftJoin,
            s("vs_typ_vessel_type"),
            Alias::new("typ"),
            Expr::col(("typ", "vs_id"))
                .equals(("v", "vs_id"))
                .and(open("typ")),
        );
        q.join_as(
            sea_orm::JoinType::LeftJoin,
            s("vty_vessel_type"),
            Alias::new("vty"),
            Expr::col(("vty", "vty_id")).equals(("typ", "vty_id")),
        );
    }
    if has(Field::HomePort) {
        q.join_as(
            sea_orm::JoinType::LeftJoin,
            s("vs_is_home_port_of_hb"),
            Alias::new("hp"),
            Expr::col(("hp", "vs_id"))
                .equals(("v", "vs_id"))
                .and(open("hp")),
        );
    }
    q.expr_as(
        if sel(Field::Name) {
            Expr::col(("nam", "value"))
        } else {
            null("text")
        },
        Alias::new("name"),
    );
    q.expr_as(
        if sel(Field::YearBuilt) {
            Expr::col(("blt", "value"))
        } else {
            null("integer")
        },
        Alias::new("year_built"),
    );
    q.expr_as(
        if sel(Field::VesselType) {
            Expr::col(("vty", "value"))
        } else {
            null("text")
        },
        Alias::new("vessel_type"),
    );
    q.expr_as(
        if sel(Field::HomePort) {
            Expr::col(("hp", "hb_id"))
        } else {
            null("bigint")
        },
        Alias::new("home_port_id"),
    );
    if let Some(f) = filter {
        q.and_where(match f {
            Filter::NameEq(n) => Expr::col(("nam", "value")).eq(n.clone()),
            Filter::YearBetween(a, b) => Expr::col(("blt", "value")).between(*a, *b),
            Filter::TypeEq(t) => Expr::col(("vty", "value")).eq(t.as_str()),
        });
    }
    if order_by_name {
        q.order_by(("nam", "value"), Order::Asc);
    } else {
        q.order_by(("v", "vs_id"), Order::Asc);
    }
    q.limit(limit);
    q
}

pub async fn find_rewritten(
    db: &impl ConnectionTrait,
    select: &[Field],
    filter: Option<&Filter>,
    order_by_name: bool,
    limit: u64,
) -> Result<Vec<Vessel>, DbErr> {
    run(db, &build_rewritten(select, filter, order_by_name, limit)).await
}

/// Number of tables joined by the statement, a stand-in for the join budget test.
pub fn join_count(q: &SelectStatement) -> usize {
    q.to_string(PostgresQueryBuilder).matches(" JOIN ").count()
}

async fn run(db: &impl ConnectionTrait, q: &SelectStatement) -> Result<Vec<Vessel>, DbErr> {
    let (sql, values) = {
        use sea_orm::sea_query::PostgresQueryBuilder as B;
        q.build(B)
    };
    VesselRow::find_by_statement(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        sql,
        values.0.into_iter().collect::<Vec<Value>>(),
    ))
    .all(db)
    .await?
    .into_iter()
    .map(Vessel::try_from)
    .collect()
}
