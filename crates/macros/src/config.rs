use std::collections::HashMap;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, Data, DataEnum, DataStruct, DeriveInput, Expr, Fields, Ident, LitInt, LitStr, Path,
    Token, Type, parenthesized,
};

use crate::attrs::doc_string;

struct ContainerOpts {
    krate: Path,
    listen: Vec<Type>,
    subscribe: Vec<Path>,
    running: Option<Path>,
    on_changed: Option<Path>,
    no_default: bool,
}

impl ContainerOpts {
    fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut opts = Self {
            krate: syn::parse_quote!(::configuration),
            listen: Vec::new(),
            subscribe: Vec::new(),
            running: None,
            on_changed: None,
            no_default: false,
        };
        for attr in attrs.iter().filter(|a| a.path().is_ident("config")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("crate") {
                    opts.krate = meta.value()?.parse()?;
                } else if meta.path.is_ident("listen") {
                    let content;
                    parenthesized!(content in meta.input);
                    opts.listen.extend(Punctuated::<Type, Token![,]>::parse_terminated(&content)?);
                } else if meta.path.is_ident("subscribe") {
                    opts.subscribe.push(meta.value()?.parse()?);
                } else if meta.path.is_ident("running") {
                    opts.running = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("on_changed") {
                    opts.on_changed = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("no_default") {
                    opts.no_default = true;
                } else {
                    return Err(meta.error(
                        "expected one of `crate`, `listen(..)`, `subscribe`, `running`, `on_changed`, `no_default`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(opts)
    }
}

/// Options of the value type: `ident = expr` or a bare `ident` flag.
struct OptionSet {
    ident: Ident,
    value: Option<Expr>,
}

#[derive(Default)]
struct FieldOpts {
    name: Option<String>,
    key: Option<String>,
    id: Option<u8>,
    description: Option<String>,
    default: Option<Expr>,
    skip: bool,
    listener: bool,
    flatten: bool,
    on_changed: Option<Path>,
    visible: Option<Path>,
    is_default_variant: bool,
    options: Vec<OptionSet>,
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
                } else if meta.path.is_ident("id") {
                    let lit: LitInt = meta.value()?.parse()?;
                    let id: u8 = lit.base10_parse()?;
                    if id >= 60 {
                        return Err(syn::Error::new_spanned(lit, "ids go from 0 to 59"));
                    }
                    opts.id = Some(id);
                } else if variant && meta.path.is_ident("default") {
                    opts.is_default_variant = true;
                } else if variant {
                    return Err(meta.error("expected one of `name`, `key`, `id`, `default`"));
                } else if meta.path.is_ident("description") {
                    opts.description = Some(string(&meta)?);
                } else if meta.path.is_ident("default") {
                    opts.default = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("skip") {
                    opts.skip = true;
                } else if meta.path.is_ident("listener") {
                    opts.listener = true;
                } else if meta.path.is_ident("flatten") {
                    opts.flatten = true;
                } else if meta.path.is_ident("on_changed") {
                    opts.on_changed = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("visible") {
                    opts.visible = Some(meta.value()?.parse()?);
                } else if let Some(ident) = meta.path.get_ident() {
                    let value = if meta.input.peek(Token![=]) {
                        Some(meta.value()?.parse()?)
                    } else {
                        None
                    };
                    opts.options.push(OptionSet {
                        ident: ident.clone(),
                        value,
                    });
                } else {
                    return Err(meta.error("expected an option name"));
                }
                Ok(())
            })?;
        }
        Ok(opts)
    }

    fn binary_key(&self) -> Option<String> {
        self.id.map(|id| format!("_{id}"))
    }
}

pub fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &input.generics,
            "config types cannot be generic",
        ));
    }
    let opts = ContainerOpts::parse(&input.attrs)?;
    match &input.data {
        Data::Struct(data) => derive_struct(input, &opts, data),
        Data::Enum(data) => derive_enum(input, &opts, data),
        Data::Union(_) => Err(syn::Error::new_spanned(input, "unions cannot be configs")),
    }
}

/// Checks that no two fields (or variants) share an identifier.
#[derive(Default)]
struct Idents(HashMap<String, String>);

impl Idents {
    fn add(&mut self, ident: &str, owner: &str, span: Span) -> syn::Result<()> {
        if let Some(other) = self.0.insert(ident.to_owned(), owner.to_owned()) {
            return Err(syn::Error::new(
                span,
                format!("`{owner}` and `{other}` both use the identifier `{ident}`"),
            ));
        }
        Ok(())
    }
}

/// `Value::toggled`: calls the type's `ToggleHooks`, if it has them.
fn toggled(c: &Path) -> TokenStream {
    let ev = quote!(#c::__private::events);
    quote! {
        fn toggled(&mut self, enabled: bool, cx: &mut #ev::Ctx<'_, Self>) {
            #[allow(unused_imports)]
            use #c::__private::{ViaNothing as _, ViaToggleHooks as _};
            (&#c::__private::ToggleProbe::<Self>(::core::marker::PhantomData)).toggled(self, enabled, cx);
        }
    }
}

fn common_impls(
    c: &Path,
    ident: &Ident,
    opts: &ContainerOpts,
    default_body: TokenStream,
) -> TokenStream {
    let serde = quote!(#c::__private::serde);
    let default_impl = (!opts.no_default).then(|| {
        quote! {
            #[automatically_derived]
            impl ::core::default::Default for #ident {
                fn default() -> Self {
                    #default_body
                }
            }
        }
    });
    quote! {
        #[automatically_derived]
        impl #c::Setting for #ident {
            type Options = ();
            const OPTIONS: () = ();
        }

        #[automatically_derived]
        impl<'de> #serde::Deserialize<'de> for #ident {
            fn deserialize<D: #serde::Deserializer<'de>>(deserializer: D) -> ::core::result::Result<Self, D::Error> {
                let mut value = <Self as ::core::default::Default>::default();
                let mut erased = <dyn #c::__private::erased_serde::Deserializer>::erase(deserializer);
                #c::Value::deserialize_in_place(&mut value, &#c::Field::ROOT, &mut erased)
                    .map_err(<D::Error as #serde::de::Error>::custom)?;
                ::core::result::Result::Ok(value)
            }
        }

        #default_impl
    }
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
    let serde = quote!(#c::__private::serde);
    let ident = &input.ident;

    let mut idents = Idents::default();
    let mut statics = Vec::new();
    let mut keys = Vec::new();
    let mut refs = Vec::new();
    let mut muts = Vec::new();
    let mut children = Vec::new();
    let mut states = Vec::new();
    let mut defaults = Vec::new();
    let mut on_changed = Vec::new();
    let mut visible = Vec::new();

    for (index, field) in fields.named.iter().enumerate() {
        let fopts = FieldOpts::parse(&field.attrs, false)?;
        let field_ident = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let default = match &fopts.default {
            Some(expr) => quote!(#expr),
            None => quote!(::core::default::Default::default()),
        };
        defaults.push(quote!(#field_ident: #default));

        if fopts.skip && !fopts.listener {
            continue;
        }
        children.push(quote! {
            sub.child(
                |s: &mut Self| ::core::option::Option::Some(&mut s.#field_ident),
                <#ty as #ev::EventListener>::running,
                <#ty as #ev::EventListener>::subscribe,
            );
        });
        states.push(quote! {
            #ev::EventListener::update_state(&mut self.#field_ident, parent_enabled, &|| {
                path().child(
                    |s: &mut Self| ::core::option::Option::Some(&mut s.#field_ident),
                    <#ty as #ev::EventListener>::running,
                )
            });
        });
        if fopts.listener {
            continue;
        }
        if fopts.flatten {
            refs.push(quote!(fields.extend(#c::Group::fields(&self.#field_ident));));
            muts.push(quote!(fields.extend(#c::Group::fields_mut(&mut self.#field_ident));));
            on_changed.push(quote! {
                if #c::Group::fields(&self.#field_ident).iter().any(|f| ::core::ptr::eq(f.field(), field)) {
                    #c::Group::changed(&mut self.#field_ident, field);
                }
            });
            visible.push(quote! {
                if !#c::Group::is_visible(&self.#field_ident, field) {
                    return false;
                }
            });
            continue;
        }

        let raw = field_ident.to_string();
        let raw = raw.strip_prefix("r#").unwrap_or(&raw).to_owned();
        let name = fopts.name.clone().unwrap_or_else(|| raw.clone());
        let key = fopts.key.clone().unwrap_or(raw);
        let binary_key = fopts.binary_key();
        idents.add(&key, &field_ident.to_string(), field_ident.span())?;
        if let Some(binary_key) = &binary_key {
            idents.add(binary_key, &field_ident.to_string(), field_ident.span())?;
        }

        let options_ident = format_ident!("__OPTIONS_{}", index);
        let field_static = format_ident!("__FIELD_{}", index);
        let sets = fopts.options.iter().map(|set| {
            let option = &set.ident;
            match &set.value {
                Some(value) => quote!(options.#option = ::core::option::Option::Some(#value);),
                None => quote!(options.#option = true;),
            }
        });
        statics.push(quote! {
            static #options_ident: <#ty as #c::Setting>::Options = {
                #[allow(unused_mut)]
                let mut options = <#ty as #c::Setting>::OPTIONS;
                #(#sets)*
                options
            };
        });
        let mut meta = quote!(#c::Field::new(#name, #key, &#options_ident));
        if let Some(binary_key) = &binary_key {
            meta.extend(quote!(.with_binary_key(#binary_key)));
        }
        if let Some(description) = &fopts.description {
            meta.extend(quote!(.with_description(#description)));
        }
        statics.push(quote!(static #field_static: #c::Field = #meta;));
        if let Some(path) = &fopts.on_changed {
            on_changed.push(quote! {
                if ::core::ptr::eq(field, &#field_static) {
                    #path(self);
                }
            });
        }
        if let Some(path) = &fopts.visible {
            visible.push(quote! {
                if ::core::ptr::eq(field, &#field_static) {
                    return #path(self);
                }
            });
        }
        keys.push(binary_key.unwrap_or(key));
        refs.push(quote!(fields.push(#c::FieldRef::new(&#field_static, &self.#field_ident));));
        muts.push(quote!(fields.push(#c::FieldMut::new(&#field_static, &mut self.#field_ident));));
    }

    let key_count = keys.len();
    let listen = &opts.listen;
    let custom = &opts.subscribe;
    let running = match &opts.running {
        Some(path) => quote!(#path(self)),
        None => quote!(true),
    };
    let toggled = toggled(c);
    let common = common_impls(c, ident, opts, quote!(Self { #(#defaults),* }));
    let container_changed = opts
        .on_changed
        .as_ref()
        .map(|path| quote!(#path(self, field);));

    Ok(quote! {
        #[allow(non_upper_case_globals, unused_variables, clippy::all)]
        const _: () = {
            #(#statics)*
            static __KEYS: [&str; #key_count] = [#(#keys),*];

            #[automatically_derived]
            impl #c::Group for #ident {
                fn fields(&self) -> ::std::vec::Vec<#c::FieldRef<'_>> {
                    let mut fields = ::std::vec::Vec::new();
                    #(#refs)*
                    fields
                }

                fn fields_mut(&mut self) -> ::std::vec::Vec<#c::FieldMut<'_>> {
                    let mut fields = ::std::vec::Vec::new();
                    #(#muts)*
                    fields
                }

                fn changed(&mut self, field: &'static #c::Field) {
                    #(#on_changed)*
                    #container_changed
                }

                fn is_visible(&self, field: &'static #c::Field) -> bool {
                    #(#visible)*
                    true
                }
            }

            #[automatically_derived]
            impl #serde::Serialize for #ident {
                fn serialize<S: #serde::Serializer>(&self, serializer: S) -> ::core::result::Result<S::Ok, S::Error> {
                    #c::group::serialize(self, serializer)
                }
            }

            #[automatically_derived]
            impl #c::Value for #ident {
                fn kind(&self) -> #c::Kind {
                    #c::Kind::Group
                }

                fn deserialize_in_place<'de>(
                    &mut self,
                    _: &#c::Field,
                    deserializer: &mut dyn #c::__private::erased_serde::Deserializer<'de>,
                ) -> ::core::result::Result<(), #c::__private::erased_serde::Error> {
                    #c::group::deserialize_in_place(self, &__KEYS, deserializer)
                }

                fn export(&self, _: &#c::Field) -> #c::NodeValue {
                    #c::NodeValue::Group { fields: #c::group::export(self) }
                }

                fn as_group(&self) -> ::core::option::Option<&dyn #c::Group> {
                    ::core::option::Option::Some(self)
                }

                fn as_group_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Group> {
                    ::core::option::Option::Some(self)
                }

                #toggled
            }

            #[automatically_derived]
            impl #ev::EventListener for #ident {
                fn running(&self) -> bool {
                    #running
                }

                fn subscribe(sub: &mut #ev::Subscriber<'_, Self>) {
                    {
                        #[allow(unused_imports)]
                        use #ev::__private::{ViaHandlers as _, ViaNothing as _};
                        (&#ev::__private::Probe::<Self>(::core::marker::PhantomData)).subscribe_handlers(sub);
                    }
                    #( let _ = sub.handler::<#listen>(); )*
                    #( #custom(sub); )*
                    #(#children)*
                }

                fn update_state(
                    &mut self,
                    parent_enabled: bool,
                    path: &dyn ::core::ops::Fn() -> #ev::Handle<Self>,
                ) {
                    #(#states)*
                }
            }

            #common
        };
    })
}

fn derive_enum(
    input: &DeriveInput,
    opts: &ContainerOpts,
    data: &DataEnum,
) -> syn::Result<TokenStream> {
    let c = &opts.krate;
    let ev = quote!(#c::__private::events);
    let serde = quote!(#c::__private::serde);
    let ident = &input.ident;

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

    let mut idents = Idents::default();
    let mut variant_metas = Vec::new();
    let mut variant_keys = Vec::new();
    let mut construct = Vec::new();
    let mut patterns = Vec::new();
    let mut modes = Vec::new();
    let mut default_index = None;
    for (index, variant) in data.variants.iter().enumerate() {
        let vopts = FieldOpts::parse(&variant.attrs, true)?;
        let vi = &variant.ident;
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
        let raw = vi.to_string();
        let name = vopts.name.clone().unwrap_or_else(|| raw.clone());
        let key = vopts.key.clone().unwrap_or(raw);
        let binary_key = vopts.binary_key();
        idents.add(&key, &vi.to_string(), vi.span())?;
        if let Some(binary_key) = &binary_key {
            idents.add(binary_key, &vi.to_string(), vi.span())?;
        }
        let mut meta = quote!(#c::Variant::new(#name, #key));
        if let Some(binary_key) = &binary_key {
            meta.extend(quote!(.with_binary_key(#binary_key)));
        }
        variant_metas.push(meta);
        variant_keys.push(binary_key.unwrap_or(key));
        match inner {
            Some(ty) => {
                construct.push(quote!(Self::#vi(::core::default::Default::default())));
                patterns.push(quote!(Self::#vi(..)));
                modes.push((vi, ty));
            }
            None => {
                construct.push(quote!(Self::#vi));
                patterns.push(quote!(Self::#vi));
            }
        }
    }
    let is_mode = !modes.is_empty();
    let count = variant_metas.len();
    let indices: Vec<_> = (0..count).collect();
    let mode_idents: Vec<_> = modes.iter().map(|(vi, _)| *vi).collect();
    let mode_types: Vec<_> = modes.iter().map(|(_, ty)| *ty).collect();
    let kind = if is_mode {
        quote!(#c::Kind::Mode)
    } else {
        quote!(#c::Kind::Choice)
    };
    // Options combine into a `MultiChoice`, like `Target::Players | Target::Mobs`.
    let operators = (!is_mode).then(|| {
        quote! {
            #[automatically_derived]
            impl<R: ::core::convert::Into<#c::MultiChoice<Self>>> ::core::ops::BitOr<R> for #ident {
                type Output = #c::MultiChoice<Self>;

                fn bitor(self, options: R) -> Self::Output {
                    #c::MultiChoice::from(self) | options
                }
            }

            /// Every option but this one.
            #[automatically_derived]
            impl ::core::ops::Not for #ident {
                type Output = #c::MultiChoice<Self>;

                fn not(self) -> Self::Output {
                    !#c::MultiChoice::from(self)
                }
            }
        }
    });
    let toggled = toggled(c);
    let common = common_impls(
        c,
        ident,
        opts,
        construct[default_index.unwrap_or(0)].clone(),
    );

    Ok(quote! {
        #[allow(non_upper_case_globals, unused_variables, unreachable_patterns, clippy::all)]
        const _: () = {
            static __VARIANTS: [#c::Variant; #count] = [#(#variant_metas),*];
            static __KEYS: [&str; #count] = [#(#variant_keys),*];

            #[automatically_derived]
            impl #c::Choice for #ident {
                fn variants(&self) -> &'static [#c::Variant] {
                    &__VARIANTS
                }

                fn variant_keys(&self) -> &'static [&'static str] {
                    &__KEYS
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

                fn active(&self) -> ::core::option::Option<&dyn #c::Value> {
                    match self {
                        #( Self::#mode_idents(inner) => ::core::option::Option::Some(inner), )*
                        _ => ::core::option::Option::None,
                    }
                }

                fn active_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Value> {
                    match self {
                        #( Self::#mode_idents(inner) => ::core::option::Option::Some(inner), )*
                        _ => ::core::option::Option::None,
                    }
                }
            }

            #[automatically_derived]
            impl #serde::Serialize for #ident {
                fn serialize<S: #serde::Serializer>(&self, serializer: S) -> ::core::result::Result<S::Ok, S::Error> {
                    #c::choices::serialize(self, serializer)
                }
            }

            #[automatically_derived]
            impl #c::Value for #ident {
                fn kind(&self) -> #c::Kind {
                    #kind
                }

                fn deserialize_in_place<'de>(
                    &mut self,
                    _: &#c::Field,
                    deserializer: &mut dyn #c::__private::erased_serde::Deserializer<'de>,
                ) -> ::core::result::Result<(), #c::__private::erased_serde::Error> {
                    #c::choices::deserialize_in_place(self, deserializer)
                }

                fn export(&self, _: &#c::Field) -> #c::NodeValue {
                    #c::choices::export(self, #is_mode)
                }

                fn to_tag(&self) -> ::core::option::Option<::std::string::String> {
                    ::core::option::Option::Some(#c::Choice::selected_name(self).into())
                }

                fn as_choice(&self) -> ::core::option::Option<&dyn #c::Choice> {
                    ::core::option::Option::Some(self)
                }

                fn as_choice_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Choice> {
                    ::core::option::Option::Some(self)
                }

                fn as_group(&self) -> ::core::option::Option<&dyn #c::Group> {
                    #c::Choice::active(self).and_then(#c::Value::as_group)
                }

                fn as_group_mut(&mut self) -> ::core::option::Option<&mut dyn #c::Group> {
                    #c::Choice::active_mut(self).and_then(#c::Value::as_group_mut)
                }

                #toggled
            }

            /// Every mode is subscribed; its hooks run only while it is selected.
            #[automatically_derived]
            impl #ev::EventListener for #ident {
                fn subscribe(sub: &mut #ev::Subscriber<'_, Self>) {
                    {
                        #[allow(unused_imports)]
                        use #ev::__private::{ViaHandlers as _, ViaNothing as _};
                        (&#ev::__private::Probe::<Self>(::core::marker::PhantomData)).subscribe_handlers(sub);
                    }
                    #(
                        sub.child_or_default(
                            |s: &mut Self| match s {
                                Self::#mode_idents(inner) => ::core::option::Option::Some(inner),
                                _ => ::core::option::Option::None,
                            },
                            <#mode_types as #ev::EventListener>::running,
                            <#mode_types as #ev::EventListener>::subscribe,
                        );
                    )*
                }

                fn update_state(
                    &mut self,
                    parent_enabled: bool,
                    path: &dyn ::core::ops::Fn() -> #ev::Handle<Self>,
                ) {
                    match self {
                        #(
                            Self::#mode_idents(inner) => #ev::EventListener::update_state(
                                inner,
                                parent_enabled,
                                &|| path().child(
                                    |s: &mut Self| match s {
                                        Self::#mode_idents(inner) => ::core::option::Option::Some(inner),
                                        _ => ::core::option::Option::None,
                                    },
                                    <#mode_types as #ev::EventListener>::running,
                                ),
                            ),
                        )*
                        _ => {}
                    }
                }
            }

            #operators

            #common
        };
    })
}
