//! The classes that `client` has for the packets, and for all they are made of.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::model::{Model, Shape, Ty, Variants};
use crate::names;

/// The packets and their own types, and the macro call that makes one enum of them.
pub fn packets(model: &Model) -> TokenStream {
    let types = model.types.keys().filter(|c| names::is_of_packets(c));
    let types = types.map(|class| item(model, class));
    let names = model.packets.iter().map(|class| ident(class));
    let names = names.chain(Model::manual_packets().map(ident));
    quote! {
        #(#types)*

        packets! { #(#names,)* }
    }
}

/// Everything else.
pub fn game(model: &Model) -> TokenStream {
    let types = model.types.keys().filter(|c| !names::is_of_packets(c));
    let types = types.map(|class| item(model, class));
    let registries = model.registries.iter().map(|(class, registry)| {
        let (name, doc) = (ident(class), doc(class));
        let ids = registry.ids.iter().map(|id| {
            let (constant, id) = (names::constant(id), format!("minecraft:{id}"));
            quote!(#constant = #id,)
        });
        quote!(registry! { #[doc = #doc] #name { #(#ids)* } })
    });
    let keys = model.keys.iter().map(|keys| {
        let (module, registry) = (format_ident!("{}", keys.module), keys.registry);
        let doc = format!(" Keys of `minecraft:{registry}`, to compare with [`Holder::key`].");
        let registry = format!("minecraft:{registry}");
        let ids = keys.ids.iter().map(|id| {
            let (constant, id) = (names::constant(id), format!("minecraft:{id}"));
            quote!(pub const #constant: ResourceKey = ResourceKey::new_static(#registry, #id);)
        });
        quote! {
            #[doc = #doc]
            pub mod #module {
                use super::*;

                #(#ids)*
            }
        }
    });
    let components = model.components.iter().map(|component| {
        let id = format!("minecraft:{}", component.id);
        let (name, ty) = (names::variant(&component.id), inline(model, &component.ty));
        quote!(#name(#ty) = #id,)
    });
    let entity_data = model.entity_data.iter().map(|constant| {
        let (name, ty) = (names::variant(&constant.field), inline(model, &constant.ty));
        quote!(#name(#ty),)
    });
    quote! {
        #(#types)*
        #(#registries)*
        #(#keys)*
        components! { #(#components)* }

        /// A value of the data that the server keeps for an entity, by its type.
        #[derive(Debug, Clone, PartialEq)]
        pub enum EntityData {
            #(#entity_data)*
        }
    }
}

fn ident(class: &str) -> Ident {
    format_ident!("{}", names::type_name(class))
}

fn doc(class: &str) -> String {
    format!(" `{}`", class.replace('/', "."))
}

/// A type that is not inside of one that could contain itself.
fn inline(model: &Model, ty: &Ty) -> TokenStream {
    names::tokens(&model.rust(ty, ""))
}

fn item(model: &Model, class: &str) -> TokenStream {
    let (name, doc) = (ident(class), doc(class));
    match &model.types[class] {
        Shape::Struct { fields, .. } if fields.is_empty() => quote! {
            #[doc = #doc]
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub struct #name;
        },
        Shape::Struct {
            parameters, fields, ..
        } => {
            let parameters = parameters.iter().map(|p| format_ident!("{p}"));
            let fields = fields.iter().map(|field| {
                let name = names::field(&field.java.name);
                let ty = names::tokens(&model.rust(&field.ty, class));
                quote!(pub #name: #ty,)
            });
            quote! {
                #[doc = #doc]
                #[derive(Debug, Clone, PartialEq)]
                pub struct #name<#(#parameters),*> { #(#fields)* }
            }
        }
        Shape::Enum(constants) => {
            let constants: Vec<_> = constants.iter().map(|c| names::variant(c)).collect();
            quote! {
                #[doc = #doc]
                #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
                pub enum #name { #(#constants,)* }

                impl #name {
                    /// In the order of the game.
                    pub const ALL: &'static [Self] = &[#(Self::#constants),*];
                }
            }
        }
        Shape::Variants(Variants {
            classes,
            singletons,
            has_others,
        }) => {
            let variants = classes.iter().map(|(sub_class, ty)| {
                let name = names::variant(names::inner_name(sub_class));
                let ty = names::tokens(&model.rust(ty, class));
                quote!(#name(#ty),)
            });
            let singletons = singletons.iter().map(|(owner, field)| {
                let name = names::singleton(class, owner, field);
                quote!(#name,)
            });
            let other = has_others.then(|| {
                quote! {
                    /// Of a class that is not modelled.
                    Other(RawObject),
                }
            });
            let is_plain = classes.is_empty() && !has_others;
            let derives = is_plain.then(|| quote!(#[derive(Copy, Eq, Hash)]));
            quote! {
                #[doc = #doc]
                #[allow(clippy::large_enum_variant)]
                #[derive(Debug, Clone, PartialEq)]
                #derives
                pub enum #name { #(#variants)* #(#singletons)* #other }
            }
        }
    }
}
