//! Logical reads and writes against a denormalized baseline.
//!
//! Run: `cargo run --release -p seaorm-anchor-orm --example benchmark` with the test database
//! up (`just db-up`). `BENCH_VESSELS` sets the number of vessels (default 100000) and
//! `BENCH_RUNS` the repetitions of each operation (default 200). Prints a Markdown table.
//!
//! The baseline is one flat table with the *current* state only, indexed like the generated
//! tables. It cannot answer a question about the past, which is the point of the model: the
//! comparison shows what the history and the normalization cost on the paths a flat table can
//! also serve.
use sea_orm::{ConnectionTrait, DatabaseBackend, Statement};
use seaorm_anchor_model::AnchorNaming;
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_orm::{Catalog, Filter};
use seaorm_anchor_testing::TestDb;
use std::time::{Duration, Instant};

fn env(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Median and 95th percentile in milliseconds.
fn stats(mut samples: Vec<Duration>) -> (f64, f64) {
    samples.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    (
        ms(samples[samples.len() / 2]),
        ms(samples[samples.len() * 95 / 100]),
    )
}

struct Report(Vec<(String, String, f64, f64)>);

impl Report {
    fn add(&mut self, operation: &str, variant: &str, samples: Vec<Duration>) {
        let (p50, p95) = stats(samples);
        self.0
            .push((operation.to_owned(), variant.to_owned(), p50, p95));
    }
}

/// Run `f` `runs` times with the run number and return each duration.
async fn time<F, Fut>(runs: usize, mut f: F) -> Vec<Duration>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    f(0).await; // warm up
    let mut out = Vec::with_capacity(runs);
    for i in 0..runs {
        let t = Instant::now();
        f(i + 1).await;
        out.push(t.elapsed());
    }
    out
}

async fn exec(db: &TestDb, sql: &str) {
    db.conn.execute_unprepared(sql).await.unwrap();
}

/// Run a read with bound parameters, like the logical API does, so that the statement is
/// prepared once and reused. Text that changes per run would be parsed again each time.
async fn query_with(db: &TestDb, sql: &str, values: Vec<sea_orm::Value>) -> usize {
    db.conn
        .query_all_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await
        .unwrap()
        .len()
}

async fn query(db: &TestDb, sql: &str) -> usize {
    query_with(db, sql, Vec::new()).await
}

#[tokio::main]
async fn main() {
    let n = env("BENCH_VESSELS", 100_000);
    let runs = env("BENCH_RUNS", 200);
    let db = TestDb::new().await;
    let model = db.rehome(maritime());
    let catalog = Catalog::new(model, AnchorNaming).unwrap();
    db.run(&catalog.plan().statements()).await.unwrap();
    let s = db.schema().to_owned();

    // Data: every vessel has two names, two types, a length (70 percent), a flag (50 percent),
    // a year, and two home ports over time.
    eprintln!("seeding {n} vessels ...");
    exec(
        &db,
        &format!("insert into {s}.hb_harbour select from generate_series(1, 1000)"),
    )
    .await;
    exec(
        &db,
        &format!("insert into {s}.vs_vessel select from generate_series(1, {n})"),
    )
    .await;
    let hist = |table: &str, col: &str, v1: &str, v2: &str, filter: &str| {
        format!(
            "insert into {s}.{table} (vs_id, {col}, valid_during) \
             select i, {v1}, tstzrange('1990-01-01', '2000-01-01') from generate_series(1, {n}) i {filter} \
             union all select i, {v2}, tstzrange('2000-01-01', null) from generate_series(1, {n}) i {filter}"
        )
    };
    exec(
        &db,
        &hist(
            "vs_nam_vessel_name",
            "value",
            "'Vessel ' || i || ' v1'",
            "'Vessel ' || i || ' v2'",
            "",
        ),
    )
    .await;
    exec(
        &db,
        &hist(
            "vs_typ_vessel_vessel_type",
            "vty_id",
            "1 + i % 7",
            "1 + (i + 1) % 7",
            "",
        ),
    )
    .await;
    exec(
        &db,
        &hist(
            "vs_is_home_port_of_hb",
            "hb_id",
            "1 + i % 1000",
            "1 + (i * 7) % 1000",
            "",
        ),
    )
    .await;
    exec(
        &db,
        &hist(
            "vs_len_vessel_length_m",
            "value",
            "20 + i % 40",
            "21 + i % 40",
            "where i % 10 < 7",
        ),
    )
    .await;
    exec(
        &db,
        &hist(
            "vs_flg_vessel_flag",
            "value",
            "'GB'",
            "'NO'",
            "where i % 2 = 0",
        ),
    )
    .await;
    exec(&db, &format!("insert into {s}.vs_blt_vessel_year_built (vs_id, value) select i, 1950 + i % 70 from generate_series(1, {n}) i")).await;
    exec(&db, &format!(
        "create table {s}.flat_vessel as select vs_id as id, name, vessel_type, flag, length_m, year_built, home_port_id from {s}.lvs_vessel"
    )).await;
    exec(
        &db,
        &format!("alter table {s}.flat_vessel add primary key (id)"),
    )
    .await;
    exec(
        &db,
        &format!("create index ix_flat_name on {s}.flat_vessel (name)"),
    )
    .await;
    exec(
        &db,
        &format!("create index ix_flat_type_year on {s}.flat_vessel (vessel_type, year_built)"),
    )
    .await;
    exec(&db, "analyze").await;

    let vessel = catalog.entity("Vessel").unwrap();
    let id = |i: usize| i64::try_from((i * 7919) % n + 1).unwrap();
    let mut r = Report(Vec::new());
    let (db, s) = (&db, &s);

    // 1. One vessel by key, every field.
    r.add(
        "by key, all fields",
        "flat table",
        time(runs, |i| async move {
            query_with(
                db,
                &format!("select * from {s}.flat_vessel where id = $1"),
                vec![id(i).into()],
            )
            .await;
        })
        .await,
    );
    r.add(
        "by key, all fields",
        "latest view",
        time(runs, |i| async move {
            query_with(
                db,
                &format!("select * from {s}.lvs_vessel where vs_id = $1"),
                vec![id(i).into()],
            )
            .await;
        })
        .await,
    );
    r.add(
        "by key, all fields",
        "logical API",
        time(runs, |i| async move {
            vessel.find_by_id(id(i)).all(&db.conn).await.unwrap();
        })
        .await,
    );

    // 2. By current name.
    r.add(
        "by name",
        "flat table",
        time(runs, |i| async move {
            query_with(
                db,
                &format!("select * from {s}.flat_vessel where name = $1"),
                vec![format!("Vessel {} v2", id(i)).into()],
            )
            .await;
        })
        .await,
    );
    r.add(
        "by name",
        "latest view",
        time(runs, |i| async move {
            query_with(
                db,
                &format!("select * from {s}.lvs_vessel where name = $1"),
                vec![format!("Vessel {} v2", id(i)).into()],
            )
            .await;
        })
        .await,
    );
    r.add(
        "by name",
        "logical API",
        time(runs, |i| async move {
            vessel
                .find()
                .filter(Filter::eq("name", format!("Vessel {} v2", id(i))))
                .all(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );

    // 3. A page of 50 by knot and range, ordered by name.
    let page = "vessel_type = 'Trawler' and year_built between 1950 and 1952";
    r.add(
        "page of 50 by type and year",
        "flat table",
        time(runs, |_| async move {
            query(
                db,
                &format!("select * from {s}.flat_vessel where {page} order by name limit 50"),
            )
            .await;
        })
        .await,
    );
    r.add(
        "page of 50 by type and year",
        "latest view",
        time(runs, |_| async move {
            query(
                db,
                &format!("select * from {s}.lvs_vessel where {page} order by name limit 50"),
            )
            .await;
        })
        .await,
    );
    r.add(
        "page of 50 by type and year",
        "logical API",
        time(runs, |_| async move {
            vessel
                .find()
                .filter(Filter::eq("vessel_type", "Trawler").and(Filter::between(
                    "year_built",
                    1950i16,
                    1952i16,
                )))
                .order_by_asc("name")
                .limit(50)
                .all(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );

    // 4. Partial selection: just names.
    r.add(
        "50 names only",
        "flat table",
        time(runs, |_| async move {
            query(
                db,
                &format!("select id, name from {s}.flat_vessel order by name limit 50"),
            )
            .await;
        })
        .await,
    );
    r.add(
        "50 names only",
        "latest view",
        time(runs, |_| async move {
            query(
                db,
                &format!("select vs_id, name from {s}.lvs_vessel order by name limit 50"),
            )
            .await;
        })
        .await,
    );
    r.add(
        "50 names only",
        "logical API",
        time(runs, |_| async move {
            vessel
                .find()
                .select(["name"])
                .order_by_asc("name")
                .limit(50)
                .all(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );

    // 5. A count.
    r.add(
        "count by type",
        "flat table",
        time(runs / 4, |_| async move {
            query(
                db,
                &format!("select count(*) from {s}.flat_vessel where vessel_type = 'Ferry'"),
            )
            .await;
        })
        .await,
    );
    r.add(
        "count by type",
        "logical API",
        time(runs / 4, |_| async move {
            vessel
                .find()
                .filter(Filter::eq("vessel_type", "Ferry"))
                .count(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );

    // 6. Writes.
    r.add("insert a vessel (4 fields)", "flat table", time(runs, |i| async move { exec(db, &format!("insert into {s}.flat_vessel (id, name, vessel_type, length_m, year_built) values ({}, 'New {i}', 'Ferry', 30.5, 2001)", n + 10 + i)).await; }).await);
    r.add(
        "insert a vessel (4 fields)",
        "logical API",
        time(runs, |i| async move {
            vessel
                .insert()
                .set("name", format!("New {i}"))
                .set("vessel_type", "Ferry")
                .set("length_m", rust_decimal::Decimal::new(305, 1))
                .set("year_built", 2001)
                .exec(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );
    r.add(
        "rename a vessel",
        "flat table",
        time(runs, |i| async move {
            exec(
                db,
                &format!(
                    "update {s}.flat_vessel set name = 'Renamed {i}' where id = {}",
                    id(i)
                ),
            )
            .await;
        })
        .await,
    );
    let base = chrono::Utc::now() + chrono::Duration::days(1);
    r.add(
        "rename a vessel (keeps history)",
        "logical API",
        time(runs, |i| async move {
            let at = base + chrono::Duration::seconds(i64::try_from(i).unwrap());
            vessel
                .update(id(i))
                .set("name", format!("Renamed {i}"))
                .valid_from(at)
                .exec(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );

    // 7. The past, which the flat table cannot answer.
    r.add(
        "state in 1995 by key",
        "point-in-time function",
        time(runs, |i| async move {
            query_with(
                db,
                &format!("select * from {s}.pvs_vessel('1995-06-01') where vs_id = $1"),
                vec![id(i).into()],
            )
            .await;
        })
        .await,
    );
    r.add(
        "state in 1995 by key",
        "logical API as_of",
        time(runs, |i| async move {
            vessel
                .find_by_id(id(i))
                .as_of(
                    chrono::DateTime::parse_from_rfc3339("1995-06-01T00:00:00Z")
                        .unwrap()
                        .into(),
                )
                .all(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );
    r.add(
        "history of one vessel",
        "logical API history",
        time(runs, |i| async move {
            vessel
                .find_by_id(id(i))
                .select(["name", "vessel_type", "length_m"])
                .history()
                .all(&db.conn)
                .await
                .unwrap();
        })
        .await,
    );

    println!("{n} vessels, {runs} runs per operation, release build.\n");
    println!("| Operation | Variant | p50 ms | p95 ms |\n|---|---|---:|---:|");
    for (op, variant, p50, p95) in &r.0 {
        println!("| {op} | {variant} | {p50:.3} | {p95:.3} |");
    }
}
