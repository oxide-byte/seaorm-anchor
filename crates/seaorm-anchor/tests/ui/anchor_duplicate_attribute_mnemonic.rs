use seaorm_anchor::prelude::*;

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    id: AnchorId,
    #[attr(mnemonic = "NAM", historized)]
    name: String,
    #[attr(mnemonic = "nam", static)]
    flag: Option<String>,
}

fn main() {}
