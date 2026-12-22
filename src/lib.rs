use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Attribute, Data, DeriveInput, Expr, Fields, LitStr, Meta, Result, parse_macro_input};

#[proc_macro_derive(
    TransformDto,
    attributes(
        expose,
        exclude,
        transformer_expose,
        transformer_exclude,
        transformer_type
    )
)]
pub fn derive_transform_dto(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput) -> Result<Tokens> {
    let ident = input.ident;
    let Data::Struct(data) = input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "TransformDto can only be derived for structs",
        ));
    };
    let Fields::Named(fields) = data.fields else {
        return Err(syn::Error::new_spanned(
            ident,
            "TransformDto requires named struct fields",
        ));
    };

    let mut registrations = Vec::new();
    for attr in input.attrs {
        registrations.extend(registration(&attr, None)?);
    }
    let class_registrations = registrations;
    let mut registrations = Vec::new();
    for field in fields.named {
        let mut flattened = false;
        for attr in field.attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
            let args = attr.parse_args_with(
                syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated,
            )?;
            flattened |= args.iter().any(|meta| meta.path().is_ident("flatten"));
        }
        let Some(field_ident) = field.ident else {
            continue;
        };
        let field_name = field_ident.unraw().to_string();
        let mut nested = false;
        for attr in field.attrs {
            if attr.path().is_ident("transformer_type") {
                if nested {
                    return Err(syn::Error::new_spanned(attr, "duplicate nested DTO type"));
                }
                nested = true;
                let ty = attr.parse_args::<syn::Type>()?;
                if flattened {
                    // A flattened DTO contributes fields to its containing JSON object.
                    registrations.push(quote! {
                        <#ty>::__register_transformer_fields(target, visited);
                    });
                    continue;
                }
                registrations.push(quote! {
                    <#ty>::__register_transformer_metadata(visited);
                    ::class_transformer::Type(
                        target,
                        #field_name,
                        Some(::std::any::type_name::<#ty>()),
                        None, Default::default(), None,
                    );
                });
                continue;
            }
            if let Some(tokens) = registration(&attr, Some(&field_name))? {
                registrations.push(tokens);
            }
        }
    }
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics #ident #ty_generics #where_clause {
            pub fn register_transformer_metadata() {
                Self::__register_transformer_metadata(&mut ::std::collections::HashSet::new());
            }

            #[doc(hidden)]
            pub fn __register_transformer_metadata(visited: &mut ::std::collections::HashSet<&'static str>) {
                if !visited.insert(::std::any::type_name::<Self>()) {
                    return;
                }
                let target = ::std::any::type_name::<Self>();
                #(#class_registrations)*
                Self::__register_transformer_fields(target, visited);
            }

            #[doc(hidden)]
            pub fn __register_transformer_fields(
                target: &'static str,
                visited: &mut ::std::collections::HashSet<&'static str>,
            ) {
                let _ = (&target, &visited);
                #(#registrations)*
            }
        }
    })
}

fn registration(attr: &Attribute, field: Option<&str>) -> Result<Option<Tokens>> {
    let path = attr.path();
    if path.is_ident("transformer_type") {
        return Err(syn::Error::new_spanned(
            attr,
            "use transformer_type on fields",
        ));
    }
    let (function, options, expose) =
        if path.is_ident("expose") || path.is_ident("transformer_expose") {
            (quote!(Expose), quote!(ExposeOptions), true)
        } else if path.is_ident("exclude") || path.is_ident("transformer_exclude") {
            (quote!(Exclude), quote!(ExcludeOptions), false)
        } else {
            return Ok(None);
        };
    let mut assignments = Vec::new();
    let mut seen = std::collections::HashSet::new();
    match &attr.meta {
        Meta::Path(_) => {}
        Meta::NameValue(_) => {
            return Err(syn::Error::new_spanned(
                attr,
                "use parentheses for transformer options",
            ));
        }
        Meta::List(_) => attr.parse_nested_meta(|meta| {
            let Some(key) = meta.path.get_ident().map(|name| name.to_string()) else {
                return Err(meta.error("expected a transformer option name"));
            };
            let canonical = match key.as_str() {
                "to_class_only" | "toClassOnly" => "to_class_only",
                "to_plain_only" | "toPlainOnly" => "to_plain_only",
                "name" | "since" | "until" | "groups" if expose => &key,
                _ => return Err(meta.error("unsupported transformer option")),
            };
            if !seen.insert(canonical.to_owned()) {
                return Err(meta.error("duplicate transformer option"));
            }
            assignments.push(match canonical {
                "name" => {
                    let name: LitStr = meta.value()?.parse()?;
                    quote!(options.name = Some(#name.to_owned());)
                }
                "since" => {
                    let value: Expr = meta.value()?.parse()?;
                    quote!(options.since = Some((#value) as f64);)
                }
                "until" => {
                    let value: Expr = meta.value()?.parse()?;
                    quote!(options.until = Some((#value) as f64);)
                }
                "groups" => {
                    let list;
                    let value = meta.value()?;
                    syn::bracketed!(list in value);
                    let groups =
                        list.parse_terminated(|input| input.parse::<LitStr>(), syn::Token![,])?;
                    let groups: Vec<_> = groups.into_iter().collect();
                    quote!(options.groups = Some(vec![#(#groups.to_owned()),*]);)
                }
                "to_class_only" => quote!(options.toClassOnly = true;),
                "to_plain_only" => quote!(options.toPlainOnly = true;),
                _ => unreachable!(),
            });
            Ok(())
        })?,
    }
    let property = match field {
        Some(field) => quote!(Some(#field)),
        None => quote!(None::<&str>),
    };
    Ok(Some(quote! {
        {
            let mut options = ::class_transformer::#options::default();
            #(#assignments)*
            ::class_transformer::#function(target, #property, options);
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    #[test]
    fn flattened_fields_use_the_containing_target() {
        let input = parse_quote! {
            struct Document {
                #[serde(flatten)]
                #[transformer_type(Metadata)]
                metadata: Metadata,
            }
        };
        let tokens = expand(input).unwrap().to_string();
        assert!(tokens.contains("Metadata > :: __register_transformer_fields (target , visited)"));
        assert!(!tokens.contains("class_transformer :: Type"));
    }

    #[test]
    fn registers_nested_dtos_and_rejects_invalid_targets() {
        let input = parse_quote! {
            struct Row { #[transformer_type(super::Child)] children: Vec<super::Child> }
        };
        let tokens = expand(input).unwrap().to_string();
        assert!(tokens.contains("super :: Child > :: __register_transformer_metadata"));
        assert!(tokens.contains("class_transformer :: Type"));
        assert!(expand(parse_quote! { #[transformer_type(Row)] struct Row {} }).is_err());
        assert!(
            expand(parse_quote! { struct Row { #[transformer_type()] child: Child } }).is_err()
        );
        assert!(
            expand(parse_quote! { struct Row {
                #[transformer_type(A)] #[transformer_type(B)] child: A
            } })
            .is_err()
        );
    }

    #[test]
    fn registers_class_metadata_and_preserves_generic_and_field_names() {
        let input = parse_quote! {
            #[exclude]
            struct User<T> where T: Clone {
                #[expose(groups = ["staff"], name = "displayName")]
                r#type: T,
            }
        };
        let generated = expand(input).unwrap().to_string();
        assert!(generated.contains("impl < T > User < T > where T : Clone"));
        assert!(generated.contains("None :: < & str >"));
        assert!(generated.contains(r#"Some ("type")"#));
        assert!(generated.contains(r#"options . groups = Some (vec ! ["staff""#));
    }

    #[test]
    fn malformed_and_unknown_options_are_rejected() {
        for attribute in [
            parse_quote!(#[expose(groups = "staff")]),
            parse_quote!(#[expose(group = ["staff"])]),
            parse_quote!(#[expose(name = 5)]),
            parse_quote!(#[exclude(to_plain_only = true)]),
            parse_quote!(#[expose(toPlainOnly, to_plain_only)]),
        ] {
            assert!(registration(&attribute, Some("field")).is_err());
        }
    }
}
