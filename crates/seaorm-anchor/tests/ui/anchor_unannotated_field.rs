use seaorm_anchor::prelude::*;

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    id: AnchorId,
    name: String,
}

fn main() {}
