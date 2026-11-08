use seaorm_anchor::prelude::*;

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    id: AnchorId,
    #[attr(mnemonic = "LEN", historized, datatype = "number")]
    length: String,
}

fn main() {}
