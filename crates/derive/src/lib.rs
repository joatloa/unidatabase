//! `#[derive(FromRow)]` for Unidatabase. Use it through Unidatabase's `derive`
//! feature.

#![deny(missing_docs)]

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{
    Data, DeriveInput, Field, Fields, LitStr, Type, ext::IdentExt, parse_macro_input, parse_quote,
};

// -------------------- Derive Macro --------------------

/// Implements `unidatabase::FromRow` for a struct with named fields.
///
/// Each field is read from the column of the same name. Other columns are
/// ignored. These attributes change how a field is read:
///
/// - `#[unidatabase(rename = "...")]` reads the column with that name.
/// - `#[unidatabase(default)]` uses `Default` if there is no such column. A
///   `NULL` is still an error unless the field is an `Option`.
/// - `#[unidatabase(skip)]` always uses `Default`.
/// - `#[unidatabase(flatten)]` reads a nested `FromRow` type from the same row.
/// - `#[unidatabase(try_from = "Type")]` reads a `Type` and converts it with
///   `TryFrom`, whose error must implement `Display`.
#[proc_macro_derive(FromRow, attributes(unidatabase))]
pub fn from_row(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

// -------------------- Attributes --------------------

#[derive(Default)]
struct Options {
    rename: Option<String>,
    default: bool,
    skip: bool,
    flatten: bool,
    try_from: Option<Type>,
}

impl Options {
    fn parse(field: &Field) -> syn::Result<Self> {
        let mut options = Self::default();

        for attribute in &field.attrs {
            if !attribute.path().is_ident("unidatabase") {
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    options.rename = Some(meta.value()?.parse::<LitStr>()?.value());
                } else if meta.path.is_ident("default") {
                    options.default = true;
                } else if meta.path.is_ident("skip") {
                    options.skip = true;
                } else if meta.path.is_ident("flatten") {
                    options.flatten = true;
                } else if meta.path.is_ident("try_from") {
                    options.try_from = Some(meta.value()?.parse::<LitStr>()?.parse()?);
                } else {
                    return Err(meta.error(
                        "expected `rename = \"...\"`, `default`, `skip`, `flatten` or \
                         `try_from = \"...\"`",
                    ));
                }
                Ok(())
            })?;
        }

        let reads_column =
            options.rename.is_some() || options.default || options.try_from.is_some();
        if options.skip && (options.flatten || reads_column) || options.flatten && reads_column {
            return Err(syn::Error::new_spanned(
                field,
                "`skip` and `flatten` cannot be combined with other attributes",
            ));
        }

        Ok(options)
    }
}

// -------------------- Expansion --------------------

fn expand(input: DeriveInput) -> syn::Result<Tokens> {
    // ----- Validate Input Shape
    let unsupported = || {
        syn::Error::new_spanned(
            &input.ident,
            "FromRow can only be derived for a struct with named fields",
        )
    };
    let Data::Struct(data) = &input.data else {
        return Err(unsupported());
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(unsupported());
    };

    // ----- Read Attributes
    let mut parsed = Vec::new();
    for field in &fields.named {
        let ident = field.ident.as_ref().ok_or_else(unsupported)?;
        let options = Options::parse(field)?;
        // `r#type` reads the column `type`.
        let column = match &options.rename {
            Some(name) => name.clone(),
            None => ident.unraw().to_string(),
        };
        parsed.push((ident, &field.ty, options, column));
    }

    // Which columns a flattened type reads is unknown, so nothing may be moved
    // out of the row before it. The last one receives the row itself.
    let last_flattened = parsed
        .iter()
        .rposition(|(_, _, options, _)| options.flatten);
    let is_column = |options: &Options| !options.flatten && !options.skip;

    // ----- Read Fields
    let mut generics = input.generics.clone();
    let mut reads = Vec::new();
    let mut last_read = None;
    let mut values = Vec::new();

    for (index, (ident, ty, options, column)) in parsed.iter().enumerate() {
        let read_type: &Type = options.try_from.as_ref().unwrap_or(ty);
        let (bound, read) = if options.skip {
            (
                quote!(::core::default::Default),
                quote!(::core::default::Default::default()),
            )
        } else if options.flatten {
            let row = if last_flattened == Some(index) {
                quote!(row)
            } else {
                quote!(::core::clone::Clone::clone(&row))
            };
            (
                quote!(::unidatabase::FromRow),
                quote!(<#ty as ::unidatabase::FromRow>::from_row(#row)?),
            )
        } else {
            // Another field may read the same column later.
            let read_again = parsed[index + 1..]
                .iter()
                .any(|(_, _, options, other)| is_column(options) && other == column);
            let method = if last_flattened.is_some() || read_again {
                quote!(try_get)
            } else {
                quote!(try_take)
            };
            let mut read = quote!(row.#method::<#read_type>(#column)?);
            if options.try_from.is_some() {
                read = quote! {
                    <#ty as ::core::convert::TryFrom<#read_type>>::try_from(#read).map_err(
                        |error| ::unidatabase::DecodeError::new(
                            ::std::format!("column `{}`: {}", #column, error),
                        ),
                    )?
                };
            }
            if options.default {
                read = quote! {
                    if row.get(#column).is_some() {
                        #read
                    } else {
                        ::core::default::Default::default()
                    }
                };
            }
            (quote!(::unidatabase::FromValue), read)
        };

        if !input.generics.params.is_empty() {
            let predicates = &mut generics.make_where_clause().predicates;
            predicates.push(parse_quote!(#read_type: #bound));
            if options.default {
                predicates.push(parse_quote!(#ty: ::core::default::Default));
            }
        }

        // Fields keep their order, except that the row is moved last.
        // Renamed, because a field can be called `row`.
        let local = format_ident!("__{}", ident.unraw());
        let read = quote!(let #local = #read;);
        values.push(quote!(#ident: #local));
        if last_flattened == Some(index) {
            last_read = Some(read);
        } else {
            reads.push(read);
        }
    }
    reads.extend(last_read);

    // ----- Build Implementation
    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::unidatabase::FromRow for #name #type_generics #where_clause {
            #[allow(unused_mut, unused_variables)]
            fn from_row(
                mut row: ::unidatabase::DynamicRow,
            ) -> ::core::result::Result<Self, ::unidatabase::DecodeError> {
                #(#reads)*
                ::core::result::Result::Ok(Self { #(#values),* })
            }
        }
    })
}
