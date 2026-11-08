//! Application-level read test. Imports only the logical API: it must not need a physical name.
mod common;
use spike::logical::{
    Field, Filter, Vessel, VesselType, build_rewritten, find_rewritten, find_via_view, join_count,
};
use spike::write::{self, NewVessel};

#[tokio::test]
#[ignore = "needs database"]
async fn logical_reads_agree_between_view_and_rewrite() {
    let db = common::db().await;
    let tag = common::unique("app");
    let full = format!("{tag}-full");
    let sparse = format!("{tag}-sparse");
    let id_full = write::create_vessel(
        &db,
        &NewVessel {
            name: Some(full.clone()),
            year_built: Some(1958),
            vessel_type: Some(VesselType::Trawler),
            home_port: None,
        },
        common::year(1958),
    )
    .await
    .unwrap();
    write::retype(
        &db,
        id_full,
        VesselType::PurseSeiner,
        common::year(1981),
        true,
    )
    .await
    .unwrap();
    let id_sparse = write::create_vessel(
        &db,
        &NewVessel {
            name: Some(sparse.clone()),
            ..Default::default()
        },
        common::year(2000),
    )
    .await
    .unwrap();

    let all = [
        Field::Name,
        Field::YearBuilt,
        Field::VesselType,
        Field::HomePort,
    ];

    let v: Vec<Vessel> = find_via_view(&db, Some(&Filter::NameEq(full.clone())), false, 10)
        .await
        .unwrap();
    assert_eq!(
        v,
        vec![Vessel {
            id: id_full,
            name: Some(full.clone()),
            year_built: Some(1958),
            vessel_type: Some(VesselType::PurseSeiner),
            home_port_id: None
        }]
    );
    let r = find_rewritten(&db, &all, Some(&Filter::NameEq(full.clone())), false, 10)
        .await
        .unwrap();
    assert_eq!(v, r);

    // Missing attribute rows map to None.
    let s = find_rewritten(&db, &all, Some(&Filter::NameEq(sparse.clone())), false, 10)
        .await
        .unwrap();
    assert_eq!(s.len(), 1);
    assert_eq!(
        (s[0].id, s[0].year_built, s[0].vessel_type),
        (id_sparse, None, None)
    );
    assert_eq!(
        s,
        find_via_view(&db, Some(&Filter::NameEq(sparse)), false, 10)
            .await
            .unwrap()
    );

    // Filters on other attributes agree too.
    for f in [
        Filter::TypeEq(VesselType::PurseSeiner),
        Filter::YearBetween(1958, 1958),
    ] {
        let a = find_via_view(&db, Some(&f), false, 1000).await.unwrap();
        let b = find_rewritten(&db, &all, Some(&f), false, 1000)
            .await
            .unwrap();
        assert_eq!(a, b, "{f:?}");
        assert!(a.iter().any(|x| x.id == id_full));
    }
}

#[test]
fn rewrite_stays_within_join_budget() {
    // Selecting and filtering on name alone must not touch any other attribute table.
    let q = build_rewritten(&[Field::Name], Some(&Filter::NameEq("x".into())), false, 10);
    assert_eq!(join_count(&q), 1, "name only: one attribute join");
    let q = build_rewritten(&[], None, false, 10);
    assert_eq!(join_count(&q), 0, "id only: no joins");
    let q = build_rewritten(
        &[Field::Name, Field::VesselType],
        Some(&Filter::TypeEq(VesselType::Trawler)),
        false,
        10,
    );
    assert_eq!(join_count(&q), 3, "name + knotted type: name, type, knot");
}
