use crate::util::krate;
use proc_macro2::TokenStream;
use quote::quote;
use syn::{GenericArgument, LitStr, PathArguments, Type};

/// The model data type for a Rust field type, if it is one of the known ones.
pub fn datatype_for(ty: &Type) -> Option<TokenStream> {
    let k = krate();
    let Type::Path(p) = ty else { return None };
    let seg = p.path.segments.last()?;
    let name = seg.ident.to_string();
    let dt = quote!(#k::model::DataType);
    Some(match name.as_str() {
        "String" => quote!(#dt::Text),
        "bool" => quote!(#dt::Bool),
        "i16" => quote!(#dt::SmallInt),
        "i32" => quote!(#dt::Int),
        "i64" => quote!(#dt::BigInt),
        "f32" => quote!(#dt::Float),
        "f64" => quote!(#dt::Double),
        "Decimal" => quote!(#dt::decimal()),
        "NaiveDate" => quote!(#dt::Date),
        "DateTime" => quote!(#dt::Timestamp),
        "Uuid" => quote!(#dt::Uuid),
        "Value" if p.path.segments.len() > 1 && p.path.segments[0].ident == "serde_json" => {
            quote!(#dt::Json)
        }
        "Vec" => {
            let PathArguments::AngleBracketed(args) = &seg.arguments else {
                return None;
            };
            match args.args.first()? {
                GenericArgument::Type(Type::Path(inner)) if inner.path.is_ident("u8") => {
                    quote!(#dt::Bytes)
                }
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// Parse a `datatype = "..."` option: `text`, `decimal(12,3)`, `custom(point)`, and so on.
pub fn parse_datatype(lit: &LitStr) -> syn::Result<TokenStream> {
    let k = krate();
    let dt = quote!(#k::model::DataType);
    let raw = lit.value();
    let s = raw.trim();
    let bad = || {
        syn::Error::new(
            lit.span(),
            format!(
                "unknown datatype {raw:?}, expected one of: text, bool, smallint, int, bigint, \
                 decimal, decimal(precision,scale), float, double, date, timestamp, uuid, json, \
                 bytes, custom(<postgres type>)"
            ),
        )
    };
    let lower = s.to_ascii_lowercase();
    Ok(match lower.as_str() {
        "text" => quote!(#dt::Text),
        "bool" => quote!(#dt::Bool),
        "smallint" => quote!(#dt::SmallInt),
        "int" => quote!(#dt::Int),
        "bigint" => quote!(#dt::BigInt),
        "decimal" => quote!(#dt::decimal()),
        "float" => quote!(#dt::Float),
        "double" => quote!(#dt::Double),
        "date" => quote!(#dt::Date),
        "timestamp" => quote!(#dt::Timestamp),
        "uuid" => quote!(#dt::Uuid),
        "json" => quote!(#dt::Json),
        "bytes" => quote!(#dt::Bytes),
        _ => {
            if let Some(inner) = lower
                .strip_prefix("decimal(")
                .and_then(|r| r.strip_suffix(')'))
            {
                let (p, sc) = inner.split_once(',').ok_or_else(bad)?;
                let p: u8 = p.trim().parse().map_err(|_| bad())?;
                let sc: u8 = sc.trim().parse().map_err(|_| bad())?;
                quote!(#dt::decimal_ps(#p, #sc))
            } else if s.len() > 8 && s[..7].eq_ignore_ascii_case("custom(") && s.ends_with(')') {
                let inner = s[7..s.len() - 1].trim().to_owned();
                if inner.is_empty() {
                    return Err(bad());
                }
                quote!(#dt::Custom(::std::string::String::from(#inner)))
            } else {
                return Err(bad());
            }
        }
    })
}
