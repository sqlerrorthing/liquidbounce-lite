use proc_macro2::TokenStream;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Expr, ItemStruct, LitBool, LitStr, Path, Token, Type, parenthesized};

use crate::attrs::doc_string;

#[derive(Default)]
struct ModuleOpts {
    krate: Option<Path>,
    name: Option<String>,
    category: Option<Expr>,
    description: Option<String>,
    aliases: Vec<String>,
    enabled: bool,
    hidden: bool,
    bind: Option<Expr>,
    not_activatable: bool,
    disable_on_quit: bool,
    tag: Option<String>,
    listen: Vec<Type>,
}

pub fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    let mut opts = ModuleOpts::default();
    let parser = syn::meta::parser(|meta| {
        let flag = |meta: &syn::meta::ParseNestedMeta| -> syn::Result<bool> {
            if meta.input.peek(Token![=]) {
                Ok(meta.value()?.parse::<LitBool>()?.value)
            } else {
                Ok(true)
            }
        };
        if meta.path.is_ident("crate") {
            opts.krate = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("name") {
            opts.name = Some(meta.value()?.parse::<LitStr>()?.value());
        } else if meta.path.is_ident("category") {
            opts.category = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("description") {
            opts.description = Some(meta.value()?.parse::<LitStr>()?.value());
        } else if meta.path.is_ident("aliases") {
            let content;
            parenthesized!(content in meta.input);
            opts.aliases.extend(
                Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?
                    .iter()
                    .map(LitStr::value),
            );
        } else if meta.path.is_ident("enabled") {
            opts.enabled = flag(&meta)?;
        } else if meta.path.is_ident("hidden") {
            opts.hidden = flag(&meta)?;
        } else if meta.path.is_ident("not_activatable") {
            opts.not_activatable = flag(&meta)?;
        } else if meta.path.is_ident("disable_on_quit") {
            opts.disable_on_quit = flag(&meta)?;
        } else if meta.path.is_ident("tag") {
            opts.tag = Some(meta.value()?.parse::<LitStr>()?.value());
        } else if meta.path.is_ident("bind") {
            opts.bind = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("listen") {
            let content;
            parenthesized!(content in meta.input);
            opts.listen
                .extend(Punctuated::<Type, Token![,]>::parse_terminated(&content)?);
        } else {
            return Err(meta.error(
                "expected one of `name`, `category`, `description`, `aliases(..)`, `enabled`, \
                 `hidden`, `bind`, `not_activatable`, `disable_on_quit`, `tag`, `listen(..)`, \
                 `crate`",
            ));
        }
        Ok(())
    });
    syn::parse::Parser::parse2(parser, attr)?;

    let item: ItemStruct = syn::parse2(item)?;
    if !item.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.generics,
            "modules cannot be generic",
        ));
    }
    let Some(category) = opts.category else {
        return Err(syn::Error::new_spanned(
            &item.ident,
            "missing `category = ...`",
        ));
    };

    let m = opts.krate.unwrap_or_else(|| syn::parse_quote!(::module));
    // `Movement` and `Custom("Scripts")` are short for `Category::...`.
    let is_short = |path: &syn::ExprPath| path.qself.is_none() && path.path.get_ident().is_some();
    let category = match &category {
        Expr::Path(path) if is_short(path) => quote!(#m::Category::#category),
        Expr::Call(call) if matches!(&*call.func, Expr::Path(path) if is_short(path)) => {
            quote!(#m::Category::#category)
        }
        other => quote!(#other),
    };
    let ident = &item.ident;
    let name = opts.name.unwrap_or_else(|| ident.to_string());
    let description = match opts.description.or_else(|| doc_string(&item.attrs)) {
        Some(d) => quote!(::core::option::Option::Some(#d)),
        None => quote!(::core::option::Option::None),
    };
    let aliases = &opts.aliases;
    let enabled = opts.enabled;
    let hidden = opts.hidden;
    let not_activatable = opts.not_activatable;
    let disable_on_quit = opts.disable_on_quit;
    let tag = opts.tag.as_ref().map(|path| {
        quote! {
            fn default_tag(&self) -> ::core::option::Option<::std::string::String> {
                #m::__private::configuration::Value::to_tag(
                    #m::__private::configuration::find(self, #path)?.value(),
                )
            }
        }
    });
    let bind = match &opts.bind {
        Some(expr) => quote!(#expr),
        None => quote!(#m::Bind::NONE),
    };
    let listen = (!opts.listen.is_empty()).then(|| {
        let listen = &opts.listen;
        quote!(#[config(listen(#(#listen),*))])
    });

    Ok(quote! {
        #[derive(#m::__private::Config)]
        #[config(crate = #m::__private::configuration)]
        #listen
        #item

        #[automatically_derived]
        impl #m::ModuleMeta for #ident {
            const INFO: #m::ModuleInfo = #m::ModuleInfo {
                name: #name,
                category: #category,
                description: #description,
                aliases: &[#(#aliases),*],
                enabled: #enabled,
                hidden: #hidden,
                bind: #bind,
                not_activatable: #not_activatable,
                disable_on_quit: #disable_on_quit,
            };

            #tag
        }

        // inventory checks `target_os` values the caller's rustc may not know.
        #[allow(unexpected_cfgs)]
        const _: () = {
            #m::__private::inventory::submit! {
                #m::Registrar::of::<#ident>()
            }
        };
    })
}
