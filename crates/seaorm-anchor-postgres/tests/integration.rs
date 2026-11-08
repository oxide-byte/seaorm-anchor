//! The generated DDL against a real Postgres. Run with `just test-integration`
//! (needs `just db-up`). Every test gets its own schema, so they run in parallel.
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;
use seaorm_anchor_postgres::{Plan, plan};
use seaorm_anchor_testing::{TestDb, sqlstate};

async fn deploy_with(
    model: AnchorModel,
    strategy: impl NamingStrategy,
) -> (TestDb, AnchorModel, Plan) {
    let db = TestDb::new().await;
    let model = db.rehome(model);
    let p = plan(&model, strategy).unwrap();
    db.run(&p.statements()).await.expect("DDL applies");
    (db, model, p)
}

async fn deploy() -> (TestDb, Plan) {
    let (db, _, p) = deploy_with(maritime(), AnchorNaming).await;
    (db, p)
}

/// SQLSTATE of a statement that must fail.
async fn fails(db: &TestDb, sql: &str) -> String {
    let err = db.exec(sql).await.expect_err(sql);
    sqlstate(&err).unwrap_or_else(|| panic!("no SQLSTATE in {err}"))
}

const EXCLUSION: &str = "23P01";
const UNIQUE: &str = "23505";
const FOREIGN_KEY: &str = "23503";
const CHECK: &str = "23514";
const DUPLICATE_TABLE: &str = "42P07";
const GENERATED_ALWAYS: &str = "428C9";

fn range(from: i32, to: Option<i32>) -> String {
    match to {
        Some(t) => format!("tstzrange('{from}-01-01','{t}-01-01')"),
        None => format!("tstzrange('{from}-01-01',null)"),
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn maritime_applies_to_an_empty_database_in_both_presets() {
    let (db, _, p) = deploy_with(maritime(), AnchorNaming).await;
    let n = db
        .scalar_i64(&format!(
            "select count(*) from information_schema.tables where table_schema = '{}' and table_type = 'BASE TABLE'",
            db.schema()
        ))
        .await;
    assert_eq!(n as usize, p.tables.len());
    assert_eq!(n, 28);

    let (db, _, p) = deploy_with(maritime(), ReadableNaming).await;
    let n = db
        .scalar_i64(&format!(
            "select count(*) from information_schema.tables where table_schema = '{}' and table_type = 'BASE TABLE'",
            db.schema()
        ))
        .await;
    assert_eq!(n as usize, p.tables.len());
}

#[tokio::test]
#[ignore = "needs database"]
async fn deployed_columns_and_indexes_match_the_plan() {
    let (db, p) = deploy().await;
    let s = db.schema();
    for t in &p.tables {
        let mut expected: Vec<String> = t.columns.iter().map(|c| c.name.clone()).collect();
        expected.sort();
        let actual = db
            .strings(&format!(
                "select column_name::text from information_schema.columns \
                 where table_schema = '{s}' and table_name = '{}' order by column_name",
                t.name
            ))
            .await;
        assert_eq!(actual, expected, "columns of {}", t.name);
    }
    let mut expected: Vec<String> = p
        .tables
        .iter()
        .flat_map(|t| {
            std::iter::once(t.primary_key.name.clone())
                .chain(t.uniques.iter().map(|u| u.name.clone()))
                .chain(t.indexes.iter().map(|i| i.name.clone()))
        })
        .collect();
    expected.sort();
    let actual = db
        .strings(&format!(
            "select indexname::text from pg_indexes where schemaname = '{s}' order by indexname"
        ))
        .await;
    assert_eq!(actual, expected);
}

#[tokio::test]
#[ignore = "needs database"]
async fn knots_are_seeded() {
    let (db, _p) = deploy().await;
    let s = db.schema();
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from {s}.vty_vessel_type"))
            .await,
        7
    );
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from {s}.gty_gear_type"))
            .await,
        5
    );
    assert_eq!(
        fails(
            &db,
            &format!("insert into {s}.vty_vessel_type values (99, 'Trawler')")
        )
        .await,
        UNIQUE,
        "knot values are unique"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn preamble_is_idempotent_and_tables_are_not() {
    let (db, _, p) = deploy_with(maritime(), AnchorNaming).await;
    let statements = p.statements();
    // Extension and schema statements can be repeated.
    db.run(&statements[..2])
        .await
        .expect("preamble is idempotent");
    // Creating the tables again must fail, never silently succeed: evolution is Step 14.
    let err = db.run(&statements).await.unwrap_err();
    assert_eq!(sqlstate(&err).as_deref(), Some(DUPLICATE_TABLE));
}

#[tokio::test]
#[ignore = "needs database"]
async fn history_rejects_overlap_empty_and_unbounded_start() {
    let (db, _p) = deploy().await;
    let s = db.schema();
    db.exec(&format!("insert into {s}.vs_vessel default values"))
        .await
        .unwrap();
    let ins = |v: &str, r: String| {
        format!(
            "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) values (1, '{v}', {r})"
        )
    };
    db.exec(&ins("A", range(2024, Some(2025)))).await.unwrap();

    assert_eq!(
        fails(&db, &ins("B", range(2024, Some(2026)))).await,
        EXCLUSION,
        "overlap"
    );
    assert_eq!(
        fails(&db, &ins("B", range(2023, Some(2025)))).await,
        EXCLUSION,
        "overlap before"
    );
    assert_eq!(
        fails(&db, &ins("B", "'empty'::tstzrange".into())).await,
        CHECK,
        "empty"
    );
    assert_eq!(
        fails(&db, &ins("B", "tstzrange(null,'2020-01-01')".into())).await,
        CHECK,
        "no start"
    );

    // Adjacent ranges are fine, and so are gaps.
    db.exec(&ins("B", range(2025, Some(2026)))).await.unwrap();
    db.exec(&ins("C", range(2030, None))).await.unwrap();
}

#[tokio::test]
#[ignore = "needs database"]
async fn at_most_one_open_row_per_key() {
    let (db, _p) = deploy().await;
    let s = db.schema();
    db.exec(&format!("insert into {s}.vs_vessel default values"))
        .await
        .unwrap();
    let ins = |v: &str, r: String| {
        format!(
            "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) values (1, '{v}', {r})"
        )
    };
    db.exec(&ins("A", range(2024, None))).await.unwrap();
    let code = fails(&db, &ins("B", range(2030, None))).await;
    assert!(code == EXCLUSION || code == UNIQUE, "got {code}");
    // Another vessel is independent.
    db.exec(&format!("insert into {s}.vs_vessel default values"))
        .await
        .unwrap();
    db.exec(&format!(
        "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) values (2, 'A', {})",
        range(2024, None)
    ))
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "needs database"]
async fn foreign_keys_and_keys_are_enforced() {
    let (db, _p) = deploy().await;
    let s = db.schema();
    assert_eq!(
        fails(
            &db,
            &format!("insert into {s}.vs_blt_vessel_year_built (vs_id, value) values (42, 1999)")
        )
        .await,
        FOREIGN_KEY,
        "attribute needs its anchor"
    );
    db.exec(&format!("insert into {s}.vs_vessel default values"))
        .await
        .unwrap();
    db.exec(&format!(
        "insert into {s}.vs_blt_vessel_year_built (vs_id, value) values (1, 1999)"
    ))
    .await
    .unwrap();
    assert_eq!(
        fails(
            &db,
            &format!("insert into {s}.vs_blt_vessel_year_built (vs_id, value) values (1, 2000)")
        )
        .await,
        UNIQUE,
        "a static attribute has one value"
    );
    assert_eq!(
        fails(&db, &format!(
            "insert into {s}.vs_typ_vessel_vessel_type (vs_id, vty_id, valid_during) values (1, 99, {})",
            range(2000, None)
        ))
        .await,
        FOREIGN_KEY,
        "knotted attribute needs its knot value"
    );
    assert_eq!(
        fails(
            &db,
            &format!("insert into {s}.vs_vessel (vs_id) values (7)")
        )
        .await,
        GENERATED_ALWAYS,
        "anchor keys are generated"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn ties_enforce_identifier_roles() {
    let (db, _p) = deploy().await;
    let s = db.schema();
    for t in [
        "vs_vessel",
        "vs_vessel",
        "hb_harbour",
        "hb_harbour",
        "ct_catch",
        "sp_species",
        "sp_species",
    ] {
        db.exec(&format!("insert into {s}.{t} default values"))
            .await
            .unwrap();
    }
    // Historized: one home port at a time per vessel.
    let hp = |vs: i32, hb: i32, r: String| {
        format!(
            "insert into {s}.vs_is_home_port_of_hb (vs_id, hb_id, valid_during) values ({vs}, {hb}, {r})"
        )
    };
    db.exec(&hp(1, 1, range(2000, Some(2010)))).await.unwrap();
    assert_eq!(
        fails(&db, &hp(1, 2, range(2005, Some(2015)))).await,
        EXCLUSION
    );
    db.exec(&hp(1, 2, range(2010, None))).await.unwrap();
    // Many vessels can share a harbour.
    db.exec(&hp(2, 2, range(2000, None))).await.unwrap();
    assert_eq!(fails(&db, &hp(3, 1, range(2000, None))).await, FOREIGN_KEY);

    // Static: one species per catch.
    let sp = |ct: i32, s_id: i32| {
        format!("insert into {s}.ct_is_of_sp (ct_id, sp_id) values ({ct}, {s_id})")
    };
    db.exec(&sp(1, 1)).await.unwrap();
    assert_eq!(fails(&db, &sp(1, 2)).await, UNIQUE);
}

#[tokio::test]
#[ignore = "needs database"]
async fn n_ary_tie_with_composite_identifier() {
    let model = AnchorModel::builder("film")
        .knot(Knot::builder("RAT", "Rating").values(["good", "bad"]))
        .anchor(Anchor::builder("AC", "Actor"))
        .anchor(Anchor::builder("PR", "Production"))
        .anchor(Anchor::builder("CH", "Character"))
        .tie(
            Tie::builder("wasCast")
                .historized()
                .role(Role::anchor("AC").identifier())
                .role(Role::anchor("PR").identifier())
                .role(Role::anchor("CH"))
                .role(Role::knot("RAT")),
        )
        .build()
        .unwrap();
    let (db, _, _) = deploy_with(model, AnchorNaming).await;
    let s = db.schema();
    for t in [
        "ac_actor",
        "pr_production",
        "pr_production",
        "ch_character",
        "ch_character",
    ] {
        db.exec(&format!("insert into {s}.{t} default values"))
            .await
            .unwrap();
    }
    let cast = |ac: i32, pr: i32, ch: i32, r: String| {
        format!(
            "insert into {s}.ac_pr_ch_rat_was_cast (ac_id, pr_id, ch_id, rat_id, valid_during) values ({ac}, {pr}, {ch}, 1, {r})"
        )
    };
    db.exec(&cast(1, 1, 1, range(2000, Some(2010))))
        .await
        .unwrap();
    // Same actor in another production is a different row.
    db.exec(&cast(1, 2, 1, range(2000, Some(2010))))
        .await
        .unwrap();
    // Same actor and production with an overlapping range is not.
    assert_eq!(
        fails(&db, &cast(1, 1, 2, range(2005, Some(2015)))).await,
        EXCLUSION
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn metadata_columns_default_sensibly() {
    let (db, _p) = deploy().await;
    let s = db.schema();
    db.exec(&format!("insert into {s}.vs_vessel default values"))
        .await
        .unwrap();
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.vs_vessel where metadata_loaded_at is not null \
             and metadata_batch is null and metadata_source is null"
        ))
        .await,
        1
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn tests_are_isolated_and_cleaned_up() {
    let (a, _) = deploy().await;
    let (b, _) = deploy().await;
    assert_ne!(a.schema(), b.schema());
    a.exec(&format!(
        "insert into {}.vs_vessel default values",
        a.schema()
    ))
    .await
    .unwrap();
    assert_eq!(
        b.scalar_i64(&format!("select count(*) from {}.vs_vessel", b.schema()))
            .await,
        0
    );
    let name = a.schema().to_owned();
    assert!(TestDb::schema_exists(&name).await);
    drop(a);
    assert!(
        !TestDb::schema_exists(&name).await,
        "dropped with the TestDb"
    );
    assert!(TestDb::schema_exists(b.schema()).await);
}

// ---- Read surface: latest view, point-in-time and difference functions ----

/// The Kestrel / Silver Dawn timeline of scope §6, plus a vessel with no data.
/// Vessel 1: names, types and lengths change in 1974 and 1981, the home port in 1979.
async fn kestrel() -> TestDb {
    let (db, _) = deploy().await;
    let s = db.schema();
    let r = |from: &str, to: Option<&str>| match to {
        Some(t) => format!("tstzrange('{from} 00:00+00','{t} 00:00+00')"),
        None => format!("tstzrange('{from} 00:00+00',null)"),
    };
    let knot = |v: &str| format!("(select vty_id from {s}.vty_vessel_type where value = '{v}')");
    for t in ["vs_vessel", "vs_vessel", "hb_harbour", "hb_harbour"] {
        db.exec(&format!("insert into {s}.{t} default values"))
            .await
            .unwrap();
    }
    let rows = [
        format!(
            "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) values (1, 'Kestrel', {}), (1, 'Silver Dawn', {})",
            r("1958-06-14", Some("1974-03-01")),
            r("1974-03-01", None)
        ),
        format!(
            "insert into {s}.vs_typ_vessel_vessel_type (vs_id, vty_id, valid_during) values (1, {}, {}), (1, {}, {})",
            knot("Trawler"),
            r("1958-06-14", Some("1981-09-20")),
            knot("Purse seiner"),
            r("1981-09-20", None)
        ),
        format!(
            "insert into {s}.vs_len_vessel_length_m (vs_id, value, valid_during) values (1, 48.2, {}), (1, 54.0, {})",
            r("1958-06-14", Some("1981-09-20")),
            r("1981-09-20", None)
        ),
        format!(
            "insert into {s}.vs_is_home_port_of_hb (vs_id, hb_id, valid_during) values (1, 1, {}), (1, 2, {})",
            r("1958-06-14", Some("1979-05-02")),
            r("1979-05-02", None)
        ),
        format!("insert into {s}.vs_blt_vessel_year_built (vs_id, value) values (1, 1958)"),
    ];
    for sql in rows {
        db.exec(&sql).await.unwrap();
    }
    db
}

/// One row of `pvs_vessel(ts)` for vessel 1 as `name|type|length|home_port|year`.
async fn pit(db: &TestDb, ts: &str) -> String {
    let s = db.schema();
    db.strings(&format!(
        "select concat_ws('|', coalesce(name,'-'), coalesce(vessel_type,'-'), coalesce(length_m::text,'-'), \
         coalesce(home_port_id::text,'-'), coalesce(year_built::text,'-')) \
         from {s}.pvs_vessel('{ts} 00:00+00') where vs_id = 1"
    ))
    .await
    .remove(0)
}

#[tokio::test]
#[ignore = "needs database"]
async fn latest_view_shows_the_open_rows() {
    let db = kestrel().await;
    let s = db.schema();
    let row = db
        .strings(&format!(
            "select concat_ws('|', name, vessel_type, length_m::text, home_port_id::text, year_built::text) \
             from {s}.lvs_vessel where vs_id = 1"
        ))
        .await;
    assert_eq!(row, ["Silver Dawn|Purse seiner|54.0|2|1958"]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn anchors_without_values_appear_with_nulls() {
    let db = kestrel().await;
    let s = db.schema();
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from {s}.lvs_vessel"))
            .await,
        2
    );
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.lvs_vessel where vs_id = 2 and name is null \
             and vessel_type is null and length_m is null and home_port_id is null and year_built is null"
        ))
        .await,
        1
    );
    // A value that was never recorded stays NULL in every state.
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.lvs_vessel where flag is not null"
        ))
        .await,
        0
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn point_in_time_at_interval_boundaries() {
    let db = kestrel().await;
    // Ranges are [from, to): the new value applies at the instant of the change.
    assert_eq!(pit(&db, "1974-02-28").await, "Kestrel|Trawler|48.2|1|1958");
    assert_eq!(
        pit(&db, "1974-03-01").await,
        "Silver Dawn|Trawler|48.2|1|1958"
    );
    assert_eq!(
        pit(&db, "1979-05-01").await,
        "Silver Dawn|Trawler|48.2|1|1958"
    );
    assert_eq!(
        pit(&db, "1979-05-02").await,
        "Silver Dawn|Trawler|48.2|2|1958"
    );
    assert_eq!(
        pit(&db, "1981-09-19").await,
        "Silver Dawn|Trawler|48.2|2|1958"
    );
    assert_eq!(
        pit(&db, "1981-09-20").await,
        "Silver Dawn|Purse seiner|54.0|2|1958"
    );
    // The first valid instant, and the day before.
    assert_eq!(pit(&db, "1958-06-14").await, "Kestrel|Trawler|48.2|1|1958");
    assert_eq!(
        pit(&db, "1958-06-13").await,
        "-|-|-|-|1958",
        "static values have no time"
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn latest_equals_the_far_future_and_the_open_rows() {
    let db = kestrel().await;
    let s = db.schema();
    for (a, b) in [
        ("lvs_vessel", "pvs_vessel('2100-01-01')"),
        ("pvs_vessel('2100-01-01')", "lvs_vessel"),
    ] {
        assert_eq!(
            db.scalar_i64(&format!(
                "select count(*) from (select * from {s}.{a} except select * from {s}.{b}) x"
            ))
            .await,
            0
        );
    }
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_future_dated_row_is_latest_but_not_valid_now() {
    let db = kestrel().await;
    let s = db.schema();
    db.exec(&format!("insert into {s}.vs_flg_vessel_flag (vs_id, value, valid_during) values (1, 'NO', tstzrange('2100-01-01 00:00+00', null))"))
        .await
        .unwrap();
    assert_eq!(
        db.strings(&format!("select flag from {s}.lvs_vessel where vs_id = 1"))
            .await,
        ["NO"]
    );
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.pvs_vessel(now()) where vs_id = 1 and flag is null"
        ))
        .await,
        1
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn difference_reports_only_what_changed() {
    let db = kestrel().await;
    let s = db.schema();
    // 1970 to 1980: renamed and re-ported, same type and length.
    let d = db
        .strings(&format!(
            "select concat_ws('|', name_before, name_after, home_port_id_before::text, home_port_id_after::text, \
             vessel_type_before, vessel_type_after, length_m_before::text, length_m_after::text) \
             from {s}.dvs_vessel('1970-01-01 00:00+00', '1980-01-01 00:00+00')"
        ))
        .await;
    assert_eq!(d, ["Kestrel|Silver Dawn|1|2|Trawler|Trawler|48.2|48.2"]);
    // Nothing changes between 1960 and 1965, and the unchanged vessel 2 never shows.
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.dvs_vessel('1960-01-01 00:00+00', '1965-01-01 00:00+00')"
        ))
        .await,
        0
    );
    // Before the vessel existed to after: everything appears as new.
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.dvs_vessel('1950-01-01 00:00+00', '1960-01-01 00:00+00') \
             where name_before is null and name_after = 'Kestrel'"
        ))
        .await,
        1
    );
    // Same instant twice: no difference.
    assert_eq!(
        db.scalar_i64(&format!(
            "select count(*) from {s}.dvs_vessel('1975-01-01 00:00+00', '1975-01-01 00:00+00')"
        ))
        .await,
        0
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn knot_values_are_resolved_and_navigations_are_to_one() {
    let db = kestrel().await;
    let s = db.schema();
    // Knotted attribute column is the text value, never the key.
    assert_eq!(
        db.strings(&format!(
            "select vessel_type from {s}.lvs_vessel where vs_id = 1"
        ))
        .await,
        ["Purse seiner"]
    );
    // The harbour has many home-fleet vessels, so its surface has no such column.
    let cols = db
        .strings(&format!(
            "select column_name::text from information_schema.columns \
             where table_schema = '{s}' and table_name = 'lhb_harbour' order by ordinal_position"
        ))
        .await;
    assert_eq!(cols, ["hb_id", "depth_m", "locode", "name", "position"]);
}

#[tokio::test]
#[ignore = "needs database"]
async fn functions_work_for_a_model_without_history() {
    let model = AnchorModel::builder("flat")
        .anchor(Anchor::builder("AB", "Thing").attribute(Attribute::stat(
            "NAM",
            "name",
            DataType::Text,
        )))
        .anchor(Anchor::builder("CD", "Bare"))
        .build()
        .unwrap();
    let (db, _, _) = deploy_with(model, AnchorNaming).await;
    let s = db.schema();
    db.exec(&format!("insert into {s}.ab_thing default values"))
        .await
        .unwrap();
    db.exec(&format!(
        "insert into {s}.ab_nam_thing_name (ab_id, value) values (1, 'x')"
    ))
    .await
    .unwrap();
    assert_eq!(
        db.strings(&format!("select name from {s}.pab_thing(now())"))
            .await,
        ["x"]
    );
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from {s}.dab_thing(now(), now())"))
            .await,
        0
    );
    // An anchor with no attributes still has a view and a (never changing) difference.
    db.exec(&format!("insert into {s}.cd_bare default values"))
        .await
        .unwrap();
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from {s}.lcd_bare"))
            .await,
        1
    );
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from {s}.dcd_bare(now(), now())"))
            .await,
        0
    );
}

/// Seeds 100k vessels with history and prints the plans of the read surface (Checkpoint 8).
/// Run `cargo test -p seaorm-anchor-postgres --test integration explain -- --ignored --nocapture`.
#[tokio::test]
#[ignore = "needs database; seeds 100k vessels and prints query plans"]
async fn explain_plans_at_scale() {
    let (db, _) = deploy().await;
    let s = db.schema();
    let db = &db;
    let t = |sql: String| async move { db.exec(&sql).await.unwrap() };
    t(format!(
        "insert into {s}.hb_harbour select from generate_series(1, 1000)"
    ))
    .await;
    t(format!(
        "insert into {s}.vs_vessel select from generate_series(1, 100000)"
    ))
    .await;
    // Two name rows per vessel, the second open. Two type and home-port rows for 60 percent.
    t(format!(
        "insert into {s}.vs_nam_vessel_name (vs_id, value, valid_during) \
         select i, 'Vessel ' || i || ' v1', tstzrange('1990-01-01', '2000-01-01') from generate_series(1, 100000) i \
         union all select i, 'Vessel ' || i || ' v2', tstzrange('2000-01-01', null) from generate_series(1, 100000) i"
    ))
    .await;
    t(format!(
        "insert into {s}.vs_typ_vessel_vessel_type (vs_id, vty_id, valid_during) \
         select i, 1 + i % 7, tstzrange('1990-01-01', '2000-01-01') from generate_series(1, 60000) i \
         union all select i, 1 + (i + 1) % 7, tstzrange('2000-01-01', null) from generate_series(1, 60000) i"
    ))
    .await;
    t(format!(
        "insert into {s}.vs_is_home_port_of_hb (vs_id, hb_id, valid_during) \
         select i, 1 + i % 1000, tstzrange('1990-01-01', '2000-01-01') from generate_series(1, 60000) i \
         union all select i, 1 + (i * 7) % 1000, tstzrange('2000-01-01', null) from generate_series(1, 60000) i"
    ))
    .await;
    t(format!(
        "insert into {s}.vs_blt_vessel_year_built (vs_id, value) select i, 1950 + i % 70 from generate_series(1, 100000) i"
    ))
    .await;
    t("analyze".to_owned()).await;

    let queries = [
        (
            "view by id",
            format!("select * from {s}.lvs_vessel where vs_id = 4999::bigint"),
        ),
        (
            "view by name",
            format!("select vs_id, name from {s}.lvs_vessel where name = 'Vessel 4999 v2'"),
        ),
        (
            "view, first 50",
            format!("select * from {s}.lvs_vessel order by vs_id limit 50"),
        ),
        (
            "point in time by id",
            format!("select * from {s}.pvs_vessel('1995-06-01') where vs_id = 4999::bigint"),
        ),
        (
            "point in time by name",
            format!("select * from {s}.pvs_vessel('1995-06-01') where name = 'Vessel 4999 v1'"),
        ),
        (
            "difference by id",
            format!(
                "select * from {s}.dvs_vessel('1995-06-01', '2005-06-01') where vs_id = 4999::bigint"
            ),
        ),
        (
            "difference, 50 rows",
            format!("select * from {s}.dvs_vessel('1995-06-01', '2005-06-01') limit 50"),
        ),
    ];
    for (label, q) in queries {
        let plan = db
            .strings(&format!(
                "explain (analyze, costs off, timing off, summary on) {q}"
            ))
            .await
            .join("\n");
        println!("### {label}\n{plan}\n");
        if label.ends_with("by id") {
            // Tables the test filled must be reached through their keys. Empty ones
            // (flag, length, IMO number) are legitimately scanned.
            for t in [
                "vs_vessel",
                "vs_nam_vessel_name",
                "vs_typ_vessel_vessel_type",
                "vs_is_home_port_of_hb",
                "vs_blt_vessel_year_built",
            ] {
                assert!(
                    !plan.contains(&format!("Seq Scan on {t} ")),
                    "{label} scans {t}:\n{plan}"
                );
            }
        }
    }
}
