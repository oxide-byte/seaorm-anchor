use seaorm_anchor::prelude::*;

#[derive(Anchor)]
#[anchor(mnemonic = "AA")]
struct A { id: AnchorId }

#[derive(Tie)]
struct Link {
    #[role(anchor = A, identifier)]
    a: AnchorId,
}

fn main() {}
