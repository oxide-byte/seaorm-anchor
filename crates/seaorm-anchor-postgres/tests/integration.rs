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
            "select count(*) from information_schema.tables where table_schema = '{}'",
            db.schema()
        ))
        .await;
    assert_eq!(n as usize, p.tables.len());
    assert_eq!(n, 28);

    let (db, _, p) = deploy_with(maritime(), ReadableNaming).await;
    let n = db
        .scalar_i64(&format!(
            "select count(*) from information_schema.tables where table_schema = '{}'",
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
