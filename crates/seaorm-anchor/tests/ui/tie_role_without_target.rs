use seaorm_anchor::prelude::*;

#[derive(Tie)]
struct Link {
    #[role(identifier)]
    a: AnchorId,
    #[role(identifier)]
    b: AnchorId,
}

fn main() {}
