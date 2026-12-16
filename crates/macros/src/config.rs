use std::collections::HashMap;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Data, DataEnum, DataStruct, DeriveInput, Expr, Fields, Ident, LitStr, Path, Token,
    Type, parenthesized,
};

use crate::attrs::{doc_string, key_of};

struct ContainerOpts {
    krate: Path,
    listen: Vec<Type>,
    subscribe: Vec<Path>,
    running: Option<Path>,
    no_default: bool,
}

impl ContainerOpts {
    fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut opts = Self {
            krate: syn::parse_quote!(::configuration),
            listen: Vec::new(),
            subscribe: Vec::new(),
            running: None,
            no_default: false,
        };
        for attr in attrs.iter().filter(|a| a.path().is_ident("config")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("crate") {
                    opts.krate = meta.value()?.parse()?;
                } else if meta.path.is_ident("listen") {
                    let content;
                    parenthesized!(content in meta.input);
                    opts.listen
                        .extend(Punctuated::<Type, Token![,]>::parse_terminated(&content)?);
                } else if meta.path.is_ident("subscribe") {
                    opts.subscribe.push(meta.value()?.parse()?);
                } else if meta.path.is_ident("running") {
                    opts.running = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("no_default") {
                    opts.no_default = true;
                } else {
                    return Err(meta.error(
                        "expected one of `crate`, `listen(..)`, `subscribe`, `running`, `no_default`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(opts)
    }
}

#[derive(Default)]
struct FieldOpts {
    name: Option<String>,
    key: Option<String>,
    description: Option<String>,
    range: Option<(Expr, Expr)>,
    step: Option<Expr>,
    suffix: Option<String>,
    default: Option<Expr>,
    skip: bool,
    listener: bool,
    is_default_variant: bool,
}

impl FieldOpts {
    fn parse(attrs: &[Attribute], variant: bool) -> syn::Result<Self> {
        let mut opts = Self {
            description: doc_string(attrs),
            ..Self::default()
        };
        for attr in attrs.iter().filter(|a| a.path().is_ident("config")) {
            attr.parse_nested_meta(|meta| {
                let string = |meta: &syn::meta::ParseNestedMeta| -> syn::Result<String> {
                    Ok(meta.value()?.parse::<LitStr>()?.value())
                };
                if meta.path.is_ident("name") {
                    opts.name = Some(string(&meta)?);
                } else if meta.path.is_ident("key") {
                    opts.key = Some(string(&meta)?);
                } else if variant && meta.path.is_ident("default") {
                    opts.is_default_variant = true;
                } else if variant {
                    return Err(meta.error("expected one of `name`, `key`, `default`"));
                } else if meta.path.is_ident("description") {
                    opts.description = Some(string(&meta)?);
                } else if meta.path.is_ident("suffix") {
                    opts.suffix = Some(string(&meta)?);
                } else if meta.path.is_ident("range") {
                    let expr: Expr = meta.value()?.parse()?;
                    let Expr::Range(range) = &expr else {
                        return Err(syn::Error::new_spanned(expr, "expected `min..=max`"));
                    };
                    let (Some(start), Some(end)) = (&range.start, &range.end) else {
                        return Err(syn::Error::new_spanned(range, "expected `min..=max`"));
                    };
                    opts.range = Some(((**start).clone(), (**end).clone()));
                } else if meta.path.is_ident("step") {
                    opts.step = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("default") {
                    opts.default = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("skip") {
                    opts.skip = true;
                } else if meta.path.is_ident("listener") {
                    opts.listener = true;
                } else {
                    return Err(meta.error(
                        "expected one of `name`, `key`, `description`, `range`, `step`, `suffix`, \
                         `default`, `skip`, `listener`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(opts)
    }
}

pub fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    let opts = ContainerOpts::parse(&input.attrs)?;
    match &input.data {
        Data::Struct(data) => derive_struct(input, &opts, data),
        Data::Enum(data) => derive_enum(input, &opts, data),
        Data::Union(_) => Err(syn::Error::new_spanned(input, "unions cannot be configs")),
    }
}

/// Checks that no two names map to the same storage key.
struct Keys(HashMap<u16, String>);

impl Keys {
    fn add(&mut self, key_name: &str, span: Span) -> syn::Result<u16> {
        let key = key_of(key_name);
        if let Some(other) = self.0.insert(key, key_name.to_owned()) {
            return Err(syn::Error::new(
                span,
                format!(
                    "`{key_name}` and `{other}` hash to the same storage key {key:#06x}; \
                     give one of them another `#[config(key = \"...\")]`"
                ),
            ));
        }
        Ok(key)
    }
}

fn field_meta(c: &Path, name: &str, key: u16, opts: &FieldOpts) -> TokenStream {
    let mut meta = quote!(#c::Field::new(#name, #key));
    if let Some(description) = &opts.description {
        meta.extend(quote!(.with_description(#description)));
    }
    if let Some((min, max)) = &opts.range {
        meta.extend(quote!(.with_range((#min) as f64, (#max) as f64)));
    }
    if let Some(step) = &opts.step {
        meta.extend(quote!(.with_step((#step) as f64)));
    }
    if let Some(suffix) = &opts.suffix {
        meta.extend(quote!(.with_suffix(#suffix)));
    }
    meta
}

fn derive_struct(
    input: &DeriveInput,
    opts: &ContainerOpts,
    data: &DataStruct,
) -> syn::Result<TokenStream> {
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            input,
            "config structs need named fields",
        ));
    };
    let c = &opts.krate;
    let ev = quote!(#c::__private::events);
    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let mut keys = Keys(HashMap::new());
    let mut statics = Vec::new();
    let mut refs = Vec::new();
    let mut muts = Vec::new();
    let mut children = Vec::new();
    let mut defaults = Vec::new();

    for (index, field) in fields.named.iter().enumerate() {
        let fopts = FieldOpts::parse(&field.attrs, false)?;
        let name_ident = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let default = match &fopts.default {
            Some(expr) => quote!(#expr),
            None => quote!(::core::default::Default::default()),
        };
        defaults.push(quote!(#name_ident: #default));

        if fopts.listener {
            children.push(quote! {
                sub.child(
                    |s: &mut Self| ::core::option::Option::Some(&mut s.#name_ident),
                    <#ty as #ev::EventListener>::running,
                    <#ty as #ev::EventListener>::subscribe,
                );
            });
            continue;
        }
        if fopts.skip {
            continue;
        }

        let raw = name_ident.to_string();
        let raw = raw.strip_prefix("r#").unwrap_or(&raw);
        let name = fopts.name.clone().unwrap_or_else(|| raw.to_owned());
        let key = keys.add(fopts.key.as_deref().unwrap_or(raw), name_ident.span())?;
        let static_ident = format_ident!("__FIELD_{}", index);
        let meta = field_meta(c, &name, key, &fopts);
        statics.push(quote!(static #static_ident: #c::Field = #meta;));
        refs.push(quote!(#c::FieldRef::new(&#static_ident, &self.#name_ident)));
        muts.push(quote!(#c::FieldMut::new(&#static_ident, &mut self.#name_ident)));
        children.push(quote! {
            sub.child(
                |s: &mut Self| ::core::option::Option::Some(&mut s.#name_ident),
                <#ty as #c::Value>::is_active,
                <#ty as #c::Value>::subscribe_hooks,
            );
        });
    }

    let listen = &opts.listen;
    let custom = &opts.subscribe;
    let running = match &opts.running {
        Some(path) => quote!(#path(self)),
        None => quote!(true),
    };
    let default_impl = (!opts.no_default).then(|| {
        quote! {
            #[automatically_derived]
            impl #impl_generics ::core::default::Default for #ident #ty_generics #where_clause {
                fn default() -> Self {
                    Self { #(#defaults),* }
                }
            }
        }
    });

    Ok(quote! {
        #[allow(non_upper_case_globals, unused_variables, clippy::all)]
        const _: () = {
            #(#statics)*

            #[automatically_derived]
            impl #impl_generics #c::Group for #ident #ty_generics #where_clause {
                fn fields(&self) -> ::std::vec::Vec<#c::FieldRef<'_>> {
                    ::std::vec![#(#refs),*]
                }

                fn fields_mut(&mut self) -> ::std::vec::Vec<#c::FieldMut<'_>> {
                    ::std::vec![#(#muts),*]
                }
            }

            #[automatically_derived]
            impl #impl_generics #c::Value for #ident #ty_generics #where_clause {
                fn kind(&self) -> #c::Kind {
                    #c::Kind::Group
                }

                fn encode(&self, out: &mut ::std::vec::Vec<u8>) {
                    #c::group::encode(self, out);
                }

                fn decode(&mut self, bytes: &[u8], _: &#c::Field, errors: &mut #c::Errors) {
                    #c::group::decode(self, bytes, errors);
                }

                fn export(&self, _: &#c::Field) -> #c::NodeValue {
                    #c::NodeValue::Group { fields: #c::group::export(self) }
                }

                fn import(&mut self, value: &#c::NodeValue, _: &#c::Field, errors: &mut #c::Errors) {
                    #c::group::import_value(self, value, errors);
                }

                fn as_group(&self) -> ::core::option::Option<&dyn #c::Group> {
                    ::core::option::Option::Some(self)
                }

                fn as_group_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Group> {
                    ::core::option::Option::Some(self)
                }

                fn is_active(&self) -> bool {
                    #running
                }

                fn subscribe_hooks(sub: &mut #ev::Subscriber<'_, Self>) {
                    #( let _ = sub.handler::<#listen>(); )*
                    #( #custom(sub); )*
                    #(#children)*
                }
            }

            #[automatically_derived]
            impl #impl_generics #ev::EventListener for #ident #ty_generics #where_clause {
                fn running(&self) -> bool {
                    <Self as #c::Value>::is_active(self)
                }

                fn subscribe(sub: &mut #ev::Subscriber<'_, Self>) {
                    <Self as #c::Value>::subscribe_hooks(sub);
                }
            }

            #default_impl
        };
    })
}

struct Variant<'a> {
    ident: &'a Ident,
    name: String,
    key: u16,
    inner: Option<&'a Type>,
}

fn derive_enum(
    input: &DeriveInput,
    opts: &ContainerOpts,
    data: &DataEnum,
) -> syn::Result<TokenStream> {
    let c = &opts.krate;
    let ev = quote!(#c::__private::events);
    let ident = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    if data.variants.is_empty() {
        return Err(syn::Error::new_spanned(
            input,
            "a config enum needs at least one variant",
        ));
    }
    if !opts.listen.is_empty() || !opts.subscribe.is_empty() || opts.running.is_some() {
        return Err(syn::Error::new_spanned(
            input,
            "`listen`, `subscribe` and `running` go on the structs inside the variants",
        ));
    }

    let mut keys = Keys(HashMap::new());
    let mut variants = Vec::new();
    let mut default_index = None;
    for (index, variant) in data.variants.iter().enumerate() {
        let vopts = FieldOpts::parse(&variant.attrs, true)?;
        let inner = match &variant.fields {
            Fields::Unit => None,
            Fields::Unnamed(f) if f.unnamed.len() == 1 => Some(&f.unnamed[0].ty),
            _ => {
                return Err(syn::Error::new_spanned(
                    variant,
                    "config enum variants are either unit (`Legit`) or wrap one config (`Motion(MotionFly)`)",
                ));
            }
        };
        if vopts.is_default_variant {
            if default_index.is_some() {
                return Err(syn::Error::new_spanned(
                    variant,
                    "only one variant can be `#[config(default)]`",
                ));
            }
            default_index = Some(index);
        }
        let raw = variant.ident.to_string();
        let key = keys.add(vopts.key.as_deref().unwrap_or(&raw), variant.ident.span())?;
        variants.push(Variant {
            ident: &variant.ident,
            name: vopts.name.unwrap_or(raw),
            key,
            inner,
        });
    }
    let is_mode = variants.iter().any(|v| v.inner.is_some());

    let count = variants.len();
    let names = variants.iter().map(|v| &v.name);
    let construct: Vec<_> = variants
        .iter()
        .map(|v| {
            let vi = v.ident;
            match v.inner {
                Some(_) => quote!(Self::#vi(::core::default::Default::default())),
                None => quote!(Self::#vi),
            }
        })
        .collect();
    let patterns: Vec<_> = variants
        .iter()
        .map(|v| {
            let vi = v.ident;
            match v.inner {
                Some(_) => quote!(Self::#vi(..)),
                None => quote!(Self::#vi),
            }
        })
        .collect();
    let indices: Vec<_> = (0..count).collect();
    let keys: Vec<_> = variants.iter().map(|v| v.key).collect();
    let mode_variants: Vec<_> = variants.iter().filter(|v| v.inner.is_some()).collect();
    let mode_idents: Vec<_> = mode_variants.iter().map(|v| v.ident).collect();
    let mode_types: Vec<_> = mode_variants
        .iter()
        .map(|v| v.inner.expect("filtered"))
        .collect();
    let default_ctor = &construct[default_index.unwrap_or(0)];

    let (kind, export, inner_ops) = if is_mode {
        (
            quote!(#c::Kind::Mode),
            quote! {
                #c::NodeValue::Mode {
                    value: ::std::string::ToString::to_string(__CHOICES[index]),
                    choices: #c::choice::names(&__CHOICES),
                    fields: match self {
                        #( Self::#mode_idents(inner) => #c::group::export_inner(inner, field), )*
                        #[allow(unreachable_patterns)]
                        _ => ::std::vec::Vec::new(),
                    },
                }
            },
            quote! {
                fn as_group(&self) -> ::core::option::Option<&dyn #c::Group> {
                    match self {
                        #( Self::#mode_idents(inner) => #c::Value::as_group(inner), )*
                        #[allow(unreachable_patterns)]
                        _ => ::core::option::Option::None,
                    }
                }

                fn as_group_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Group> {
                    match self {
                        #( Self::#mode_idents(inner) => #c::Value::as_group_mut(inner), )*
                        #[allow(unreachable_patterns)]
                        _ => ::core::option::Option::None,
                    }
                }
            },
        )
    } else {
        (
            quote!(#c::Kind::Choice),
            quote! {
                #c::NodeValue::Choice {
                    value: ::std::string::ToString::to_string(__CHOICES[index]),
                    choices: #c::choice::names(&__CHOICES),
                }
            },
            quote!(),
        )
    };

    let default_impl = (!opts.no_default).then(|| {
        quote! {
            #[automatically_derived]
            impl #impl_generics ::core::default::Default for #ident #ty_generics #where_clause {
                fn default() -> Self {
                    #default_ctor
                }
            }
        }
    });

    Ok(quote! {
        #[allow(non_upper_case_globals, unused_variables, clippy::all)]
        const _: () = {
            static __CHOICES: [&str; #count] = [#(#names),*];

            #[automatically_derived]
            impl #impl_generics #c::Choice for #ident #ty_generics #where_clause {
                fn choices(&self) -> &'static [&'static str] {
                    &__CHOICES
                }

                fn selected(&self) -> usize {
                    match self {
                        #( #patterns => #indices, )*
                    }
                }

                fn select(&mut self, index: usize) -> bool {
                    if index == #c::Choice::selected(self) {
                        return true;
                    }
                    *self = match index {
                        #( #indices => #construct, )*
                        _ => return false,
                    };
                    true
                }
            }

            #[automatically_derived]
            impl #impl_generics #c::Value for #ident #ty_generics #where_clause {
                fn kind(&self) -> #c::Kind {
                    #kind
                }

                fn encode(&self, out: &mut ::std::vec::Vec<u8>) {
                    let key: u16 = match self {
                        #( #patterns => #keys, )*
                    };
                    out.extend_from_slice(&key.to_le_bytes());
                    match self {
                        #( Self::#mode_idents(inner) => #c::Value::encode(inner, out), )*
                        #[allow(unreachable_patterns)]
                        _ => {}
                    }
                }

                fn decode(&mut self, bytes: &[u8], field: &#c::Field, errors: &mut #c::Errors) {
                    let ::core::option::Option::Some((key, rest)) = #c::codec::split_key(bytes) else {
                        errors.push(#c::ErrorKind::UnexpectedEof);
                        return;
                    };
                    let index = match key {
                        #( #keys => #indices, )*
                        _ => {
                            errors.push(#c::ErrorKind::UnknownVariant(::std::format!("key {key:#06x}")));
                            return;
                        }
                    };
                    #c::Choice::select(self, index);
                    match self {
                        #( Self::#mode_idents(inner) => #c::Value::decode(inner, rest, field, errors), )*
                        #[allow(unreachable_patterns)]
                        _ => {}
                    }
                }

                fn export(&self, field: &#c::Field) -> #c::NodeValue {
                    let index = #c::Choice::selected(self);
                    #export
                }

                fn import(&mut self, value: &#c::NodeValue, field: &#c::Field, errors: &mut #c::Errors) {
                    let ::core::option::Option::Some(index) = #c::choice::find(&__CHOICES, value, errors) else {
                        return;
                    };
                    #c::Choice::select(self, index);
                    if let #c::NodeValue::Mode { fields, .. } = value {
                        match self {
                            #( Self::#mode_idents(inner) => #c::group::import_inner(inner, fields, errors), )*
                            #[allow(unreachable_patterns)]
                            _ => {}
                        }
                    }
                }

                fn as_choice(&self) -> ::core::option::Option<&dyn #c::Choice> {
                    ::core::option::Option::Some(self)
                }

                fn as_choice_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Choice> {
                    ::core::option::Option::Some(self)
                }

                #inner_ops

                fn subscribe_hooks(sub: &mut #ev::Subscriber<'_, Self>) {
                    #(
                        sub.child_or_default(
                            |s: &mut Self| match s {
                                Self::#mode_idents(inner) => ::core::option::Option::Some(inner),
                                #[allow(unreachable_patterns)]
                                _ => ::core::option::Option::None,
                            },
                            <#mode_types as #c::Value>::is_active,
                            <#mode_types as #c::Value>::subscribe_hooks,
                        );
                    )*
                    let _ = sub;
                }
            }

            #default_impl
        };
    })
}
