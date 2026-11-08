use seaorm_anchor::prelude::*;

enum NotAKnot { A }

#[derive(Anchor)]
#[anchor(mnemonic = "VS")]
struct Vessel {
    id: AnchorId,
    #[attr(mnemonic = "TYP", knot = NotAKnot, historized)]
    kind: Option<NotAKnot>,
}

fn main() {}
