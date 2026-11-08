use seaorm_anchor::prelude::*;

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    #[attr(mnemonic = "NAM", historized)]
    name: String,
}

fn main() {}
