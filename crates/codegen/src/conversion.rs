//! What converts the objects of the game to the classes of `client`, and back.

use patchit_bindgen::{Bindings, Class};
use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::model::{self, Construction, Model, Shape, StructField, Ty, Variants};
use crate::{Result, names};

/// Classes that have types in the `jni` crate, which the bindings use.
const JNI_TYPES: &[(&str, &str)] = &[
    ("java/lang/Class", "JClass"),
    ("java/lang/String", "JString"),
    ("java/util/Collection", "JCollection"),
    ("java/util/List", "JList"),
    ("java/util/Map", "JMap"),
    ("java/util/Set", "JSet"),
];

/// The implementations of `Codec` for all types of the model, and what reads and writes any
/// packet. The bindings are at the root of the crate that includes the code.
pub fn conversion(model: &Model, bindings: &Bindings) -> Result<TokenStream> {
    let generator = Generator { model, bindings };
    let mut code = TokenStream::new();
    for (class, shape) in &model.types {
        code.extend(generator.implementation(class, shape)?);
    }
    code.extend(generator.packets());
    code.extend(generator.registries()?);
    code.extend(generator.components());
    code.extend(generator.entity_data()?);
    Ok(code)
}

struct Generator<'a> {
    model: &'a Model,
    bindings: &'a Bindings,
}

impl<'a> Generator<'a> {
    fn class(&self, name: &str) -> Result<Class<'a>> {
        let class = self.bindings.class(name);
        Ok(class.ok_or_else(|| format!("no class {name}"))?)
    }

    /// The path of the bindings of a class.
    fn path(&self, name: &str) -> Result<TokenStream> {
        let path = self.class(name)?.rust_path();
        let path = path.ok_or_else(|| format!("no bindings for {name}"))?;
        Ok(names::tokens(&format!("crate::{path}")))
    }

    /// The codec of a value inside of `owner`.
    fn codec(&self, ty: &Ty, owner: &str) -> String {
        let all = |types: &[Ty]| -> Vec<String> {
            types.iter().map(|ty| self.codec(ty, owner)).collect()
        };
        match ty {
            Ty::Primitive(letter) => format!("Boxed<{}>", model::primitive(*letter)),
            Ty::Manual(i, arguments) => {
                let codec = model::manual_codec(*i, &all(arguments));
                format!("codec::{}", codec.replace("RawObject", "codec::Raw"))
            }
            Ty::Data(class, arguments) => {
                let name = names::type_name(class);
                let codec = match &all(arguments)[..] {
                    [] => format!("{}::{name}", self.module(class)),
                    arguments => model::generic(&format!("{name}Of"), arguments),
                };
                match self.model.is_circular(owner, class) {
                    true => format!("codec::InBox<{codec}>"),
                    false => codec,
                }
            }
            Ty::Registered(class) => {
                format!("codec::Entry<data::{}>", names::type_name(class))
            }
            Ty::RegisteredHolder(class) => {
                format!("codec::EntryHolder<data::{}>", names::type_name(class))
            }
            Ty::HolderSet(element) => {
                format!("codec::HolderSetOf<{}>", self.codec(element, owner))
            }
            Ty::PrimitiveArray('B') => "codec::Bytes".to_owned(),
            Ty::PrimitiveArray(letter) => {
                format!("codec::Numbers<{}>", model::primitive(*letter))
            }
            Ty::Array(element, descriptor) => format!(
                "codec::ArrayOf<{}, {}>",
                self.codec(element, owner),
                self.java(descriptor)
                    .unwrap_or_else(|| "JObject<'static>".to_owned()),
            ),
            Ty::Nullable(ty) => format!("codec::Nullable<{}>", self.codec(ty, owner)),
            Ty::Parameter(name) => name.clone(),
            Ty::Raw => "codec::Raw".to_owned(),
        }
    }

    fn module(&self, class: &str) -> &'static str {
        match self.model.packets.contains(class) {
            true => "packet",
            false => "data",
        }
    }

    /// The type of the bindings for a descriptor. `None` for plain objects.
    fn java(&self, descriptor: &str) -> Option<String> {
        if let Some(element) = descriptor.strip_prefix('[') {
            return Some(match element.as_bytes() {
                [letter] => format!("JPrimitiveArray<'static, {}>", jni_primitive(*letter)),
                _ => {
                    let element = self.java(element);
                    let element = element.unwrap_or_else(|| "JObject<'static>".to_owned());
                    format!("JObjectArray<'static, {element}>")
                }
            });
        }
        let name = descriptor.strip_prefix('L')?.strip_suffix(';')?;
        if let Some((_, java)) = JNI_TYPES.iter().find(|(class, _)| *class == name) {
            return Some(format!("{java}<'static>"));
        }
        let path = self.bindings.class(name)?.rust_path()?;
        Some(format!("crate::{path}<'static>"))
    }

    fn implementation(&self, class: &str, shape: &Shape) -> Result<TokenStream> {
        let (module, name) = (format_ident!("{}", self.module(class)), ident(class));
        let java = self.path(class)?;
        match shape {
            Shape::Enum(constants) => {
                let fields = constants.iter().map(|constant| {
                    let field = self.class(class)?.fields().find(|f| f.name() == *constant);
                    let getter = field.and_then(|f| f.rust_getter());
                    let getter = getter.ok_or_else(|| format!("no {class}.{constant}"))?;
                    let (variant, getter) = (names::variant(constant), names::tokens(getter));
                    Ok(quote!(Self::#variant => #java::#getter(env)?.into(),))
                });
                let fields = fields.collect::<Result<Vec<_>>>()?;
                Ok(quote! {
                    impl codec::Constant for #module::#name {
                        type Java = #java<'static>;

                        const ALL: &'static [Self] = #module::#name::ALL;

                        fn java<'local>(self, env: &mut Env<'local>) -> Result<JObject<'local>> {
                            Ok(match self { #(#fields)* })
                        }
                    }

                    impl Codec for #module::#name {
                        type Rust = Self;

                        fn read<'local>(
                            env: &mut Env<'local>,
                            java: JObject<'local>,
                        ) -> Result<Self> {
                            codec::read_constant(env, java)
                        }

                        fn write<'local>(
                            env: &mut Env<'local>,
                            value: &Self,
                        ) -> Result<JObject<'local>> {
                            codec::Constant::java(*value, env)
                        }
                    }
                })
            }
            Shape::Variants(Variants {
                classes,
                singletons,
                has_others,
            }) => {
                let (mut reads, mut writes) = (Vec::new(), Vec::new());
                for (sub_class, ty) in classes {
                    let java = self.path(sub_class)?;
                    let variant = names::variant(names::inner_name(sub_class));
                    let codec = names::tokens(&self.codec(ty, class));
                    reads.push(quote! {
                        if env.as_cast::<#java>(&java).is_ok() {
                            return Ok(Self::#variant(<#codec as Codec>::read(env, java)?));
                        }
                    });
                    writes.push(quote! {
                        Self::#variant(value) => <#codec as Codec>::write(env, value),
                    });
                }
                for (owner, field) in singletons {
                    let variant = names::singleton(class, owner, field);
                    let getter = self.static_getter(owner, field)?;
                    reads.push(quote! {
                        let singleton = #getter(env)?;
                        if env.is_same_object(&java, &singleton)? {
                            return Ok(Self::#variant);
                        }
                    });
                    writes.push(quote!(Self::#variant => Ok(#getter(env)?.into()),));
                }
                let read_other = match has_others {
                    true => quote!(Ok(Self::Other(codec::Raw::read(env, java)?))),
                    false => {
                        let name = names::type_name(class);
                        quote!(Err(codec::unknown(env, #name, &java)))
                    }
                };
                let write_other = has_others
                    .then(|| quote!(Self::Other(value) => codec::Raw::write(env, value),));
                Ok(quote! {
                    impl Codec for #module::#name {
                        type Rust = Self;

                        fn read<'local>(
                            env: &mut Env<'local>,
                            java: JObject<'local>,
                        ) -> Result<Self> {
                            let java = codec::not_null(java)?;
                            #(#reads)*
                            #read_other
                        }

                        fn write<'local>(
                            env: &mut Env<'local>,
                            value: &Self,
                        ) -> Result<JObject<'local>> {
                            match value { #(#writes)* #write_other }
                        }
                    }
                })
            }
            Shape::Struct {
                parameters,
                fields,
                construction,
            } => {
                let read = self.read_struct(class, fields)?;
                let write = match construction {
                    Construction::Constructor(descriptor) => {
                        self.construct(class, fields, descriptor)?
                    }
                    Construction::Fields => self.set_fields(class, fields)?,
                    Construction::Singleton(field) => {
                        let getter = self.static_getter(class, field)?;
                        quote! {
                            let _ = value;
                            Ok(#getter(env)?.into())
                        }
                    }
                };
                let parameters: Vec<_> = parameters.iter().map(|p| format_ident!("{p}")).collect();
                let (marker, codec, rust) = if parameters.is_empty() {
                    (None, quote!(#module::#name), quote!(Self))
                } else {
                    let marker = format_ident!("{name}Of");
                    (
                        Some(quote! {
                            #[derive(Debug)]
                            pub struct #marker<#(#parameters),*>(PhantomData<(#(#parameters,)*)>);
                        }),
                        quote!(#marker<#(#parameters),*>),
                        quote!(#module::#name<#(#parameters::Rust),*>),
                    )
                };
                Ok(quote! {
                    #marker

                    impl<#(#parameters: Codec),*> Codec for #codec {
                        type Rust = #rust;

                        fn read<'local>(
                            env: &mut Env<'local>,
                            java: JObject<'local>,
                        ) -> Result<Self::Rust> {
                            #read
                        }

                        fn write<'local>(
                            env: &mut Env<'local>,
                            value: &Self::Rust,
                        ) -> Result<JObject<'local>> {
                            #write
                        }
                    }
                })
            }
        }
    }

    fn read_struct(&self, class: &str, fields: &[StructField]) -> Result<TokenStream> {
        let (module, name) = (format_ident!("{}", self.module(class)), ident(class));
        if fields.is_empty() {
            return Ok(quote! {
                let _ = env;
                codec::not_null(java)?;
                Ok(#module::#name)
            });
        }
        let java = self.path(class)?;
        let mut names = Vec::new();
        let mut reads = Vec::new();
        for field in fields {
            let owner = self.path(&field.java.owner)?;
            let (getter, _) = self.accessors(field)?;
            let name = names::field(&field.java.name);
            let object = quote!(AsRef::<#owner>::as_ref(&java).#getter(env)?);
            reads.push(if let Ty::Primitive(_) = field.ty {
                quote!(let #name = #object;)
            } else {
                let codec = names::tokens(&self.codec(&field.ty, class));
                quote! {
                    let #name = #object;
                    let #name = <#codec as Codec>::read(env, #name.into())?;
                }
            });
            names.push(name);
        }
        Ok(quote! {
            let java = env.cast_local::<#java>(codec::not_null(java)?)?;
            #(#reads)*
            Ok(#module::#name { #(#names),* })
        })
    }

    /// Declares the Java value of a field, with the type that the bindings want.
    fn write_field(&self, class: &str, field: &StructField) -> TokenStream {
        let (name, java) = (names::field(&field.java.name), local(field));
        if let Ty::Primitive(_) = field.ty {
            return quote!(let #java = value.#name;);
        }
        let codec = names::tokens(&self.codec(&field.ty, class));
        let cast = self.java(&field.java.descriptor).map(|ty| {
            let ty = names::tokens(&ty);
            quote!(let #java = env.cast_local::<#ty>(#java)?;)
        });
        quote! {
            let #java = <#codec as Codec>::write(env, &value.#name)?;
            #cast
        }
    }

    fn construct(
        &self,
        class: &str,
        fields: &[StructField],
        descriptor: &str,
    ) -> Result<TokenStream> {
        let java = self.path(class)?;
        let constructor = self
            .class(class)?
            .methods()
            .find(|m| m.is_constructor() && m.descriptor() == descriptor)
            .and_then(|m| m.rust_name())
            .ok_or_else(|| format!("no constructor {class}{descriptor}"))?;
        let constructor = names::tokens(constructor);
        let writes = fields.iter().map(|field| self.write_field(class, field));
        let arguments = fields.iter().map(argument);
        let ignored = fields.is_empty().then(|| quote!(let _ = value;));
        Ok(quote! {
            #ignored
            #(#writes)*
            Ok(#java::#constructor(env, #(#arguments),*)?.into())
        })
    }

    fn set_fields(&self, class: &str, fields: &[StructField]) -> Result<TokenStream> {
        let java = self.path(class)?;
        let mut sets = Vec::new();
        for field in fields {
            let owner = self.path(&field.java.owner)?;
            let (_, setter) = self.accessors(field)?;
            let (write, argument) = (self.write_field(class, field), argument(field));
            sets.push(quote! {
                #write
                AsRef::<#owner>::as_ref(&java).#setter(env, #argument)?;
            });
        }
        let ignored = fields.is_empty().then(|| quote!(let _ = value;));
        Ok(quote! {
            #ignored
            let java = codec::allocate::<#java>(env)?;
            #(#sets)*
            Ok(java.into())
        })
    }

    fn accessors(&self, field: &StructField) -> Result<(TokenStream, TokenStream)> {
        let owner = self.class(&field.java.owner)?;
        let bound = owner
            .fields()
            .find(|f| f.name() == field.java.name && !f.is_static())
            .and_then(|f| Some((f.rust_getter()?, f.rust_setter()?)));
        let (getter, setter) =
            bound.ok_or_else(|| format!("no {}.{}", field.java.owner, field.java.name))?;
        Ok((names::tokens(getter), names::tokens(setter)))
    }

    /// Reads and writes any packet, by the name of its class.
    fn packets(&self) -> TokenStream {
        let names = self.model.packets.iter().map(|class| ident(class));
        let names: Vec<_> = names.collect();
        let classes = self
            .model
            .packets
            .iter()
            .map(|class| class.replace('/', "."));
        quote! {
            /// `None` if it has none of the generated classes.
            pub fn read_packet<'local>(
                env: &mut Env<'local>,
                class: &str,
                java: JObject<'local>,
            ) -> Result<Option<packet::Packet>> {
                Ok(Some(match class {
                    #(#classes => <packet::#names as Codec>::read(env, java)?.into(),)*
                    _ => return Ok(None),
                }))
            }

            /// `None` if it has none of the generated classes.
            pub fn write_packet<'local>(
                env: &mut Env<'local>,
                value: &packet::Packet,
            ) -> Result<Option<JObject<'local>>> {
                match value {
                    #(packet::Packet::#names(value) => {
                        <packet::#names as Codec>::write(env, value).map(Some)
                    })*
                    _ => Ok(None),
                }
            }
        }
    }

    fn registries(&self) -> Result<TokenStream> {
        let mut code = TokenStream::new();
        for (class, registry) in &self.model.registries {
            let (name, getter) = (ident(class), self.registry(&registry.field)?);
            code.extend(quote! {
                impl codec::Registered for data::#name {
                    fn registry<'local>(env: &mut Env<'local>) -> Result<JObject<'local>> {
                        Ok(#getter(env)?.into())
                    }
                }
            });
        }
        Ok(code)
    }

    fn registry(&self, field: &str) -> Result<TokenStream> {
        self.static_getter("net/minecraft/core/registries/BuiltInRegistries", field)
    }

    fn static_getter(&self, class: &str, field: &str) -> Result<TokenStream> {
        let java = self.path(class)?;
        let getter = self.class(class)?.fields().find(|f| f.name() == field);
        let getter = getter.and_then(|f| f.rust_getter());
        let getter = names::tokens(getter.ok_or_else(|| format!("no {class}.{field}"))?);
        Ok(quote!(#java::#getter))
    }

    fn components(&self) -> TokenStream {
        let (mut reads, mut writes) = (Vec::new(), Vec::new());
        for component in &self.model.components {
            let id = format!("minecraft:{}", component.id);
            let name = names::variant(&component.id);
            let codec = names::tokens(&self.codec(&component.ty, ""));
            reads.push(quote! {
                #id => data::DataComponent::#name(<#codec as Codec>::read(env, java)?),
            });
            writes.push(quote! {
                data::DataComponent::#name(value) => <#codec as Codec>::write(env, value),
            });
        }
        quote! {
            pub fn read_component<'local>(
                env: &mut Env<'local>,
                component: data::DataComponentType,
                java: JObject<'local>,
            ) -> Result<data::DataComponent> {
                Ok(match component.id().as_str() {
                    #(#reads)*
                    _ => data::DataComponent::Other(component, codec::Raw::read(env, java)?),
                })
            }

            pub fn write_component<'local>(
                env: &mut Env<'local>,
                component: &data::DataComponent,
            ) -> Result<JObject<'local>> {
                match component {
                    #(#writes)*
                    data::DataComponent::Other(_, value) => codec::Raw::write(env, value),
                }
            }
        }
    }

    fn entity_data(&self) -> Result<TokenStream> {
        let (mut getters, mut reads, mut writes) = (Vec::new(), Vec::new(), Vec::new());
        for (i, constant) in self.model.entity_data.iter().enumerate() {
            let class = "net/minecraft/network/syncher/EntityDataSerializers";
            let getter = self.static_getter(class, &constant.field)?;
            let name = names::variant(&constant.field);
            let codec = names::tokens(&self.codec(&constant.ty, ""));
            getters.push(quote!(|env| Ok(#getter(env)?.into()),));
            reads.push(quote! {
                #i => data::EntityData::#name(<#codec as Codec>::read(env, java)?),
            });
            writes.push(quote! {
                data::EntityData::#name(value) => (#i, <#codec as Codec>::write(env, value)?),
            });
        }
        Ok(quote! {
            /// The `EntityDataSerializer`s, in the order of the numbers below.
            pub const SERIALIZERS: &[for<'local> fn(&mut Env<'local>) -> Result<JObject<'local>>] =
                &[#(#getters)*];

            pub fn read_entity_data<'local>(
                env: &mut Env<'local>,
                serializer: usize,
                java: JObject<'local>,
            ) -> Result<data::EntityData> {
                Ok(match serializer {
                    #(#reads)*
                    _ => return Err(patchit::Error::msg("unknown data of an entity")),
                })
            }

            /// The number of the serializer, and the value.
            pub fn write_entity_data<'local>(
                env: &mut Env<'local>,
                data: &data::EntityData,
            ) -> Result<(usize, JObject<'local>)> {
                Ok(match data { #(#writes)* })
            }
        })
    }
}

fn ident(class: &str) -> Ident {
    format_ident!("{}", names::type_name(class))
}

/// The variable for the Java value of a field.
fn local(field: &StructField) -> Ident {
    format_ident!("java_{}", names::field(&field.java.name))
}

fn argument(field: &StructField) -> TokenStream {
    let name = local(field);
    match field.ty {
        Ty::Primitive(_) => quote!(#name),
        _ => quote!(&#name),
    }
}

fn jni_primitive(letter: u8) -> &'static str {
    match letter {
        // The array of the JNI has its own `jboolean`.
        b'Z' => "jboolean",
        letter => model::primitive(char::from(letter)),
    }
}
