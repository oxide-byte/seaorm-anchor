use proc_macro2::TokenStream;
use quote::quote;
use seaorm_anchor_model::{Descriptor, Mnemonic};
use syn::{GenericArgument, LitStr, PathArguments, Type};

/// The path generated code uses to reach the facade crate.
pub fn krate() -> TokenStream {
    quote!(::seaorm_anchor)
}

/// A mnemonic string literal, checked with the model's rules, as written upper-case.
pub fn mnemonic(lit: &LitStr) -> syn::Result<String> {
    Mnemonic::new(&lit.value())
        .map(|m| m.as_str().to_owned())
        .map_err(|e| {
            syn::Error::new(
                lit.span(),
                format!("invalid mnemonic {:?}: {e}", lit.value()),
            )
        })
}

/// A descriptor string, checked with the model's rules.
pub fn descriptor(s: &str, span: proc_macro2::Span) -> syn::Result<Descriptor> {
    Descriptor::new(s).map_err(|e| syn::Error::new(span, format!("invalid descriptor {s:?}: {e}")))
}

/// `PurseSeiner` becomes `Purse seiner`.
pub fn label_of(ident: &str, span: proc_macro2::Span) -> syn::Result<String> {
    let snake = descriptor(ident, span)?.snake_case();
    let mut words = snake.split('_').filter(|w| !w.is_empty());
    let first = words.next().unwrap_or_default();
    let mut label = String::new();
    let mut chars = first.chars();
    if let Some(c) = chars.next() {
        label.extend(c.to_uppercase());
        label.push_str(chars.as_str());
    }
    for w in words {
        label.push(' ');
        label.push_str(w);
    }
    Ok(label)
}

/// `length_m` becomes `LengthM`.
pub fn pascal_case(s: &str) -> String {
    s.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// For `Option<T>` the `T`, otherwise `None`.
pub fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(p) = ty else { return None };
    let seg = p.path.segments.last()?;
    if seg.ident != "Option" {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &seg.arguments else {
        return None;
    };
    match args.args.first()? {
        GenericArgument::Type(t) => Some(t),
        _ => None,
    }
}

/// Parse one `name = "literal"` option value.
pub fn str_value(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<LitStr> {
    meta.value()?.parse()
}
