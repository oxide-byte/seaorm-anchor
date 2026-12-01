//! Text that tries to break out of SQL, through every path that carries text: DDL, the model
//! history, writes and reads. Run with `just test-integration`.
use seaorm_anchor_migration::{initial, recorded, verify};
use seaorm_anchor_model::{Anchor, AnchorModel, AnchorNaming, Attribute, DataType, Knot};
use seaorm_anchor_orm::{Catalog, Filter};
use seaorm_anchor_testing::TestDb;

/// Values that are special to SQL, dollar quoting, JSON, or text handling.
const NASTY: [&str; 12] = [
    "it's",
    r"back\slash",
    r"\'",
    r"ends with a backslash\",
    "'; drop table victims; --",
    "$$ close the body $$",
    "$anchor$ the registry's own tag $anchor$",
    "\"double\" and {\"json\": [1, 2]}",
    "line\nbreak\ttab",
    "ünïcödé ✓ 日本語 🚢",
    "%_ like wildcards",
    "",
];

fn model(schema: &str) -> AnchorModel {
    AnchorModel::builder(schema)
        .knot(Knot::builder("KND", "Kind").values(NASTY.iter().copied().filter(|s| !s.is_empty())))
        .anchor(
            Anchor::builder("TH", "Thing")
                .attribute(Attribute::historized("NAM", "name", DataType::Text).required())
                .attribute(Attribute::stat_knot("KN", "kind", "KND")),
        )
        .build()
        .unwrap()
}

#[tokio::test]
#[ignore = "needs database"]
async fn hostile_text_survives_ddl_the_model_history_and_the_runtime() {
    let db = TestDb::new().await;
    let m = model(db.schema());
    db.run(&initial(&m, &AnchorNaming).unwrap().up_sql())
        .await
        .unwrap();

    // The model history keeps the labels exactly, and the database still matches the model.
    let r = recorded(&db.conn, db.schema()).await.unwrap().unwrap();
    assert_eq!(r.model.fingerprint(), m.fingerprint());
    verify(&db.conn, &m, &AnchorNaming).await.unwrap();

    // The seeded knot values are the labels, byte for byte.
    let s = db.schema();
    let stored = db
        .strings(&format!("select value from {s}.knd_kind order by knd_id"))
        .await;
    assert_eq!(
        stored,
        NASTY
            .iter()
            .copied()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
    );

    // Writes bind values, reads return them unchanged, filters match them.
    let c = Catalog::new(m, AnchorNaming).unwrap();
    let thing = c.entity("Thing").unwrap();
    for (i, text) in NASTY.iter().enumerate() {
        let mut insert = thing.insert().set("name", *text);
        if !text.is_empty() {
            insert = insert.set("kind", *text);
        }
        let id = insert.exec(&db.conn).await.unwrap();
        let row = thing.find_by_id(id).one(&db.conn).await.unwrap().unwrap();
        assert_eq!(
            row.value::<String>("name").unwrap().as_deref(),
            Some(*text),
            "value {i}"
        );
        if !text.is_empty() {
            assert_eq!(row.value::<String>("kind").unwrap().as_deref(), Some(*text));
            let found = thing
                .find()
                .filter(Filter::eq("name", *text))
                .filter(Filter::eq("kind", *text))
                .count(&db.conn)
                .await
                .unwrap();
            assert_eq!(found, 1, "filter for {text:?}");
        }
    }
    // A like pattern is data, not syntax: it matches only what it says.
    assert_eq!(
        thing
            .find()
            .filter(Filter::like("name", "%_ like wildcards"))
            .count(&db.conn)
            .await
            .unwrap(),
        1
    );
    // The tables are all still there.
    assert_eq!(
        db.scalar_i64(&format!("select count(*) from information_schema.tables where table_schema = '{s}' and table_name = 'victims'")).await,
        0
    );
}

#[tokio::test]
#[ignore = "needs database"]
async fn a_unicode_schema_and_descriptor_cannot_be_used_to_escape() {
    // Descriptors are checked, so the only way in is through values. These are rejected early.
    assert!(seaorm_anchor_model::Descriptor::new("name\"; drop table x; --").is_err());
    assert!(seaorm_anchor_model::Mnemonic::new("N'M").is_err());
    let invalid = AnchorModel::builder("m\"x")
        .anchor(Anchor::builder("AB", "Thing"))
        .build();
    assert!(invalid.is_err());
}
