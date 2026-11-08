use seaorm_anchor::prelude::*;

struct Meters(f64);

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    id: AnchorId,
    #[attr(mnemonic = "LEN", historized)]
    length: Meters,
}

fn main() {}
