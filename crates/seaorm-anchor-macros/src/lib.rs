//! Derive macros for seaorm-anchor.
//!
//! They are sugar over the builder API of `seaorm-anchor-model`: the generated code builds the
//! same metamodel, and a test requires the same fingerprint. Use them through the
//! `seaorm-anchor` crate, which the generated code refers to.
//!
//! - `#[derive(Knot)]` on an enum: `#[knot(mnemonic = "VTY", descriptor = "VesselType")]`, and
//!   `#[knot(label = "...")]` on a variant. The label defaults to the variant name in
//!   sentence case (`PurseSeiner` is `Purse seiner`).
//! - `#[derive(Anchor)]` on a struct with a key field `id: AnchorId`:
//!   `#[anchor(mnemonic = "VS", descriptor = "Vessel")]`, and on each field
//!   `#[attr(mnemonic = "NAM", historized | static, knot = Knot, datatype = "...", descriptor = "...")]`.
//!   `Option` fields are optional attributes.
//! - `#[derive(Tie)]` on a struct with one field per role:
//!   `#[tie(descriptor = "isHomePortOf", historized)]` and
//!   `#[role(anchor = Anchor | knot = Knot, identifier, navigates = "...", name = "...")]`.
use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod anchor;
mod knot;
mod tie;
mod types;
mod util;

fn finish(result: syn::Result<proc_macro2::TokenStream>) -> TokenStream {
    result.unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Derive `KnotDef`, `KnotEnum` and `From<Self> for Value` for an enum.
#[proc_macro_derive(Knot, attributes(knot))]
pub fn derive_knot(input: TokenStream) -> TokenStream {
    finish(knot::expand(&parse_macro_input!(input as DeriveInput)))
}

/// Derive `AnchorDef`, `FromRow`, `LogicalEntity` and a column module for a struct.
#[proc_macro_derive(Anchor, attributes(anchor, attr))]
pub fn derive_anchor(input: TokenStream) -> TokenStream {
    finish(anchor::expand(&parse_macro_input!(input as DeriveInput)))
}

/// Derive `TieDef` for a struct.
#[proc_macro_derive(Tie, attributes(tie, role))]
pub fn derive_tie(input: TokenStream) -> TokenStream {
    finish(tie::expand(&parse_macro_input!(input as DeriveInput)))
}
