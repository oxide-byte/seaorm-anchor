//! Traits that Rust types implement to describe model parts. The derive macros of
//! `seaorm-anchor-macros` implement them, and so can hand-written code.
use crate::anchor::AnchorBuilder;
use crate::knot::KnotBuilder;
use crate::model::ModelBuilder;
use crate::tie::TieBuilder;

/// A Rust type that describes a knot, usually an enum with `#[derive(Knot)]`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a knot",
    label = "not a knot",
    note = "derive `Knot` for an enum with `#[knot(mnemonic = \"...\")]`, or implement `KnotDef`"
)]
pub trait KnotDef {
    /// The knot mnemonic as written.
    const MNEMONIC: &'static str;
    /// The knot as a builder.
    fn knot() -> KnotBuilder;
}

/// A Rust type that describes an anchor, usually a struct with `#[derive(Anchor)]`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an anchor",
    label = "not an anchor",
    note = "derive `Anchor` for a struct with `#[anchor(mnemonic = \"...\")]`, or implement `AnchorDef`"
)]
pub trait AnchorDef {
    /// The anchor mnemonic as written.
    const MNEMONIC: &'static str;
    /// The anchor descriptor as written.
    const DESCRIPTOR: &'static str;
    /// The anchor with its attributes as a builder.
    fn anchor() -> AnchorBuilder;
}

/// A Rust type that describes a tie, usually a struct with `#[derive(Tie)]`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a tie",
    label = "not a tie",
    note = "derive `Tie` for a struct with `#[tie(...)]`, or implement `TieDef`"
)]
pub trait TieDef {
    /// The tie with its roles as a builder.
    fn tie() -> TieBuilder;
}

impl ModelBuilder {
    /// Add the knot that `K` describes.
    #[must_use]
    pub fn with_knot<K: KnotDef>(self) -> Self {
        self.knot(K::knot())
    }

    /// Add the anchor that `A` describes.
    #[must_use]
    pub fn with_anchor<A: AnchorDef>(self) -> Self {
        self.anchor(A::anchor())
    }

    /// Add the tie that `T` describes.
    #[must_use]
    pub fn with_tie<T: TieDef>(self) -> Self {
        self.tie(T::tie())
    }
}
