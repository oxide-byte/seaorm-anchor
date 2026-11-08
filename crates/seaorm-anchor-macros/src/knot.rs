use crate::util::{descriptor, krate, label_of, mnemonic, str_value};
use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields};

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let k = krate();
    let name = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Knot` can only be derived for an enum, one variant per knot value",
        ));
    };

    let mut mnemonic_lit = None;
    let mut descriptor_lit = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("knot")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("mnemonic") {
                mnemonic_lit = Some(str_value(&meta)?);
            } else if meta.path.is_ident("descriptor") {
                descriptor_lit = Some(str_value(&meta)?);
            } else {
                return Err(meta.error("unknown option, expected `mnemonic` or `descriptor`"));
            }
            Ok(())
        })?;
    }
    let mnemonic_lit = mnemonic_lit.ok_or_else(|| {
        syn::Error::new_spanned(
            &input.ident,
            "a knot needs a mnemonic: add `#[knot(mnemonic = \"VTY\")]`",
        )
    })?;
    let mnemonic = mnemonic(&mnemonic_lit)?;
    let descriptor_text = descriptor_lit
        .as_ref()
        .map_or_else(|| name.to_string(), syn::LitStr::value);
    descriptor(
        &descriptor_text,
        descriptor_lit
            .as_ref()
            .map_or(name.span(), syn::LitStr::span),
    )?;

    if data.variants.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "a knot needs at least one value, add a variant",
        ));
    }
    let mut labels: Vec<(String, &syn::Ident)> = Vec::new();
    for v in &data.variants {
        if !matches!(v.fields, Fields::Unit) {
            return Err(syn::Error::new_spanned(
                v,
                "knot values are plain variants, remove the fields",
            ));
        }
        let mut label = None;
        for attr in v.attrs.iter().filter(|a| a.path().is_ident("knot")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("label") {
                    label = Some(str_value(&meta)?.value());
                    Ok(())
                } else {
                    Err(meta.error("unknown option, expected `label`"))
                }
            })?;
        }
        let label = match label {
            Some(l) => l,
            None => label_of(&v.ident.to_string(), v.ident.span())?,
        };
        if let Some((_, first)) = labels.iter().find(|(l, _)| *l == label) {
            return Err(syn::Error::new_spanned(
                v,
                format!(
                    "the label {label:?} is already used by `{first}`, set another with `#[knot(label = \"...\")]`"
                ),
            ));
        }
        labels.push((label, &v.ident));
    }

    let texts = labels.iter().map(|(l, _)| l);
    let from_arms = labels
        .iter()
        .map(|(l, v)| quote!(#l => ::core::option::Option::Some(Self::#v)));
    let label_arms = labels.iter().map(|(l, v)| quote!(Self::#v => #l));

    Ok(quote! {
        #[automatically_derived]
        impl #k::model::KnotDef for #name {
            const MNEMONIC: &'static str = #mnemonic;

            fn knot() -> #k::model::KnotBuilder {
                #k::model::Knot::builder(#mnemonic, #descriptor_text).values([#(#texts),*])
            }
        }

        #[automatically_derived]
        impl #k::orm::KnotEnum for #name {
            fn from_label(label: &str) -> ::core::option::Option<Self> {
                match label {
                    #(#from_arms,)*
                    _ => ::core::option::Option::None,
                }
            }

            fn label(&self) -> &'static str {
                match self {
                    #(#label_arms,)*
                }
            }
        }

        #[automatically_derived]
        impl ::core::convert::From<#name> for #k::orm::Value {
            fn from(v: #name) -> Self {
                #k::orm::Value::Text(::std::string::ToString::to_string(
                    #k::orm::KnotEnum::label(&v),
                ))
            }
        }
    })
}
