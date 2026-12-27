//! Types of the game whose classes in `client` are written by hand.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::marker::PhantomData;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use bindings::{FromJava, IntoJava};
use client::game::{
    self, Block, BlockState, Component, DataComponent, DataComponentPatch, DataComponentType,
    EntityDataValue, Holder, HolderSet, Identifier, Item, ItemStack, MerchantOffer, Nbt,
    RegistryEntry, ResourceKey, Stat, StatType, TagKey, TranslationArgument,
};
use client::item::Hand;
use client::packet::{self as packets};
use client::{DVec3, Rotation};
use patchit::jni::objects::{JCollection, JList, JObject, JString};
use patchit::jni::refs::Global;
use patchit::{Env, Error, Result};
use smol_str::SmolStr;
use uuid::Uuid;

use super::{Codec, EitherOf, ListOf, Raw, Text, UniqueId, not_null};
use crate::java::{
    JavaByteArrayInputStream, JavaByteArrayOutputStream, JavaDataInputStream, JavaDataOutputStream,
    JavaOptional,
};
use crate::net::minecraft::client::multiplayer::ClientPacketListener;
use crate::net::minecraft::commands::arguments::blocks::BlockStateParser;
use crate::net::minecraft::core::component as components;
use crate::net::minecraft::core::registries::BuiltInRegistries;
use crate::net::minecraft::core::{self, HolderGetter, HolderLookup_Provider, Registry};
use crate::net::minecraft::nbt::{self, NbtIo};
use crate::net::minecraft::network::protocol::Packet;
use crate::net::minecraft::network::syncher::{
    EntityDataSerializer, EntityDataSerializers, SynchedEntityData_DataValue,
};
use crate::net::minecraft::network::{Connection, chat};
use crate::net::minecraft::resources;
use crate::net::minecraft::stats;
use crate::net::minecraft::tags;
use crate::net::minecraft::world::entity::EntityReference;
use crate::net::minecraft::world::item::trading::MerchantOffers;
use crate::net::minecraft::world::level::block;
use crate::net::minecraft::world::phys::{self, HitResult};
use crate::net::minecraft::{util, world};
use crate::packets::{class, generated};

/// The value of an `Optional`, or null.
fn or_null<'local>(env: &mut Env<'local>, optional: JObject<'local>) -> Result<JObject<'local>> {
    let optional = env.cast_local::<JavaOptional>(optional)?;
    Ok(optional.or_else(env, JObject::null())?)
}

/// An `Identifier`.
#[derive(Debug)]
pub struct Id;

impl Codec for Id {
    type Rust = Identifier;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Identifier> {
        let java = env.cast_local::<resources::Identifier>(not_null(java)?)?;
        read_id(env, &java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Identifier) -> Result<JObject<'local>> {
        Ok(write_id(env, value)?.into())
    }
}

fn read_id(env: &mut Env, java: &resources::Identifier) -> Result<Identifier> {
    Ok(Identifier::new(java.to_string(env)?.try_to_string(env)?))
}

fn write_id<'local>(
    env: &mut Env<'local>,
    id: &Identifier,
) -> Result<resources::Identifier<'local>> {
    let id = env.new_string(id.as_str())?;
    Ok(resources::Identifier::parse(env, &id)?)
}

/// A `ResourceKey`.
#[derive(Debug)]
pub struct Key;

impl Codec for Key {
    type Rust = ResourceKey;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<ResourceKey> {
        let java = env.cast_local::<resources::ResourceKey>(not_null(java)?)?;
        let (registry, id) = (java.registry(env)?, java.identifier(env)?);
        Ok(ResourceKey {
            registry: read_id(env, &registry)?,
            id: read_id(env, &id)?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &ResourceKey) -> Result<JObject<'local>> {
        Ok(write_key(env, value)?.into())
    }
}

fn write_key<'local>(
    env: &mut Env<'local>,
    key: &ResourceKey,
) -> Result<resources::ResourceKey<'local>> {
    let (registry, id) = (write_id(env, &key.registry)?, write_id(env, &key.id)?);
    Ok(resources::ResourceKey::create_identifier_identifier(
        env, &registry, &id,
    )?)
}

fn registry_key<'local>(
    env: &mut Env<'local>,
    registry: &Identifier,
) -> Result<resources::ResourceKey<'local>> {
    let registry = write_id(env, registry)?;
    Ok(resources::ResourceKey::create_registry_key(env, &registry)?)
}

/// A `TagKey`.
#[derive(Debug)]
pub struct Tag;

impl Codec for Tag {
    type Rust = TagKey;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<TagKey> {
        let java = env.cast_local::<tags::TagKey>(not_null(java)?)?;
        let (registry, id) = (java.registry(env)?.identifier(env)?, java.location(env)?);
        Ok(TagKey {
            registry: read_id(env, &registry)?,
            id: read_id(env, &id)?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &TagKey) -> Result<JObject<'local>> {
        let (registry, id) = (
            registry_key(env, &value.registry)?,
            write_id(env, &value.id)?,
        );
        Ok(tags::TagKey::create(env, &registry, &id)?.into())
    }
}

thread_local! {
    static CONNECTION: RefCell<Option<Global<Connection<'static>>>> = const { RefCell::new(None) };
}

/// Makes objects for a connection: what a server has in its registries, only it knows.
pub fn for_connection<'local, T>(
    env: &mut Env<'local>,
    connection: &Connection,
    make: impl FnOnce(&mut Env<'local>) -> Result<T>,
) -> Result<T> {
    let connection = env.new_global_ref(connection)?;
    CONNECTION.replace(Some(connection));
    let made = make(env);
    CONNECTION.replace(None);
    made
}

/// Who handles the packets of the server. Null before the game itself has started.
fn listener<'local>(env: &mut Env<'local>) -> Result<ClientPacketListener<'local>> {
    let listener = CONNECTION.with_borrow(|connection| match connection {
        Some(connection) => connection.get_packet_listener(env),
        None => Ok(JObject::null()),
    })?;
    Ok(env
        .cast_local::<ClientPacketListener>(listener)
        .unwrap_or_default())
}

/// Finds a registry of the server, or one of the game while there is no server.
fn lookup<'local>(env: &mut Env<'local>, registry: &Identifier) -> Result<HolderGetter<'local>> {
    let listener = listener(env)?;
    let found = if listener.is_null() {
        let id = write_id(env, registry)?;
        let registries = BuiltInRegistries::registry(env)?;
        let found = registries.get_optional_identifier(env, &id)?;
        or_null(env, found)?
    } else {
        let registries = listener.registry_access(env)?;
        let registries = env.cast_local::<HolderLookup_Provider>(registries)?;
        let key = registry_key(env, registry)?;
        let found = registries.lookup(env, &key)?;
        or_null(env, found)?
    };
    if found.is_null() {
        return Err(Error::msg(format!("there is no registry {registry}")));
    }
    Ok(env.cast_local::<HolderGetter>(found)?)
}

/// A `Holder` of something that depends on the server.
#[derive(Debug)]
pub struct HolderOf<C>(PhantomData<C>);

impl<C: Codec> Codec for HolderOf<C> {
    type Rust = Holder<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = env.cast_local::<core::Holder>(not_null(java)?)?;
        let key = java.unwrap_key(env)?;
        let key = or_null(env, key)?;
        if !key.is_null() {
            return Key::read(env, key).map(Holder::Reference);
        }
        let value = java.value(env)?;
        Ok(Holder::Direct(Box::new(C::read(env, value)?)))
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        match value {
            Holder::Reference(key) => {
                let java = write_key(env, key)?;
                let found = lookup(env, &key.registry)?.get_resource_key(env, &java)?;
                let holder = or_null(env, found)?;
                match holder.is_null() {
                    true => Err(Error::msg(format!("{} has no {}", key.registry, key.id))),
                    false => Ok(holder),
                }
            }
            Holder::Direct(value) => {
                let value = C::write(env, value)?;
                Ok(core::Holder::direct_object(env, &value)?.into())
            }
        }
    }
}

/// A `HolderSet`, with the codec of the holders.
#[derive(Debug)]
pub struct HolderSetOf<C>(PhantomData<C>);

impl<C: Codec> Codec for HolderSetOf<C> {
    type Rust = HolderSet<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = env.cast_local::<core::HolderSet>(not_null(java)?)?;
        let either = java.unwrap(env)?;
        Ok(match EitherOf::<Tag, ListOf<C>>::read(env, either)? {
            game::Either::Left(tag) => HolderSet::Tag(tag),
            game::Either::Right(holders) => HolderSet::Direct(holders),
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        match value {
            HolderSet::Tag(tag) => {
                let java = Tag::write(env, tag)?;
                let java = env.cast_local::<tags::TagKey>(java)?;
                let found = lookup(env, &tag.registry)?.get_tag_key(env, &java)?;
                let set = or_null(env, found)?;
                match set.is_null() {
                    true => Err(Error::msg(format!(
                        "{} has no tag {}",
                        tag.registry, tag.id
                    ))),
                    false => Ok(set),
                }
            }
            HolderSet::Direct(holders) => {
                let holders = ListOf::<C>::write(env, holders)?;
                let holders = env.cast_local::<JList>(holders)?;
                Ok(core::HolderSet::direct_list(env, &holders)?)
            }
        }
    }
}

/// Something that is in a registry of the game itself.
pub trait Registered: RegistryEntry {
    fn registry<'local>(env: &mut Env<'local>) -> Result<JObject<'local>>;
}

fn registry<'local, T: Registered>(env: &mut Env<'local>) -> Result<Registry<'local>> {
    let registry = T::registry(env)?;
    Ok(env.cast_local::<Registry>(registry)?)
}

fn read_entry<T: Registered>(env: &mut Env, java: &JObject) -> Result<T> {
    let id = registry::<T>(env)?.get_key(env, java)?;
    if id.is_null() {
        return Err(Error::msg("it is in no registry"));
    }
    read_id(env, &id).map(T::from)
}

fn write_entry<'local, T: Registered>(env: &mut Env<'local>, value: &T) -> Result<JObject<'local>> {
    find(env, value, |env, registry, id| {
        Ok(registry.get_optional_identifier(env, id)?)
    })
}

/// Asks the registry for an `Optional`.
fn find<'local, T: Registered>(
    env: &mut Env<'local>,
    value: &T,
    find: impl FnOnce(
        &mut Env<'local>,
        &Registry<'local>,
        &resources::Identifier<'local>,
    ) -> Result<JObject<'local>>,
) -> Result<JObject<'local>> {
    let (registry, id) = (registry::<T>(env)?, write_id(env, value.id())?);
    let found = find(env, &registry, &id)?;
    let found = or_null(env, found)?;
    match found.is_null() {
        true => Err(Error::msg(format!("the game has no {}", value.id()))),
        false => Ok(found),
    }
}

/// The thing itself, like a `Block`.
#[derive(Debug)]
pub struct Entry<T>(PhantomData<T>);

impl<T: Registered> Codec for Entry<T> {
    type Rust = T;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<T> {
        read_entry(env, &not_null(java)?)
    }

    fn write<'local>(env: &mut Env<'local>, value: &T) -> Result<JObject<'local>> {
        write_entry(env, value)
    }
}

/// A `Holder` of it.
#[derive(Debug)]
pub struct EntryHolder<T>(PhantomData<T>);

impl<T: Registered> Codec for EntryHolder<T> {
    type Rust = T;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<T> {
        let holder = env.cast_local::<core::Holder>(not_null(java)?)?;
        let value = holder.value(env)?;
        read_entry(env, &value)
    }

    fn write<'local>(env: &mut Env<'local>, value: &T) -> Result<JObject<'local>> {
        find(env, value, |env, registry, id| {
            Ok(registry.get_identifier(env, id)?)
        })
    }
}

/// A `Stat`.
#[derive(Debug)]
pub struct Statistic;

impl Codec for Statistic {
    type Rust = Stat;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Stat> {
        let java = env.cast_local::<stats::Stat>(not_null(java)?)?;
        let (kind, value) = (java.get_type(env)?, java.get_value(env)?);
        let id = kind.get_registry(env)?.get_key(env, &value)?;
        Ok(Stat {
            value: Id::read(env, id.into())?,
            kind: read_entry(env, &kind)?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &Stat) -> Result<JObject<'local>> {
        let kind = write_entry::<StatType>(env, &value.kind)?;
        let kind = env.cast_local::<stats::StatType>(kind)?;
        let id = write_id(env, &value.value)?;
        let found = kind.get_registry(env)?.get_optional_identifier(env, &id)?;
        let found = not_null(or_null(env, found)?)?;
        Ok(kind.get_object(env, &found)?.into())
    }
}

/// The states that packets have had so far, by their number.
static STATES: LazyLock<Mutex<HashMap<i32, BlockState>>> = LazyLock::new(Mutex::default);

/// A `BlockState`.
#[derive(Debug)]
pub struct State;

impl Codec for State {
    type Rust = BlockState;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<BlockState> {
        let java = env.cast_local::<block::state::BlockState>(not_null(java)?)?;
        let number = block::Block::get_id(env, &java)?;
        let states = || STATES.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(state) = states().get(&number) {
            return Ok(state.clone());
        }
        let text = BlockStateParser::serialize(env, &java)?.try_to_string(env)?;
        let state = parse_state(&text);
        states().insert(number, state.clone());
        Ok(state)
    }

    fn write<'local>(env: &mut Env<'local>, value: &BlockState) -> Result<JObject<'local>> {
        let properties: Vec<_> = value
            .properties
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let text = format!("{}[{}]", value.block.id(), properties.join(","));
        let text = env.new_string(text)?;
        let blocks = registry::<Block>(env)?;
        let result = BlockStateParser::parse_for_block_holder_lookup_string_bool(
            env, &blocks, &text, false,
        )?;
        Ok(result.block_state(env)?.into())
    }
}

/// `minecraft:lever[face=wall,facing=north]`
fn parse_state(text: &str) -> BlockState {
    let (block, properties) = text.split_once('[').unwrap_or((text, ""));
    let properties = properties.trim_end_matches(']').split(',');
    let properties = properties.filter_map(|property| property.split_once('='));
    BlockState {
        block: Block::new(Identifier::new(block)),
        properties: properties
            .map(|(name, value)| (SmolStr::new(name), SmolStr::new(value)))
            .collect::<BTreeMap<_, _>>(),
    }
}

/// An `ItemStack`.
#[derive(Debug)]
pub struct Stack;

impl Codec for Stack {
    type Rust = ItemStack;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<ItemStack> {
        let java = env.cast_local::<world::item::ItemStack>(not_null(java)?)?;
        if java.is_empty(env)? {
            return Ok(ItemStack::EMPTY);
        }
        let (item, components) = (java.type_holder(env)?, java.get_components_patch(env)?);
        Ok(ItemStack {
            item: EntryHolder::<Item>::read(env, item.into())?,
            count: java.get_count(env)?,
            components: ComponentPatch::read(env, components.into())?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &ItemStack) -> Result<JObject<'local>> {
        if value.is_empty() {
            return Ok(world::item::ItemStack::empty(env)?.into());
        }
        let item = EntryHolder::<Item>::write(env, &value.item)?;
        let item = env.cast_local::<core::Holder>(item)?;
        let components = ComponentPatch::write(env, &value.components)?;
        let components = env.cast_local::<components::DataComponentPatch>(components)?;
        let count = value.count;
        Ok(world::item::ItemStack::new_holder_int_data_component_patch(
            env,
            &item,
            count,
            &components,
        )?
        .into())
    }
}

/// A `DataComponentPatch`.
#[derive(Debug)]
pub struct ComponentPatch;

impl Codec for ComponentPatch {
    type Rust = DataComponentPatch;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<DataComponentPatch> {
        let java = env.cast_local::<components::DataComponentPatch>(not_null(java)?)?;
        if java.is_empty(env)? {
            return Ok(DataComponentPatch::default());
        }
        let parts = java.split(env)?;
        let (added, removed) = (parts.added(env)?, parts.removed(env)?);
        Ok(DataComponentPatch {
            set: ListOf::<TypedComponent>::read(env, added.into())?,
            removed: ListOf::<Entry<DataComponentType>>::read(env, removed.into())?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &DataComponentPatch) -> Result<JObject<'local>> {
        let builder = components::DataComponentPatch::builder(env)?;
        for component in &value.set {
            let component = TypedComponent::write(env, component)?;
            let component = env.cast_local::<components::TypedDataComponent>(component)?;
            builder.set_typed_data_component(env, &component)?;
        }
        for kind in &value.removed {
            let kind = write_entry(env, kind)?;
            let kind = env.cast_local::<components::DataComponentType>(kind)?;
            builder.remove(env, &kind)?;
        }
        Ok(builder.build(env)?.into())
    }
}

/// A `TypedDataComponent`.
#[derive(Debug)]
pub struct TypedComponent;

impl Codec for TypedComponent {
    type Rust = DataComponent;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<DataComponent> {
        let java = env.cast_local::<components::TypedDataComponent>(not_null(java)?)?;
        let (kind, value) = (java.type_(env)?, java.value(env)?);
        let kind = read_entry(env, &kind)?;
        generated::read_component(env, kind, value)
    }

    fn write<'local>(env: &mut Env<'local>, value: &DataComponent) -> Result<JObject<'local>> {
        let kind = write_entry(env, &value.kind())?;
        let kind = env.cast_local::<components::DataComponentType>(kind)?;
        let value = generated::write_component(env, value)?;
        Ok(components::TypedDataComponent::new(env, &kind, &value)?.into())
    }
}

/// A `SynchedEntityData.DataValue`.
#[derive(Debug)]
pub struct EntityDataItem;

impl Codec for EntityDataItem {
    type Rust = EntityDataValue;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<EntityDataValue> {
        /// The positions of the serializers in the generated list, by the number that the
        /// game gives them.
        static POSITIONS: OnceLock<HashMap<i32, usize>> = OnceLock::new();

        let positions = match POSITIONS.get() {
            Some(positions) => positions,
            None => {
                let mut positions = HashMap::new();
                for (i, serializer) in generated::SERIALIZERS.iter().enumerate() {
                    let serializer = serializer(env)?;
                    let serializer = env.cast_local::<EntityDataSerializer>(serializer)?;
                    let number = EntityDataSerializers::get_serialized_id(env, &serializer)?;
                    positions.insert(number, i);
                }
                POSITIONS.get_or_init(|| positions)
            }
        };
        let java = env.cast_local::<SynchedEntityData_DataValue>(not_null(java)?)?;
        let (serializer, value) = (java.serializer(env)?, java.value(env)?);
        let number = EntityDataSerializers::get_serialized_id(env, &serializer)?;
        let position = positions.get(&number);
        let position = position.ok_or_else(|| Error::msg("unknown data of an entity"))?;
        Ok(EntityDataValue {
            id: java.id(env)?,
            value: generated::read_entity_data(env, *position, value)?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &EntityDataValue) -> Result<JObject<'local>> {
        let (position, data) = generated::write_entity_data(env, &value.value)?;
        let serializer = generated::SERIALIZERS[position](env)?;
        let serializer = env.cast_local::<EntityDataSerializer>(serializer)?;
        let java = SynchedEntityData_DataValue::new(env, value.id, &serializer, &data)?;
        Ok(java.into())
    }
}

/// A `CompoundTag`.
#[derive(Debug)]
pub struct CompoundTag;

impl Codec for CompoundTag {
    type Rust = Nbt;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Nbt> {
        let java = env.cast_local::<nbt::CompoundTag>(not_null(java)?)?;
        let bytes = JavaByteArrayOutputStream::new(env)?;
        let output = JavaDataOutputStream::new(env, &bytes)?;
        NbtIo::write_compound_tag_data_output(env, &java, &output)?;
        let bytes = bytes.to_byte_array(env)?;
        let bytes = env.convert_byte_array(&bytes)?;
        fastnbt::from_bytes(&bytes).map_err(|e| Error::msg(format!("cannot read NBT: {e}")))
    }

    fn write<'local>(env: &mut Env<'local>, value: &Nbt) -> Result<JObject<'local>> {
        let bytes = fastnbt::to_bytes(value);
        let bytes = bytes.map_err(|e| Error::msg(format!("cannot write NBT: {e}")))?;
        let bytes = env.byte_array_from_slice(&bytes)?;
        let bytes = JavaByteArrayInputStream::new(env, &bytes)?;
        let input = JavaDataInputStream::new(env, &bytes)?;
        Ok(NbtIo::read_data_input(env, &input)?.into())
    }
}

/// A `Tag`, which is read inside of a compound.
#[derive(Debug)]
pub struct AnyTag;

impl Codec for AnyTag {
    type Rust = Nbt;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Nbt> {
        let java = env.cast_local::<nbt::Tag>(not_null(java)?)?;
        let (compound, name) = (nbt::CompoundTag::new(env)?, env.new_string("")?);
        compound.put(env, &name, &java)?;
        match CompoundTag::read(env, compound.into())? {
            Nbt::Compound(mut tags) => tags.remove(""),
            _ => None,
        }
        .ok_or_else(|| Error::msg("not a tag"))
    }

    fn write<'local>(env: &mut Env<'local>, value: &Nbt) -> Result<JObject<'local>> {
        let compound = Nbt::Compound([(String::new(), value.clone())].into());
        let compound = CompoundTag::write(env, &compound)?;
        let compound = env.cast_local::<nbt::CompoundTag>(compound)?;
        let name = env.new_string("")?;
        Ok(compound.get2(env, &name)?.into())
    }
}

/// A `Component` of text.
#[derive(Debug)]
pub struct ChatComponent;

impl Codec for ChatComponent {
    type Rust = Component;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Component> {
        let java = env.cast_local::<chat::Component>(not_null(java)?)?;
        let (contents, style) = (java.get_contents(env)?, java.get_style(env)?);
        let siblings = java.get_siblings(env)?;
        let style = match style.is_empty(env)? {
            true => None,
            false => Some(Box::new(game::Style::read(env, style.into())?)),
        };
        Ok(Component {
            contents: Box::new(game::ComponentContents::read(env, contents.into())?),
            style,
            siblings: ListOf::<Self>::read(env, siblings.into())?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &Component) -> Result<JObject<'local>> {
        let contents = game::ComponentContents::write(env, &value.contents)?;
        let contents = env.cast_local::<chat::ComponentContents>(contents)?;
        let siblings = ListOf::<Self>::write(env, &value.siblings)?;
        let siblings = env.cast_local::<JList>(siblings)?;
        let style = match &value.style {
            Some(style) => {
                let style = game::Style::write(env, style)?;
                env.cast_local::<chat::Style>(style)?
            }
            None => chat::Style::empty(env)?,
        };
        Ok(chat::MutableComponent::new(env, &contents, &siblings, &style)?.into())
    }
}

/// What fills a gap of a translation.
#[derive(Debug)]
pub struct Argument;

impl Codec for Argument {
    type Rust = TranslationArgument;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<TranslationArgument> {
        if env.as_cast::<chat::Component>(&java).is_ok() {
            return ChatComponent::read(env, java).map(TranslationArgument::Component);
        }
        if env.as_cast::<JString>(&java).is_ok() {
            return Text::read(env, java).map(TranslationArgument::String);
        }
        Raw::read(env, java).map(TranslationArgument::Other)
    }

    fn write<'local>(
        env: &mut Env<'local>,
        value: &TranslationArgument,
    ) -> Result<JObject<'local>> {
        match value {
            TranslationArgument::Component(value) => ChatComponent::write(env, value),
            TranslationArgument::String(value) => Text::write(env, value),
            TranslationArgument::Other(value) => Raw::write(env, value),
        }
    }
}

/// A `MerchantOffers`.
#[derive(Debug)]
pub struct Offers;

impl Codec for Offers {
    type Rust = Vec<MerchantOffer>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        ListOf::<MerchantOffer>::read(env, java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let offers = ListOf::<MerchantOffer>::write(env, value)?;
        let offers = env.cast_local::<JCollection>(offers)?;
        Ok(MerchantOffers::new_collection(env, &offers)?.into())
    }
}

/// A `Unit`, which says nothing but that it is there.
#[derive(Debug)]
pub struct Unit;

impl Codec for Unit {
    type Rust = ();

    fn read<'local>(_: &mut Env<'local>, java: JObject<'local>) -> Result<()> {
        not_null(java).map(drop)
    }

    fn write<'local>(env: &mut Env<'local>, (): &()) -> Result<JObject<'local>> {
        Ok(util::Unit::instance(env)?.into())
    }
}

#[derive(Debug)]
pub struct InteractionHand;

impl Codec for InteractionHand {
    type Rust = Hand;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Hand> {
        let main = world::InteractionHand::main_hand(env)?;
        Ok(match env.is_same_object(&not_null(java)?, &main)? {
            true => Hand::Main,
            false => Hand::Off,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &Hand) -> Result<JObject<'local>> {
        Ok(match value {
            Hand::Main => world::InteractionHand::main_hand(env)?,
            Hand::Off => world::InteractionHand::off_hand(env)?,
        }
        .into())
    }
}

/// An `EntityReference`.
#[derive(Debug)]
pub struct EntityId;

impl Codec for EntityId {
    type Rust = Uuid;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Uuid> {
        let id = env
            .cast_local::<EntityReference>(not_null(java)?)?
            .get_uuid(env)?;
        UniqueId::read(env, id)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Uuid) -> Result<JObject<'local>> {
        let id = UniqueId::write(env, value)?;
        Ok(EntityReference::new_uuid(env, &id)?.into())
    }
}

/// A `Vec3`.
#[derive(Debug)]
pub struct Position;

impl Codec for Position {
    type Rust = DVec3;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<DVec3> {
        let java = env.cast_local::<phys::Vec3>(not_null(java)?)?;
        DVec3::from_java(env, &java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &DVec3) -> Result<JObject<'local>> {
        Ok(value.into_java(env)?.into())
    }
}

macro_rules! int_vectors {
    ($($(#[$doc:meta])* $codec:ident => $java:ident)*) => {$(
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $codec;

        impl Codec for $codec {
            type Rust = [i32; 3];

            fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<[i32; 3]> {
                let java = env.cast_local::<core::Vec3i>(not_null(java)?)?;
                Ok([java.get_x(env)?, java.get_y(env)?, java.get_z(env)?])
            }

            fn write<'local>(env: &mut Env<'local>, value: &[i32; 3]) -> Result<JObject<'local>> {
                let [x, y, z] = *value;
                Ok(core::$java::new(env, x, y, z)?.into())
            }
        }
    )*};
}

int_vectors! {
    /// A `Vec3i`.
    IntVector => Vec3i
    /// A `BlockPos`.
    BlockPosition => BlockPos
    /// A `SectionPos`.
    SectionPosition => SectionPos
}

#[derive(Debug)]
pub struct PositionAndRotation;

impl Codec for PositionAndRotation {
    type Rust = game::PositionAndRotation;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = env.cast_local::<core::PositionAndRotation>(not_null(java)?)?;
        let position = java.position(env)?;
        Ok(game::PositionAndRotation {
            position: DVec3::from_java(env, &position)?,
            rotation: Rotation::new(java.y_rot(env)?, java.x_rot(env)?),
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let position = value.position.into_java(env)?;
        let Rotation { yaw, pitch } = value.rotation;
        Ok(core::PositionAndRotation_Immutable::new(env, &position, yaw, pitch)?.into())
    }
}

/// A `BlockHitResult`.
#[derive(Debug)]
pub struct BlockHit;

impl Codec for BlockHit {
    type Rust = game::BlockHit;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<game::BlockHit> {
        let java = env.cast_local::<phys::BlockHitResult>(not_null(java)?)?;
        let (block, side) = (java.get_block_pos(env)?, java.get_direction(env)?);
        let location = AsRef::<HitResult>::as_ref(&java).get_location(env)?;
        Ok(game::BlockHit {
            block: BlockPosition::read(env, block.into())?,
            side: game::Direction::read(env, side.into())?,
            location: DVec3::from_java(env, &location)?,
            inside: java.is_inside(env)?,
            world_border: java.is_world_border_hit(env)?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &game::BlockHit) -> Result<JObject<'local>> {
        let (location, side) = (
            value.location.into_java(env)?,
            game::Direction::write(env, &value.side)?,
        );
        let side = env.cast_local::<core::Direction>(side)?;
        let block = BlockPosition::write(env, &value.block)?;
        let block = env.cast_local::<core::BlockPos>(block)?;
        let (inside, border) = (value.inside, value.world_border);
        let hit = phys::BlockHitResult::new_vec3_direction_block_pos_bool_bool(
            env, &location, &side, &block, inside, border,
        )?;
        Ok(hit.into())
    }
}

/// A packet in a bundle.
#[derive(Debug)]
pub struct AnyPacket;

impl Codec for AnyPacket {
    type Rust = packets::Packet;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<packets::Packet> {
        let java = env.cast_local::<Packet>(not_null(java)?)?;
        class::read(env, &java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &packets::Packet) -> Result<JObject<'local>> {
        class::write_object(env, value)
    }
}
