//! Prints the migration between two maritime versions and the errors for forbidden changes.
//! Run: `cargo run -p seaorm-anchor-migration --example evolution`
use seaorm_anchor_migration::{Force, evolve};
use seaorm_anchor_model::AnchorNaming;
use seaorm_anchor_model::fixtures::maritime_version;
use serde_json::json;

fn main() {
    let (v1, v2) = (maritime_version(1), maritime_version(2));
    let evolution = evolve(&v1, &AnchorNaming, &v2, &AnchorNaming, &Force::none()).unwrap();
    println!("changes:");
    for c in &evolution.changes {
        println!("  {c}");
    }
    println!("\n{}", evolution.script());

    // A rename and a removal, written as edits of version 1.
    let edit = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut v = serde_json::to_value(&v1).unwrap();
        v["version"] = json!(2);
        f(&mut v);
        serde_json::from_value::<seaorm_anchor_model::AnchorModel>(v).unwrap()
    };
    let attribute = |v: &mut serde_json::Value, m: &str| {
        let vessel = v["anchors"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["mnemonic"] == "VS")
            .unwrap();
        vessel["attributes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["mnemonic"] == m)
            .unwrap()
            .clone()
    };
    let renamed = edit(&|v| {
        let _ = attribute(v, "NAM");
        v["anchors"][0]["attributes"][0]["descriptor"] = json!("title");
    });
    println!(
        "--- rename:\n{}\n",
        evolve(&v1, &AnchorNaming, &renamed, &AnchorNaming, &Force::all()).unwrap_err()
    );
    let remnemonic = edit(&|v| {
        let vessel = v["anchors"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["mnemonic"] == "VS")
            .unwrap();
        vessel["attributes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|a| a["mnemonic"] == "FLG")
            .unwrap()["mnemonic"] = json!("FLX");
    });
    println!(
        "--- new mnemonic:\n{}",
        evolve(
            &v1,
            &AnchorNaming,
            &remnemonic,
            &AnchorNaming,
            &Force::none()
        )
        .unwrap_err()
    );
}
