use seaorm_anchor::prelude::*;

#[derive(Knot)]
#[knot(mnemonic = "KND")]
enum Kind {
    PurseSeiner,
    #[knot(label = "Purse seiner")]
    Other,
}

fn main() {}
