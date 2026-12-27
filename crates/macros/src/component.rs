use proc_macro2::TokenStream;
use quote::quote;
use syn::parse::ParseStream;
use syn::{Expr, Fields, Ident, ItemStruct, LitStr, Token, parenthesized};

use crate::attrs::doc_string;

/// `Left = 15, Top = 15`: an anchor and the offset from it, across and down.
struct At {
    horizontal: (Ident, Expr),
    vertical: (Ident, Expr),
}

impl At {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let anchor = || -> syn::Result<(Ident, Expr)> {
            let ident = input.parse()?;
            input.parse::<Token![=]>()?;
            Ok((ident, input.parse()?))
        };
        let horizontal = anchor()?;
        input.parse::<Token![,]>()?;
        let vertical = anchor()?;
        Ok(Self {
            horizontal,
            vertical,
        })
    }
}

#[derive(Default)]
struct ComponentOpts {
    name: Option<String>,
    at: Option<At>,
    enabled: bool,
    many: bool,
}

pub fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let mut opts = ComponentOpts::default();
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("name") {
            opts.name = Some(meta.value()?.parse::<LitStr>()?.value());
        } else if meta.path.is_ident("at") {
            let content;
            parenthesized!(content in meta.input);
            opts.at = Some(At::parse(&content)?);
        } else if meta.path.is_ident("enabled") {
            opts.enabled = true;
        } else if meta.path.is_ident("many") {
            opts.many = true;
        } else {
            return Err(meta.error("expected one of `name`, `at(..)`, `enabled`, `many`"));
        }
        Ok(())
    });
    syn::parse::Parser::parse2(parser, attr)?;

    let item: ItemStruct = syn::parse2(item)?;
    let ident = &item.ident;
    let Some(At {
        horizontal: (horizontal, x),
        vertical: (vertical, y),
    }) = opts.at
    else {
        return Err(syn::Error::new_spanned(
            ident,
            "missing `at(Left = 15, Top = 15)`",
        ));
    };
    if opts.enabled && opts.many {
        return Err(syn::Error::new_spanned(
            ident,
            "there is none of a component with `many` until the user adds one",
        ));
    }
    if let Fields::Named(fields) = &item.fields {
        for field in fields.named.iter().filter_map(|field| field.ident.as_ref()) {
            if field == "enabled" || field == "placement" {
                return Err(syn::Error::new_spanned(
                    field,
                    "every component has this, so a setting needs another name",
                ));
            }
        }
    }

    let name = opts.name.unwrap_or_else(|| ident.to_string());
    let key = snake_case(&ident.to_string());
    let description = doc_string(&item.attrs).unwrap_or_default();
    let enabled = opts.enabled.then(|| quote!(.enabled()));
    let many = opts.many.then(|| quote!(.many()));
    Ok(quote! {
        #[derive(::configuration::Config, Debug, Clone, PartialEq)]
        #item

        // inventory checks `target_os` values the caller's rustc may not know.
        #[allow(unexpected_cfgs)]
        const _: () = {
            ::module::__private::inventory::submit! {
                ::client::hud::ComponentInfo::new::<#ident>(
                    #name,
                    #key,
                    #description,
                    ::client::hud::Placement::new(
                        ::client::hud::HorizontalAnchor::#horizontal,
                        #x,
                        ::client::hud::VerticalAnchor::#vertical,
                        #y,
                    ),
                )
                #enabled
                #many
            }
            ::module::__private::inventory::submit! {
                crate::hud::Renderer::of::<#ident>()
            }
        };
    })
}

fn snake_case(name: &str) -> String {
    let mut key = String::new();
    for (index, letter) in name.char_indices() {
        if letter.is_uppercase() && index > 0 {
            key.push('_');
        }
        key.extend(letter.to_lowercase());
    }
    key
}
