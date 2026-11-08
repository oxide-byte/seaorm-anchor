use seaorm_anchor::prelude::*;

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    id: AnchorId,
    #[attr(mnemonic = "NAM", histroized)]
    name: String,
}

fn main() {}
