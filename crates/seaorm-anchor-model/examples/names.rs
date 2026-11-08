//! Prints every physical name for the maritime model under both presets.
//! Run: `cargo run -p seaorm-anchor-model --example names`
use seaorm_anchor_model::fixtures::maritime;
use seaorm_anchor_model::*;

fn print(model: &AnchorModel, strategy: impl NamingStrategy) {
    let namer = Namer::new(model, strategy).expect("no collisions");
    println!("== {} ==", namer.strategy().id());
    for o in namer.catalog() {
        println!("{:<22} {:<48} {}", format!("{:?}", o.kind), o.owner, o.name);
    }
    println!("fingerprint {}\n", namer.fingerprint());
}

fn main() {
    let model = maritime();
    print(&model, AnchorNaming);
    print(&model, ReadableNaming);
}
