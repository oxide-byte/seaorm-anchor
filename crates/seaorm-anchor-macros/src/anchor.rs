use crate::types::{datatype_for, parse_datatype};
use crate::util::{descriptor, krate, mnemonic, option_inner, pascal_case, str_value};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Ident, LitStr, Path, Type};

struct Attr<'a> {
    field: &'a Ident,
    inner: &'a Type,
    optional: bool,
    mnemonic: String,
    descriptor: String,
    snake: String,
    historized: bool,
    knot: Option<Path>,
    datatype: TokenStream,
}

struct Parsed {
    historized: bool,
    stat: bool,
    mnemonic: Option<LitStr>,
    descriptor: Option<LitStr>,
    knot: Option<Path>,
    datatype: Option<LitStr>,
}

fn parse_attr(attr: &syn::Attribute) -> syn::Result<Parsed> {
    let mut p = Parsed {
        historized: false,
        stat: false,
        mnemonic: None,
        descriptor: None,
        knot: None,
        datatype: None,
    };
    attr.parse_nested_meta(|meta| {
        let path = &meta.path;
        if path.is_ident("mnemonic") {
            p.mnemonic = Some(str_value(&meta)?);
        } else if path.is_ident("descriptor") {
            p.descriptor = Some(str_value(&meta)?);
        } else if path.is_ident("historized") {
            p.historized = true;
        } else if path.is_ident("static") || path.is_ident("r#static") {
            p.stat = true;
        } else if path.is_ident("knot") {
            p.knot = Some(meta.value()?.parse()?);
        } else if path.is_ident("datatype") {
            p.datatype = Some(str_value(&meta)?);
        } else {
            return Err(meta.error(
                "unknown option, expected `mnemonic`, `historized`, `static`, `knot`, `datatype` or `descriptor`",
            ));
        }
        Ok(())
    })?;
    Ok(p)
}

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let k = krate();
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Anchor` can only be derived for a struct with named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Anchor` needs named fields",
        ));
    };

    let mut mnemonic_lit = None;
    let mut descriptor_lit = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("anchor")) {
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
    let anchor_mnemonic = mnemonic(mnemonic_lit.as_ref().ok_or_else(|| {
        syn::Error::new_spanned(
            &input.ident,
            "an anchor needs a mnemonic: add `#[anchor(mnemonic = \"VS\")]`",
        )
    })?)?;
    let anchor_descriptor = descriptor_lit
        .as_ref()
        .map_or_else(|| name.to_string(), LitStr::value);
    let anchor_snake = descriptor(
        &anchor_descriptor,
        descriptor_lit.as_ref().map_or(name.span(), LitStr::span),
    )?
    .snake_case();

    let mut key = None;
    let mut attrs: Vec<Attr<'_>> = Vec::new();
    for field in &fields.named {
        let ident = field.ident.as_ref().expect("named field");
        let Some(attr) = field.attrs.iter().find(|a| a.path().is_ident("attr")) else {
            if ident == "id" {
                key = Some(());
                continue;
            }
            return Err(syn::Error::new_spanned(
                field,
                format!(
                    "add `#[attr(mnemonic = \"...\", historized)]` or `#[attr(mnemonic = \"...\", static)]` to `{ident}`, or remove the field"
                ),
            ));
        };
        let p = parse_attr(attr)?;
        let mnemonic_lit = p.mnemonic.ok_or_else(|| {
            syn::Error::new_spanned(
                attr,
                "an attribute needs a mnemonic: add `mnemonic = \"NAM\"`",
            )
        })?;
        let attr_mnemonic = mnemonic(&mnemonic_lit)?;
        if let Some(first) = attrs.iter().find(|a| a.mnemonic == attr_mnemonic) {
            return Err(syn::Error::new(
                mnemonic_lit.span(),
                format!(
                    "the mnemonic {attr_mnemonic} is already used by `{}`",
                    first.field
                ),
            ));
        }
        let historized = match (p.historized, p.stat) {
            (true, false) => true,
            (false, true) => false,
            (true, true) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "an attribute is either `historized` or `static`, not both",
                ));
            }
            (false, false) => {
                return Err(syn::Error::new_spanned(
                    attr,
                    "choose `historized` (keeps history) or `static` (never changes)",
                ));
            }
        };
        let attr_descriptor = p.descriptor.as_ref().map_or_else(
            || ident.to_string().trim_start_matches("r#").to_owned(),
            LitStr::value,
        );
        let snake = descriptor(
            &attr_descriptor,
            p.descriptor.as_ref().map_or(ident.span(), LitStr::span),
        )?
        .snake_case();
        if snake == "id" {
            return Err(syn::Error::new_spanned(
                field,
                "`id` is reserved for the entity key, choose another descriptor",
            ));
        }
        let (inner, optional) = option_inner(&field.ty).map_or((&field.ty, false), |t| (t, true));
        let datatype = match (&p.knot, &p.datatype) {
            (Some(_), Some(d)) => {
                return Err(syn::Error::new(
                    d.span(),
                    "a knotted attribute has no `datatype`, the knot decides",
                ));
            }
            (Some(_), None) => quote!(),
            (None, Some(d)) => parse_datatype(d)?,
            (None, None) => datatype_for(inner).ok_or_else(|| {
                syn::Error::new_spanned(
                    &field.ty,
                    "cannot tell the database type of this field, add `datatype = \"...\"` \
                     (text, bool, smallint, int, bigint, decimal, float, double, date, timestamp, \
                     uuid, json, bytes or custom(<type>)) or `knot = <Knot>`",
                )
            })?,
        };
        attrs.push(Attr {
            field: ident,
            inner,
            optional,
            mnemonic: attr_mnemonic,
            descriptor: attr_descriptor,
            snake,
            historized,
            knot: p.knot,
            datatype,
        });
    }
    if key.is_none() {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "an anchor needs a key field: add `pub id: AnchorId`",
        ));
    }

    let attribute_calls = attrs.iter().map(|a| {
        let (m, d) = (&a.mnemonic, &a.descriptor);
        let ctor = match (&a.knot, a.historized) {
            (Some(knot), true) => quote!(#k::model::Attribute::historized_knot(#m, #d, <#knot as #k::model::KnotDef>::MNEMONIC)),
            (Some(knot), false) => quote!(#k::model::Attribute::stat_knot(#m, #d, <#knot as #k::model::KnotDef>::MNEMONIC)),
            (None, true) => {
                let t = &a.datatype;
                quote!(#k::model::Attribute::historized(#m, #d, #t))
            }
            (None, false) => {
                let t = &a.datatype;
                quote!(#k::model::Attribute::stat(#m, #d, #t))
            }
        };
        let required = (!a.optional).then(|| quote!(.required()));
        quote!(.attribute(#ctor #required))
    });

    let snakes: Vec<&String> = attrs.iter().map(|a| &a.snake).collect();
    let entity_text = anchor_descriptor.clone();
    let field_reads = attrs.iter().map(|a| {
        let (f, s, inner) = (a.field, &a.snake, a.inner);
        let read = if a.knot.is_some() {
            quote!(row.knot::<#inner>(#s)?)
        } else {
            quote!(row.value::<#inner>(#s)?)
        };
        if a.optional {
            quote!(#f: #read)
        } else {
            quote!(#f: #read.ok_or_else(|| #k::orm::ReadError::MissingValue {
                entity: ::std::string::String::from(#entity_text),
                field: ::std::string::String::from(#s),
            })?)
        }
    });
    let change_pairs = attrs.iter().map(|a| {
        let (f, s) = (a.field, &a.snake);
        quote!((#s, #k::orm::Value::from(::core::clone::Clone::clone(&self.#f))))
    });

    let module = format_ident!("{}", anchor_snake);
    let variants: Vec<Ident> = std::iter::once(format_ident!("Id"))
        .chain(
            attrs
                .iter()
                .map(|a| format_ident!("{}", pascal_case(&a.snake))),
        )
        .collect();
    let names: Vec<String> = std::iter::once("id".to_owned())
        .chain(snakes.iter().map(|s| (*s).clone()))
        .collect();

    Ok(quote! {
        #[automatically_derived]
        impl #k::model::AnchorDef for #name {
            const MNEMONIC: &'static str = #anchor_mnemonic;
            const DESCRIPTOR: &'static str = #anchor_descriptor;

            fn anchor() -> #k::model::AnchorBuilder {
                #k::model::Anchor::builder(#anchor_mnemonic, #anchor_descriptor)
                    #(#attribute_calls)*
            }
        }

        #[automatically_derived]
        impl #k::orm::FromRow for #name {
            const FIELDS: &'static [&'static str] = &[#(#snakes),*];

            fn from_row(row: &#k::orm::Row) -> ::core::result::Result<Self, #k::orm::ReadError> {
                ::core::result::Result::Ok(Self {
                    id: row.id(),
                    #(#field_reads,)*
                })
            }
        }

        #[automatically_derived]
        impl #k::orm::LogicalEntity for #name {
            type Column = #module::Column;

            fn changes(&self) -> ::std::vec::Vec<(&'static str, #k::orm::Value)> {
                ::std::vec![#(#change_pairs),*]
            }
        }

        /// Columns of the entity, for filters and ordering.
        #[allow(missing_docs)]
        pub mod #module {
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum Column {
                #(#variants,)*
            }

            impl #k::orm::Column for Column {
                fn name(self) -> &'static str {
                    match self {
                        #(Self::#variants => #names,)*
                    }
                }
            }
        }
    })
}
