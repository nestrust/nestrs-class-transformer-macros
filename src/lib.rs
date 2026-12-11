use proc_macro::TokenStream;
use quote::quote;
use syn::parse::Parser;
use syn::{Data, DeriveInput, Fields, Lit, Meta, parse_macro_input};

#[proc_macro_derive(
    TransformDto,
    attributes(expose, exclude, transformer_expose, transformer_exclude)
)]
pub fn derive_transform_dto(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let ident = input.ident;

    let Data::Struct(data) = input.data else {
        return syn::Error::new_spanned(ident, "TransformDto can only be derived for structs")
            .to_compile_error()
            .into();
    };

    let Fields::Named(fields) = data.fields else {
        return syn::Error::new_spanned(ident, "TransformDto requires named struct fields")
            .to_compile_error()
            .into();
    };

    let mut registrations = Vec::new();
    for field in fields.named {
        let Some(field_ident) = field.ident else {
            continue;
        };
        let field_name = field_ident.to_string();

        for attr in field.attrs {
            let path = attr.path();
            if path.is_ident("expose") || path.is_ident("transformer_expose") {
                let options = parse_expose_options(&attr.meta);
                registrations.push(quote! {
                    {
                        let mut options = ::class_transformer::ExposeOptions::default();
                        #options
                        ::class_transformer::Expose(
                            ::std::any::type_name::<Self>(),
                            Some(#field_name),
                            options,
                        );
                    }
                });
            } else if path.is_ident("exclude") || path.is_ident("transformer_exclude") {
                let options = parse_exclude_options(&attr.meta);
                registrations.push(quote! {
                    {
                        let mut options = ::class_transformer::ExcludeOptions::default();
                        #options
                        ::class_transformer::Exclude(
                            ::std::any::type_name::<Self>(),
                            Some(#field_name),
                            options,
                        );
                    }
                });
            }
        }
    }

    quote! {
        impl #ident {
            pub fn register_transformer_metadata() {
                #(#registrations)*
            }
        }
    }
    .into()
}

fn parse_expose_options(meta: &Meta) -> proc_macro2::TokenStream {
    let mut tokens = Vec::new();
    let Meta::List(list) = meta else {
        return quote! {};
    };
    let parser = syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated;
    let Ok(items) = parser.parse2(list.tokens.clone()) else {
        return quote! {};
    };

    for item in items {
        match item {
            Meta::NameValue(name_value) if name_value.path.is_ident("name") => {
                if let syn::Expr::Lit(expr_lit) = name_value.value
                    && let Lit::Str(value) = expr_lit.lit
                {
                    tokens.push(quote! {
                        options.name = Some(#value.to_string());
                    });
                }
            }
            Meta::NameValue(name_value) if name_value.path.is_ident("since") => {
                let value = name_value.value;
                tokens.push(quote! {
                    options.since = Some(#value as f64);
                });
            }
            Meta::NameValue(name_value) if name_value.path.is_ident("until") => {
                let value = name_value.value;
                tokens.push(quote! {
                    options.until = Some(#value as f64);
                });
            }
            Meta::Path(path) if path.is_ident("to_class_only") => {
                tokens.push(quote! {
                    options.toClassOnly = true;
                });
            }
            Meta::Path(path) if path.is_ident("to_plain_only") => {
                tokens.push(quote! {
                    options.toPlainOnly = true;
                });
            }
            _ => {}
        }
    }

    quote! { #(#tokens)* }
}

fn parse_exclude_options(meta: &Meta) -> proc_macro2::TokenStream {
    let mut tokens = Vec::new();
    let Meta::List(list) = meta else {
        return quote! {};
    };
    let parser = syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated;
    let Ok(items) = parser.parse2(list.tokens.clone()) else {
        return quote! {};
    };

    for item in items {
        match item {
            Meta::Path(path) if path.is_ident("to_class_only") => {
                tokens.push(quote! {
                    options.toClassOnly = true;
                });
            }
            Meta::Path(path) if path.is_ident("to_plain_only") => {
                tokens.push(quote! {
                    options.toPlainOnly = true;
                });
            }
            _ => {}
        }
    }

    quote! { #(#tokens)* }
}
