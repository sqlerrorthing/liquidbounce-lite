use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, FnArg, ImplItem, ItemImpl, Path, Type, parse_quote};

enum Arg {
    Event { by_ref: bool },
    Ctx,
}

fn classify(ty: &Type) -> syn::Result<(Arg, Option<Type>)> {
    let Type::Reference(reference) = ty else {
        return Err(syn::Error::new_spanned(
            ty,
            "expected `&mut Event`, `&Event` or `&mut Ctx<'_, Self>`",
        ));
    };
    if let Type::Path(path) = &*reference.elem
        && path
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "Ctx")
    {
        if reference.mutability.is_none() {
            return Err(syn::Error::new_spanned(
                ty,
                "take the context as `&mut Ctx`",
            ));
        }
        return Ok((Arg::Ctx, None));
    }
    Ok((
        Arg::Event {
            by_ref: reference.mutability.is_none(),
        },
        Some((*reference.elem).clone()),
    ))
}

pub fn expand(
    attr: TokenStream,
    item: TokenStream,
    default_crate: Path,
) -> syn::Result<TokenStream> {
    let mut ev = default_crate;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("crate") {
            ev = meta.value()?.parse()?;
            Ok(())
        } else {
            Err(meta.error("expected `crate = path`"))
        }
    });
    syn::parse::Parser::parse2(parser, attr)?;

    let mut item: ItemImpl = syn::parse2(item)?;
    if item.trait_.is_some() {
        return Err(syn::Error::new_spanned(
            &item,
            "`#[handlers]` goes on an inherent impl block",
        ));
    }
    let mut hooks = Vec::new();
    for impl_item in &mut item.items {
        let ImplItem::Fn(method) = impl_item else {
            continue;
        };
        let Some(position) = method.attrs.iter().position(|a| a.path().is_ident("on")) else {
            continue;
        };
        let attr = method.attrs.remove(position);
        let mut event: Option<Type> = None;
        let mut priority: Option<Expr> = None;
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("priority") {
                    let value: Expr = meta.value()?.parse()?;
                    // `priority = HIGH` is short for `Priority::HIGH`.
                    priority = Some(match &value {
                        Expr::Path(p) if p.path.get_ident().is_some() => {
                            parse_quote!(#ev::Priority::#p)
                        }
                        _ => value,
                    });
                } else {
                    let path = &meta.path;
                    event = Some(parse_quote!(#path));
                }
                Ok(())
            })?;
        }

        let mut inputs = method.sig.inputs.iter();
        match inputs.next() {
            Some(FnArg::Receiver(receiver))
                if receiver.reference.is_some() && receiver.mutability.is_some() => {}
            _ => {
                return Err(syn::Error::new_spanned(
                    &method.sig,
                    "handlers take `&mut self`",
                ));
            }
        }
        let mut args = Vec::new();
        let mut event_args = 0;
        for input in inputs {
            let FnArg::Typed(typed) = input else {
                unreachable!("only the first argument can be a receiver");
            };
            let (arg, ty) = classify(&typed.ty)?;
            match arg {
                Arg::Ctx => args.push(quote!(cx)),
                Arg::Event { by_ref } => {
                    event_args += 1;
                    if event_args > 1 {
                        return Err(syn::Error::new_spanned(typed, "only one event argument"));
                    }
                    if event.is_none() {
                        event = ty;
                    }
                    args.push(if by_ref {
                        quote!(&*event)
                    } else {
                        quote!(event)
                    });
                }
            }
        }
        let Some(event) = event else {
            return Err(syn::Error::new_spanned(
                &method.sig,
                "name the event: take `&mut Event` or write `#[on(Event)]`",
            ));
        };
        let name = &method.sig.ident;
        let priority = priority.unwrap_or_else(|| parse_quote!(#ev::Priority::NORMAL));
        hooks.push(quote! {
            sub.on_priority::<#event>(#priority, |this, event, cx| {
                let _ = (&event, &cx);
                let _ = this.#name(#(#args),*);
            });
        });
    }

    let self_ty = &item.self_ty;
    let (impl_generics, _, where_clause) = item.generics.split_for_impl();
    Ok(quote! {
        #item

        #[automatically_derived]
        impl #impl_generics #ev::Handlers for #self_ty #where_clause {
            fn subscribe_handlers(sub: &mut #ev::Subscriber<'_, Self>) {
                #(#hooks)*
            }
        }
    })
}
