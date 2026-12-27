//! Proc macros behind the `events`, `configuration`, `module` and `bindings` crates. Use them
//! through those crates' re-exports.

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

mod attrs;
mod component;
mod config;
mod event;
mod handlers;
mod java;
mod java_object;
mod module;

/// See `events::Event`.
#[proc_macro_derive(Event, attributes(event))]
pub fn derive_event(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    event::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See `configuration::Config`.
#[proc_macro_derive(Config, attributes(config))]
pub fn derive_config(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    config::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See `module::module`.
#[proc_macro_attribute]
pub fn module(attr: TokenStream, item: TokenStream) -> TokenStream {
    module::expand(attr.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See `gui`'s `hud`.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    component::expand(attr.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See `events::handlers`.
#[proc_macro_attribute]
pub fn handlers(attr: TokenStream, item: TokenStream) -> TokenStream {
    handlers::expand(attr.into(), item.into(), syn::parse_quote!(::events))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See `configuration::handlers`.
#[proc_macro_attribute]
pub fn config_handlers(attr: TokenStream, item: TokenStream) -> TokenStream {
    handlers::expand(
        attr.into(),
        item.into(),
        syn::parse_quote!(::configuration::events),
    )
    .unwrap_or_else(syn::Error::into_compile_error)
    .into()
}

/// See `module::handlers`.
#[proc_macro_attribute]
pub fn module_handlers(attr: TokenStream, item: TokenStream) -> TokenStream {
    handlers::expand(
        attr.into(),
        item.into(),
        syn::parse_quote!(::module::events),
    )
    .unwrap_or_else(syn::Error::into_compile_error)
    .into()
}

/// See `bindings`' `java::java`.
#[proc_macro]
pub fn java(input: TokenStream) -> TokenStream {
    java::expand(input.into(), java::cast_path())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See `bindings::java_object`.
#[proc_macro_attribute]
pub fn java_object(attr: TokenStream, item: TokenStream) -> TokenStream {
    java_object::expand(attr.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
