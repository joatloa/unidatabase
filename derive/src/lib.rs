//! `#[derive(FromRow)]` for Unidatabase. Use it through Unidatabase's `derive`
//! feature.

#![deny(missing_docs)]

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, LitStr, ext::IdentExt, parse_macro_input, parse_quote};

// -------------------- Derive Macro --------------------

/// Implements `unidatabase::FromRow` for a struct with named fields.
///
/// Each field is read from the column of the same name, or from the one given
/// by `#[unidatabase(rename = "...")]`. Other columns are ignored.
#[proc_macro_derive(FromRow, attributes(unidatabase))]
pub fn from_row(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

// -------------------- Expansion --------------------

fn expand(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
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

    // ----- Read Fields
    let mut generics = input.generics.clone();
    let mut reads = Vec::new();

    for field in &fields.named {
        let ident = field.ident.as_ref().ok_or_else(unsupported)?;
        // `r#type` reads the column `type`.
        let mut column = ident.unraw().to_string();

        for attribute in &field.attrs {
            if !attribute.path().is_ident("unidatabase") {
                continue;
            }
            attribute.parse_nested_meta(|meta| {
                if !meta.path.is_ident("rename") {
                    return Err(meta.error("expected `rename = \"...\"`"));
                }
                column = meta.value()?.parse::<LitStr>()?.value();
                Ok(())
            })?;
        }

        if !input.generics.params.is_empty() {
            let ty = &field.ty;
            generics
                .make_where_clause()
                .predicates
                .push(parse_quote!(#ty: ::unidatabase::FromValue));
        }
        reads.push(quote!(#ident: row.try_get(#column)?));
    }

    // ----- Build Implementation
    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = generics.split_for_impl();

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::unidatabase::FromRow for #name #type_generics #where_clause {
            fn from_row(
                row: ::unidatabase::DynamicRow,
            ) -> ::core::result::Result<Self, ::unidatabase::DecodeError> {
                ::core::result::Result::Ok(Self { #(#reads),* })
            }
        }
    })
}
