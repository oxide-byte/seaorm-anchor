//! The example end to end: migrate, seed the history, run every scenario of the scope.
//! Run with `just test-integration`.
use maritime::model::model_in;
use maritime::{connect, scenarios, seed};
use seaorm_anchor::migration::initial;
use seaorm_anchor::prelude::*;
use seaorm_anchor_testing::{TestDb, database_url};

#[tokio::test]
#[ignore = "needs database"]
async fn the_scenarios_of_the_scope_produce_the_documented_results() {
    let t = TestDb::new().await;
    let model = model_in(t.schema());
    t.run(&initial(&model, &AnchorNaming).unwrap().up_sql())
        .await
        .unwrap();
    let catalog = Catalog::new(model, AnchorNaming).unwrap();
    // The physical entity of the escape hatch finds its table through the search path.
    let db = connect(&database_url(), t.schema()).await.unwrap();

    assert!(
        seed::find(&catalog, &db).await.unwrap().is_none(),
        "nothing seeded yet"
    );
    let ids = seed::seed(&catalog, &db).await.unwrap();
    let found = seed::find(&catalog, &db)
        .await
        .unwrap()
        .expect("the seed is found again");
    assert_eq!((found.kestrel, found.trip), (ids.kestrel, ids.trip));

    let lines = scenarios::run_all(&catalog, &db, &ids).await.unwrap();
    let text = lines.join("\n");
    let has = |s: &str| assert!(text.contains(s), "missing {s:?} in:\n{text}");

    // d) read and filter
    has("built before 1980: Aurora (Longliner)");
    has("built before 1980: Silver Dawn (PurseSeiner)");
    has("harbour Grimsby is 8.5 m deep");

    // f) the timeline of scope §3.2 f
    has("in 1975: Silver Dawn Trawler 48.2 m");
    has("1958-06-14 .. 1974-03-01  Kestrel      Trawler 48.2 m");
    has("1974-03-01 .. 1981-09-20  Silver Dawn  Trawler 48.2 m");
    has("1981-09-20 .. open        Silver Dawn  PurseSeiner 54.0 m");
    has("changed 1970..1980: Silver Dawn (name)");
    has("at least 8 m deep in 1990: Aberdeen, Grimsby, Peterhead");

    // g) relations
    has("Kestrel's home port in 1975: Grimsby");
    has("Kestrel's home port in now: Peterhead");
    has("trip 1 landed 2 catches");
    has("total Atlantic cod: 18400 kg");
    has("total Haddock: 6200 kg");

    // writes
    has("renaming Aurora to Aurora writes: []");
    has("Aurora re-homed to Aberdeen in 1995: true");
    has("Vessel.year_built is static: it already holds 1958 and cannot change to 1960");

    // the escape hatch reads a generated table as a plain SeaORM entity
    has("vs_nam_vessel_name: Kestrel [\"1958-06-14");
    has("vs_nam_vessel_name: Silver Dawn [\"1974-03-01");
}
