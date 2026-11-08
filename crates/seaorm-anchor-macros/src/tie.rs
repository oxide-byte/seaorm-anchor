use crate::util::{descriptor, krate, str_value};
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr, Path};

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let k = krate();
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Tie` can only be derived for a struct with named fields, one per role",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Tie` needs named fields",
        ));
    };

    let mut descriptor_lit = None;
    let mut historized = false;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("tie")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("descriptor") {
                descriptor_lit = Some(str_value(&meta)?);
            } else if meta.path.is_ident("historized") {
                historized = true;
            } else {
                return Err(meta.error("unknown option, expected `descriptor` or `historized`"));
            }
            Ok(())
        })?;
    }
    let tie_descriptor = descriptor_lit
        .as_ref()
        .map_or_else(|| name.to_string(), LitStr::value);
    descriptor(
        &tie_descriptor,
        descriptor_lit.as_ref().map_or(name.span(), LitStr::span),
    )?;

    let mut roles = Vec::new();
    let mut identifiers = 0;
    for field in &fields.named {
        let ident = field.ident.as_ref().expect("named field");
        let attr = field
            .attrs
            .iter()
            .find(|a| a.path().is_ident("role"))
            .ok_or_else(|| {
                syn::Error::new_spanned(
                    field,
                    format!("add `#[role(anchor = <Anchor>)]` or `#[role(knot = <Knot>)]` to `{ident}`, or remove the field"),
                )
            })?;
        let mut anchor: Option<Path> = None;
        let mut knot: Option<Path> = None;
        let mut identifier = false;
        let mut navigates: Option<LitStr> = None;
        let mut role_name: Option<LitStr> = None;
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("anchor") {
                anchor = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("knot") {
                knot = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("identifier") {
                identifier = true;
            } else if meta.path.is_ident("navigates") {
                navigates = Some(str_value(&meta)?);
            } else if meta.path.is_ident("name") {
                role_name = Some(str_value(&meta)?);
            } else {
                return Err(meta.error(
                    "unknown option, expected `anchor`, `knot`, `identifier`, `navigates` or `name`",
                ));
            }
            Ok(())
        })?;
        let target = match (anchor, knot) {
            (Some(a), None) => {
                quote!(#k::model::Role::anchor(<#a as #k::model::AnchorDef>::MNEMONIC))
            }
            (None, Some(n)) => quote!(#k::model::Role::knot(<#n as #k::model::KnotDef>::MNEMONIC)),
            (Some(_), Some(_)) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "a role is played by an anchor or a knot, not both",
                ));
            }
            (None, None) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "a role needs `anchor = <Anchor>` or `knot = <Knot>`",
                ));
            }
        };
        if identifier {
            identifiers += 1;
        }
        let identifier = identifier.then(|| quote!(.identifier()));
        let navigates = navigates.map(|n| quote!(.navigates(#n)));
        let role_name = role_name.map(|n| quote!(.named(#n)));
        roles.push(quote!(.role(#target #role_name #identifier #navigates)));
    }
    if roles.len() < 2 {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "a tie needs at least two roles",
        ));
    }
    if identifiers == 0 {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "a tie needs at least one `identifier` role, the side that makes a link unique",
        ));
    }
    let historized = historized.then(|| quote!(.historized()));

    Ok(quote! {
        #[automatically_derived]
        impl #k::model::TieDef for #name {
            fn tie() -> #k::model::TieBuilder {
                #k::model::Tie::builder(#tie_descriptor)
                    #historized
                    #(#roles)*
            }
        }
    })
}
