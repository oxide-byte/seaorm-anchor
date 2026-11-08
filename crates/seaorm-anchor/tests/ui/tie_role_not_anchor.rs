use seaorm_anchor::prelude::*;

struct NotAnAnchor;

#[derive(Tie)]
struct Link {
    #[role(anchor = NotAnAnchor, identifier)]
    a: AnchorId,
    #[role(anchor = NotAnAnchor)]
    b: AnchorId,
}

fn main() {}
