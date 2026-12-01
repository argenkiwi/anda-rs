//! Derive macros for `anda`. Use them through the `anda` crate.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, parse_macro_input};

/// Implements `anda::Outcome` for a field-less enum, listing every variant in
/// `ALL`.
///
/// Variants with fields are rejected at compile time.
#[proc_macro_derive(Outcome)]
pub fn derive_outcome(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput), "Outcome")
}

/// Implements `anda::NodeId` for a field-less enum, listing every variant in
/// `ALL`.
#[proc_macro_derive(NodeId)]
pub fn derive_node_id(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput), "NodeId")
}

fn expand(input: DeriveInput, trait_name: &str) -> TokenStream {
    let name = &input.ident;
    let trait_ident = syn::Ident::new(trait_name, name.span());
    let Data::Enum(data) = &input.data else {
        return syn::Error::new_spanned(
            name,
            format!("`{trait_name}` can only be derived for enums"),
        )
        .to_compile_error()
        .into();
    };
    if !input.generics.params.is_empty() {
        return syn::Error::new_spanned(&input.generics, "generic enums are not supported")
            .to_compile_error()
            .into();
    }
    let mut variants = Vec::new();
    for v in &data.variants {
        if !matches!(v.fields, Fields::Unit) {
            return syn::Error::new_spanned(v, "variants must have no fields")
                .to_compile_error()
                .into();
        }
        variants.push(&v.ident);
    }
    quote! {
        impl ::anda::#trait_ident for #name {
            const ALL: &'static [Self] = &[#(Self::#variants),*];
        }
    }
    .into()
}
