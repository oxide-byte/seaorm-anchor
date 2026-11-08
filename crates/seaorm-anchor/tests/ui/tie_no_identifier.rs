use seaorm_anchor::prelude::*;

#[derive(Tie)]
struct Link {
    #[role(anchor = A)]
    a: AnchorId,
    #[role(anchor = A)]
    b: AnchorId,
}

#[derive(Anchor)]
#[anchor(mnemonic = "AA")]
struct A { id: AnchorId }

fn main() {}
