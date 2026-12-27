use proc_macro2::{Group, Span, TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::parse::{Parse, ParseStream};
use syn::{
    Expr, Fields, FnArg, GenericArgument, Ident, ImplItem, ImplItemFn, Item, ItemImpl, ItemStruct,
    Pat, Path, PathArguments, ReturnType, Stmt, Token, Type, parse_quote,
};

use crate::java::{self, Chain};

/// `Class` or `Class, extends = Wrapper`
struct Attr {
    class: Path,
    base: Option<Path>,
}

impl Parse for Attr {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let class = input.parse()?;
        let mut base = None;
        if input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            let name: Ident = input.parse()?;
            if name != "extends" {
                return Err(syn::Error::new(name.span(), "expected `extends = Wrapper`"));
            }
            input.parse::<Token![=]>()?;
            base = Some(input.parse()?);
        }
        Ok(Self { class, base })
    }
}

pub fn expand(attr: TokenStream, item: TokenStream) -> syn::Result<TokenStream> {
    match syn::parse2(item)? {
        Item::Struct(item) => object(&syn::parse2(attr)?, &item),
        Item::Impl(item) if attr.is_empty() => methods(item),
        Item::Impl(_) => Err(syn::Error::new_spanned(
            attr,
            "the class goes on the struct, not on the `impl`",
        )),
        item => Err(syn::Error::new_spanned(
            item,
            "`#[java_object]` goes on a struct or an `impl`",
        )),
    }
}

fn object(Attr { class, base }: &Attr, item: &ItemStruct) -> syn::Result<TokenStream> {
    if !matches!(item.fields, Fields::Unit) || !item.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            item,
            "expected `struct Name;`: the object is all it has",
        ));
    }
    let ItemStruct {
        attrs, vis, ident, ..
    } = item;
    let (field, make, deref) = match base {
        Some(base) => (
            quote!(base: #base,),
            quote!(base: <#base as ::bindings::JavaObject>::new(
                env,
                ::core::convert::AsRef::as_ref(java),
            )?,),
            quote! {
                impl ::core::ops::Deref for #ident {
                    type Target = #base;

                    fn deref(&self) -> &#base {
                        &self.base
                    }
                }
            },
        ),
        None => (quote!(), quote!(), quote!()),
    };
    Ok(quote! {
        #(#attrs)*
        #vis struct #ident {
            #field
            java: ::patchit::Global<#class<'static>>,
        }

        impl ::bindings::JavaObject for #ident {
            type Java<'local> = #class<'local>;

            fn new(env: &mut ::bindings::Env, java: &#class<'_>) -> ::bindings::Result<Self> {
                ::bindings::convert::not_null(java)?;
                ::core::result::Result::Ok(Self {
                    #make
                    java: env.new_global_ref(java)?,
                })
            }

            fn java(&self) -> &#class<'static> {
                &self.java
            }
        }

        impl ::core::fmt::Debug for #ident {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.debug_struct(stringify!(#ident)).finish_non_exhaustive()
            }
        }

        #deref
    })
}

fn methods(mut item: ItemImpl) -> syn::Result<TokenStream> {
    if item.trait_.is_some() {
        return Err(syn::Error::new_spanned(
            &item,
            "`#[java_object]` goes on an inherent `impl`",
        ));
    }
    for item in &mut item.items {
        if let ImplItem::Fn(function) = item {
            method(function)?;
        }
    }
    Ok(item.into_token_stream())
}

fn method(function: &mut ImplItemFn) -> syn::Result<()> {
    let body = match take_env(function) {
        Some(env) => {
            let result = result_type(&function.sig.output)?;
            let body = &function.block;
            function.sig.output = parse_quote!(-> #result);
            quote!(|#env| -> ::bindings::Result<#result> #body)
        }
        None => chain(function)?,
    };
    // Where an error is logged to come from.
    function.attrs.push(parse_quote!(#[track_caller]));
    function
        .attrs
        .push(parse_quote!(#[allow(clippy::needless_question_mark)]));
    // Not parsed again: it is only passed on, and `syn` does not know all of it.
    let body = Expr::Verbatim(quote!(::bindings::with_env(#body)));
    function.block.stmts = vec![Stmt::Expr(body, None)];
    Ok(())
}

/// Removes the argument `env: &mut Env`, and returns its name.
fn take_env(function: &mut ImplItemFn) -> Option<Pat> {
    let is_env = |arg: &FnArg| {
        let FnArg::Typed(arg) = arg else {
            return false;
        };
        matches!(&*arg.ty, Type::Reference(ty) if last_segment(&ty.elem).is_some_and(|it| it.ident == "Env"))
    };
    let inputs = &function.sig.inputs;
    let index = inputs.iter().position(is_env)?;
    let mut inputs: Vec<_> = inputs.iter().cloned().collect();
    let FnArg::Typed(env) = inputs.remove(index) else {
        return None;
    };
    function.sig.inputs = inputs.into_iter().collect();
    Some(*env.pat)
}

/// The `T` of `-> Result<T>`.
fn result_type(output: &ReturnType) -> syn::Result<Type> {
    let result = match output {
        ReturnType::Type(_, ty) => argument_of(ty, "Result"),
        ReturnType::Default => None,
    };
    result.cloned().ok_or_else(|| {
        syn::Error::new_spanned(output, "a method that takes `env` returns a `Result`")
    })
}

fn chain(function: &ImplItemFn) -> syn::Result<TokenStream> {
    let chain = match &function.block.stmts[..] {
        [Stmt::Expr(chain, None)] => chain,
        _ => {
            return Err(syn::Error::new_spanned(
                &function.block,
                "expected one chain of Java calls, without `;`; for anything else, take \
                 `env: &mut Env` and return a `Result`",
            ));
        }
    };
    let mut before = Vec::new();
    for arg in &function.sig.inputs {
        match arg {
            FnArg::Receiver(_) => {
                before.push(quote!(#[allow(unused_variables)] let this = ::bindings::JavaObject::java(self);));
            }
            FnArg::Typed(arg) => {
                let arg = &arg.pat;
                before.push(quote!(let #arg = ::bindings::IntoJava::into_java(#arg, env)?;));
            }
        }
    }
    let chain: Expr = syn::parse2(without_self(chain.to_token_stream()))?;
    let env = Ident::new("env", Span::call_site());
    let Chain {
        tokens,
        tries,
        ends_with_try,
    } = java::lower(parse_quote!(#env), &chain, java::cast_path())?;
    let unit: Type = parse_quote!(());
    let result = match &function.sig.output {
        ReturnType::Type(_, ty) => &**ty,
        ReturnType::Default => &unit,
    };
    let convert = |ty: &Type| match argument_of(ty, "Option") {
        Some(inner) => quote!({
            #[allow(unused_imports)]
            use ::bindings::convert::{IsObject as _, IsPrimitive as _};
            if (&::bindings::convert::Nullable(&java)).is_null() {
                ::core::option::Option::None
            } else {
                let java: #inner = ::bindings::FromJava::from_java(env, java)?;
                ::core::option::Option::Some(java)
            }
        }),
        None => quote!(::bindings::FromJava::from_java(env, java)?),
    };
    let is_bool = last_segment(result).is_some_and(|it| it.ident == "bool");
    let converted = if ends_with_try && is_bool {
        quote!(java.is_some())
    } else if tries {
        let convert = convert(result);
        quote!(match java {
            ::core::option::Option::Some(java) => #convert,
            ::core::option::Option::None => ::core::default::Default::default(),
        })
    } else {
        convert(result)
    };
    Ok(quote!(|env| -> ::bindings::Result<#result> {
        #(#before)*
        let java = #tokens;
        ::core::result::Result::Ok(#converted)
    }))
}

/// In a chain, `self` is the object of Java.
fn without_self(tokens: TokenStream) -> TokenStream {
    tokens
        .into_iter()
        .map(|token| match token {
            TokenTree::Ident(ident) if ident == "self" => {
                Ident::new("this", ident.span().resolved_at(Span::call_site())).into()
            }
            TokenTree::Group(group) => {
                let mut inner = Group::new(group.delimiter(), without_self(group.stream()));
                inner.set_span(group.span());
                inner.into()
            }
            token => token,
        })
        .collect()
}

fn last_segment(ty: &Type) -> Option<&syn::PathSegment> {
    match ty {
        Type::Path(path) => path.path.segments.last(),
        _ => None,
    }
}

/// The `T` of `name<T>`.
fn argument_of<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    let segment = last_segment(ty).filter(|segment| segment.ident == name)?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.first() {
        Some(GenericArgument::Type(ty)) => Some(ty),
        _ => None,
    }
}
