//! All types that are reachable from the packets.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::slice;

use patchit_bindgen::classfile::AccessFlags;
use patchit_bindgen::{Bindings, Class};

use crate::ids::Ids;
use crate::java::{self, Constructor, Field, JavaType};
use crate::names;
use crate::{Result, jar};

const PACKET: &str = "net/minecraft/network/protocol/Packet";
const REGISTRIES: &str = "net/minecraft/core/registries/BuiltInRegistries";
const COMPONENTS: &str = "net/minecraft/core/component/DataComponents";
const SERIALIZERS: &str = "net/minecraft/network/syncher/EntityDataSerializers";

/// Packets that are written by hand in `client`, because the game has several classes for
/// each. All their sub classes are read into the one.
const MANUAL_PACKETS: &[&str] = &[
    "net/minecraft/network/protocol/game/ClientboundMoveEntityPacket",
    "net/minecraft/network/protocol/game/ServerboundMovePlayerPacket",
];

/// Types that are written by hand: the class of the game, the type in `client`, and the codec
/// in `minecraft` that converts between them. `{0}` is the first type argument.
const MANUAL: &[(&str, &str, &str)] = &[
    ("java/lang/Boolean", "bool", "Boxed<bool>"),
    ("java/lang/Byte", "i8", "Boxed<i8>"),
    ("java/lang/Short", "i16", "Boxed<i16>"),
    ("java/lang/Integer", "i32", "Boxed<i32>"),
    ("java/lang/Long", "i64", "Boxed<i64>"),
    ("java/lang/Float", "f32", "Boxed<f32>"),
    ("java/lang/Double", "f64", "Boxed<f64>"),
    ("java/lang/String", "String", "Text"),
    ("java/lang/Object", "TranslationArgument", "Argument"),
    ("java/net/URI", "String", "Link"),
    ("java/lang/Iterable", "Vec<{0}>", "ListOf<{0}>"),
    ("java/util/Collection", "Vec<{0}>", "ListOf<{0}>"),
    ("java/util/List", "Vec<{0}>", "ListOf<{0}>"),
    ("java/util/Set", "Vec<{0}>", "SetOf<{0}>"),
    ("java/util/SequencedSet", "Vec<{0}>", "SetOf<{0}>"),
    ("java/util/EnumSet", "Vec<{0}>", "EnumSetOf<{0}>"),
    ("java/util/Map", "Vec<({0}, {1})>", "MapOf<{0}, {1}>"),
    ("java/util/Optional", "Option<{0}>", "OptionalOf<{0}>"),
    ("java/util/OptionalInt", "Option<i32>", "OptionalInt"),
    ("java/util/BitSet", "BitSet", "Bits"),
    ("java/util/UUID", "Uuid", "UniqueId"),
    ("java/time/Instant", "SystemTime", "Moment"),
    ("java/security/PublicKey", "PublicKey", "EncodedKey"),
    (
        "it/unimi/dsi/fastutil/ints/Int2ObjectMap",
        "Vec<(i32, {0})>",
        "IntMapOf<{0}>",
    ),
    ("it/unimi/dsi/fastutil/ints/IntList", "Vec<i32>", "IntList"),
    (
        "it/unimi/dsi/fastutil/objects/Object2IntMap",
        "Vec<({0}, i32)>",
        "CountsOf<{0}>",
    ),
    (
        "it/unimi/dsi/fastutil/objects/Object2IntOpenHashMap",
        "Vec<({0}, i32)>",
        "CountsOf<{0}>",
    ),
    ("org/joml/Vector3fc", "Vec3", "Vector"),
    ("org/joml/Quaternionfc", "Quat", "Quaternion"),
    (
        "com/mojang/datafixers/util/Either",
        "Either<{0}, {1}>",
        "EitherOf<{0}, {1}>",
    ),
    (
        "com/mojang/datafixers/util/Pair",
        "({0}, {1})",
        "PairOf<{0}, {1}>",
    ),
    ("com/mojang/authlib/GameProfile", "GameProfile", "Profile"),
    (
        "com/mojang/authlib/properties/PropertyMap",
        "Vec<ProfileProperty>",
        "ProfileProperties",
    ),
    ("net/minecraft/core/BlockPos", "[i32; 3]", "BlockPosition"),
    ("net/minecraft/core/Vec3i", "[i32; 3]", "IntVector"),
    (
        "net/minecraft/core/SectionPos",
        "[i32; 3]",
        "SectionPosition",
    ),
    (
        "net/minecraft/core/PositionAndRotation",
        "PositionAndRotation",
        "PositionAndRotation",
    ),
    ("net/minecraft/core/Holder", "Holder<{0}>", "HolderOf<{0}>"),
    (
        "net/minecraft/core/component/DataComponentPatch",
        "DataComponentPatch",
        "ComponentPatch",
    ),
    (
        "net/minecraft/core/component/TypedDataComponent",
        "DataComponent",
        "TypedComponent",
    ),
    (
        "net/minecraft/core/particles/SimpleParticleType",
        "ParticleType",
        "Entry<game::ParticleType>",
    ),
    ("net/minecraft/nbt/CompoundTag", "Nbt", "CompoundTag"),
    ("net/minecraft/nbt/Tag", "Nbt", "AnyTag"),
    (
        "net/minecraft/network/chat/Component",
        "Component",
        "ChatComponent",
    ),
    (
        "net/minecraft/network/protocol/Packet",
        "Packet",
        "AnyPacket",
    ),
    (
        "net/minecraft/network/syncher/SynchedEntityData$DataValue",
        "EntityDataValue",
        "EntityDataItem",
    ),
    ("net/minecraft/resources/Identifier", "Identifier", "Id"),
    ("net/minecraft/resources/ResourceKey", "ResourceKey", "Key"),
    ("net/minecraft/stats/Stat", "Stat", "Statistic"),
    ("net/minecraft/tags/TagKey", "TagKey", "Tag"),
    ("net/minecraft/util/Unit", "()", "Unit"),
    (
        "net/minecraft/world/InteractionHand",
        "Hand",
        "InteractionHand",
    ),
    (
        "net/minecraft/world/entity/EntityReference",
        "Uuid",
        "EntityId",
    ),
    ("net/minecraft/world/item/ItemStack", "ItemStack", "Stack"),
    (
        "net/minecraft/world/item/trading/MerchantOffers",
        "Vec<MerchantOffer>",
        "Offers",
    ),
    (
        "net/minecraft/world/level/block/state/BlockState",
        "BlockState",
        "State",
    ),
    (
        "net/minecraft/world/phys/BlockHitResult",
        "BlockHit",
        "BlockHit",
    ),
    ("net/minecraft/world/phys/Vec3", "DVec3", "Position"),
];

/// What a `Holder` may have in it instead of a key. Everything else the server describes in
/// registries, and packets only name it.
const DIRECT: &[&str] = &[
    "net/minecraft/network/chat/ChatType",
    "net/minecraft/server/dialog/Dialog",
    "net/minecraft/sounds/SoundEvent",
    "net/minecraft/world/entity/decoration/painting/PaintingVariant",
    "net/minecraft/world/item/Instrument",
    "net/minecraft/world/item/JukeboxSong",
    "net/minecraft/world/item/equipment/trim/TrimMaterial",
    "net/minecraft/world/item/equipment/trim/TrimPattern",
    "net/minecraft/world/level/block/entity/BannerPattern",
];

/// Classes beside the packets that have no constructor with all of their fields.
const BY_FIELDS: &[&str] = &[
    "net/minecraft/world/item/component/TypedEntityData",
    "net/minecraft/world/waypoints/TrackedWaypoint$AzimuthWaypoint",
    "net/minecraft/world/waypoints/TrackedWaypoint$ChunkWaypoint",
    "net/minecraft/world/waypoints/TrackedWaypoint$EmptyWaypoint",
    "net/minecraft/world/waypoints/TrackedWaypoint$Vec3iWaypoint",
];

/// Fields that may be null although the game does not say so.
const NULLABLE: &[(&str, &str)] = &[(
    "net/minecraft/network/protocol/game/ClientboundPlayerLookAtPacket",
    "toAnchor",
)];

/// Where the constants of registries are.
const CONSTANTS: &[(&str, &str)] = &[
    ("ATTRIBUTE", "world/entity/ai/attributes/Attributes"),
    (
        "BLOCK_ENTITY_TYPE",
        "world/level/block/entity/BlockEntityTypes",
    ),
    ("CUSTOM_STAT", "stats/Stats"),
    ("DATA_COMPONENT_TYPE", "core/component/DataComponents"),
    ("DEBUG_SUBSCRIPTION", "util/debug/DebugSubscriptions"),
    ("ENTITY_TYPE", "world/entity/EntityTypes"),
    ("GAME_RULE", "world/level/gamerules/GameRules"),
    (
        "MAP_DECORATION_TYPE",
        "world/level/saveddata/maps/MapDecorationTypes",
    ),
    ("MENU", "world/inventory/MenuType"),
    ("MOB_EFFECT", "world/effect/MobEffects"),
    ("PARTICLE_TYPE", "core/particles/ParticleTypes"),
    (
        "POSITION_SOURCE_TYPE",
        "world/level/gameevent/PositionSourceType",
    ),
    ("POTION", "world/item/alchemy/Potions"),
    (
        "RECIPE_BOOK_CATEGORY",
        "world/item/crafting/RecipeBookCategories",
    ),
    ("STAT_TYPE", "stats/Stats"),
    (
        "VILLAGER_PROFESSION",
        "world/entity/npc/villager/VillagerProfession",
    ),
    ("VILLAGER_TYPE", "world/entity/npc/villager/VillagerType"),
];

/// Constants for what a `Holder` refers to: the module, the registry, the class with the
/// constants, and what they are of.
const KEYS: &[(&str, &str, &str, &str)] = &[
    (
        "damage_types",
        "damage_type",
        "world/damagesource/DamageTypes",
        "world/damagesource/DamageType",
    ),
    (
        "enchantments",
        "enchantment",
        "world/item/enchantment/Enchantments",
        "world/item/enchantment/Enchantment",
    ),
    (
        "sounds",
        "sound_event",
        "sounds/SoundEvents",
        "sounds/SoundEvent",
    ),
];

/// How a value looks in Rust, and which codec converts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    Primitive(char),
    /// An index into [`MANUAL`], and the type arguments.
    Manual(usize, Vec<Ty>),
    /// A type of the [`Model`].
    Data(String, Vec<Ty>),
    /// Something of a registry of the game itself, by the class.
    Registered(String),
    /// The same in a `Holder`.
    RegisteredHolder(String),
    /// A `HolderSet` of one of those, or of a holder.
    HolderSet(Box<Ty>),
    /// Of primitives.
    PrimitiveArray(char),
    /// With the descriptor of its elements.
    Array(Box<Ty>, String),
    Nullable(Box<Ty>),
    Parameter(String),
    Raw,
}

impl Ty {
    /// The types right inside of this one.
    fn inner(&self) -> &[Ty] {
        match self {
            Self::Manual(_, types) | Self::Data(_, types) => types,
            Self::HolderSet(ty) | Self::Array(ty, _) | Self::Nullable(ty) => slice::from_ref(ty),
            _ => &[],
        }
    }

    /// Drops the arguments for parameters that no field has.
    fn keep_used(&mut self, used: &HashMap<String, HashSet<usize>>) {
        match self {
            Self::Data(class, types) => {
                let mut position = 0..;
                types.retain(|_| used[class].contains(&position.next().unwrap_or(0)));
                types.iter_mut().for_each(|ty| ty.keep_used(used));
            }
            Self::Manual(_, types) => types.iter_mut().for_each(|ty| ty.keep_used(used)),
            Self::HolderSet(ty) | Self::Array(ty, _) | Self::Nullable(ty) => ty.keep_used(used),
            _ => {}
        }
    }
}

#[derive(Debug, Clone)]
pub struct StructField {
    pub java: Field,
    pub ty: Ty,
}

/// How the game's object is made.
#[derive(Debug, Clone)]
pub enum Construction {
    /// With this constructor, whose parameters are the fields.
    Constructor(String),
    /// Without any, by setting all fields.
    Fields,
    /// There is only one, in this static field. The game compares it by identity.
    Singleton(String),
}

#[derive(Debug, Clone)]
pub enum Shape {
    Struct {
        parameters: Vec<String>,
        fields: Vec<StructField>,
        construction: Construction,
    },
    /// The names of the constants, in their order.
    Enum(Vec<String>),
    /// An abstract class.
    Variants(Variants),
}

/// What an abstract class may be.
#[derive(Debug, Clone)]
pub struct Variants {
    /// The sub classes, the most specific ones first.
    pub classes: Vec<(String, Ty)>,
    /// Objects of which there is only one, by the class and the name of the static field that
    /// has them.
    pub singletons: Vec<(String, String)>,
    /// Whether there are more.
    pub has_others: bool,
}

/// Something of a registry.
#[derive(Debug, Clone)]
pub struct RegistryType {
    /// The field of `BuiltInRegistries`.
    pub field: String,
    pub ids: BTreeSet<String>,
}

/// Things that the game refers to by their keys.
#[derive(Debug, Clone)]
pub struct Keys {
    pub module: &'static str,
    pub registry: &'static str,
    pub ids: BTreeSet<String>,
}

/// A static constant that stands for a type.
#[derive(Debug, Clone)]
pub struct TypedConstant {
    pub field: String,
    pub id: String,
    pub ty: Ty,
}

/// What there is to generate. Classes are named like in the class files.
#[derive(Debug)]
pub struct Model {
    /// The packets, without the [`MANUAL_PACKETS`].
    pub packets: BTreeSet<String>,
    /// The packets and all types that have fields or variants.
    pub types: BTreeMap<String, Shape>,
    pub registries: BTreeMap<String, RegistryType>,
    pub keys: Vec<Keys>,
    /// The types of the components of items.
    pub components: Vec<TypedConstant>,
    /// The types of the data of entities.
    pub entity_data: Vec<TypedConstant>,
    /// Types that contain themselves, by a number for each circle.
    circles: HashMap<String, usize>,
}

impl Model {
    pub fn new(bindings: &Bindings) -> Result<Self> {
        let mut reader = Reader::new(bindings)?;
        let mut packets = BTreeSet::new();
        for class in bindings.classes("net.minecraft.**") {
            if class.access().contains(AccessFlags::ABSTRACT)
                || !class.is_subtype_of(PACKET)
                || MANUAL_PACKETS.iter().any(|p| class.is_subtype_of(p))
            {
                continue;
            }
            packets.insert(class.name().to_owned());
            reader.data(class.name())?;
        }
        // What the packets written by hand need.
        for class in ["net/minecraft/network/protocol/game/VecDelta"]
            .into_iter()
            .chain(["net/minecraft/network/chat/ComponentContents"])
            .chain(["net/minecraft/network/chat/Style"])
            .chain(["net/minecraft/world/item/trading/MerchantOffer"])
        {
            reader.data(class)?;
        }
        for class in [
            "stats/StatType",
            "world/item/Item",
            "world/level/block/Block",
        ] {
            reader.registered(&format!("net/minecraft/{class}"))?;
        }
        reader.registered("net/minecraft/core/component/DataComponentType")?;
        let mut components =
            reader.constants(COMPONENTS, "net/minecraft/core/component/DataComponentType")?;
        let mut entity_data = reader.constants(
            SERIALIZERS,
            "net/minecraft/network/syncher/EntityDataSerializer",
        )?;
        let mut keys = Vec::new();
        for &(module, registry, constants, name) in KEYS {
            let ids = reader.ids(constants, &format!("net/minecraft/{name}"))?;
            keys.push(Keys {
                module,
                registry,
                ids,
            });
        }
        let types = reader.types.into_iter();
        let mut types: BTreeMap<_, _> = types
            .filter_map(|(name, shape)| Some((name, shape?)))
            .collect();
        let used = used_parameters(&types);
        for shape in types.values_mut() {
            match shape {
                Shape::Struct { fields, .. } => {
                    fields
                        .iter_mut()
                        .for_each(|field| field.ty.keep_used(&used));
                }
                Shape::Variants(Variants { classes, .. }) => {
                    classes.iter_mut().for_each(|(_, ty)| ty.keep_used(&used));
                }
                Shape::Enum(_) => {}
            }
        }
        for constant in components.iter_mut().chain(&mut entity_data) {
            constant.ty.keep_used(&used);
        }
        for (name, shape) in &mut types {
            if let Shape::Struct { parameters, .. } = shape {
                let mut position = 0..;
                parameters.retain(|_| used[name].contains(&position.next().unwrap_or(0)));
            }
        }
        let circles = circles(&types);
        let model = Self {
            packets,
            types,
            registries: reader.registries,
            keys,
            components,
            entity_data,
            circles,
        };
        model.check_names()?;
        Ok(model)
    }

    fn check_names(&self) -> Result<()> {
        let mut names = HashMap::new();
        for class in self.types.keys().chain(self.registries.keys()) {
            if let Some(other) = names.insert(names::type_name(class), class) {
                return Err(format!("{class} and {other} would have the same name").into());
            }
        }
        Ok(())
    }

    /// The classes that the conversion needs bindings for, as patterns.
    pub fn classes(&self) -> BTreeSet<String> {
        let mut classes = BTreeSet::new();
        for (name, shape) in &self.types {
            classes.insert(name.clone());
            match shape {
                Shape::Struct { fields, .. } => {
                    classes.extend(fields.iter().map(|field| field.java.owner.clone()));
                }
                Shape::Variants(Variants {
                    classes: known,
                    singletons,
                    ..
                }) => {
                    classes.extend(known.iter().map(|(class, _)| class.clone()));
                    classes.extend(singletons.iter().map(|(owner, _)| owner.clone()));
                }
                Shape::Enum(_) => {}
            }
        }
        classes.extend([REGISTRIES, COMPONENTS, SERIALIZERS].map(str::to_owned));
        classes.into_iter().map(|c| c.replace('/', ".")).collect()
    }

    /// The type in `client`, used inside of `owner`.
    pub fn rust(&self, ty: &Ty, owner: &str) -> String {
        let all =
            |types: &[Ty]| -> Vec<String> { types.iter().map(|ty| self.rust(ty, owner)).collect() };
        match ty {
            Ty::Primitive(letter) => primitive(*letter).to_owned(),
            Ty::Manual(i, arguments) => fill(MANUAL[*i].1, &all(arguments)),
            Ty::Data(class, arguments) => {
                let name = generic(&names::type_name(class), &all(arguments));
                match self.is_circular(owner, class) {
                    true => format!("Box<{name}>"),
                    false => name,
                }
            }
            Ty::Registered(class) | Ty::RegisteredHolder(class) => names::type_name(class),
            Ty::HolderSet(element) => format!("HolderSet<{}>", self.rust(element, owner)),
            Ty::PrimitiveArray('B') => "Vec<u8>".to_owned(),
            Ty::PrimitiveArray(letter) => format!("Vec<{}>", primitive(*letter)),
            Ty::Array(element, _) => format!("Vec<{}>", self.rust(element, owner)),
            Ty::Nullable(ty) => format!("Option<{}>", self.rust(ty, owner)),
            Ty::Parameter(name) => name.clone(),
            Ty::Raw => "RawObject".to_owned(),
        }
    }

    /// The names of the packets that are written by hand.
    pub fn manual_packets() -> impl Iterator<Item = &'static str> {
        MANUAL_PACKETS.iter().copied()
    }

    /// Whether a value of `owner` would contain another one, by way of `class`.
    pub fn is_circular(&self, owner: &str, class: &str) -> bool {
        let circle = |class: &str| self.circles.get(class);
        circle(owner).is_some() && circle(owner) == circle(class)
    }
}

pub fn manual_codec(index: usize, arguments: &[String]) -> String {
    fill(MANUAL[index].2, arguments)
}

/// `Vec<{0}>` with the arguments. Those that a raw type leaves out are raw too.
fn fill(template: &str, arguments: &[String]) -> String {
    let mut filled = template.to_owned();
    for i in 0..2 {
        let argument = arguments.get(i).map_or("RawObject", String::as_str);
        filled = filled.replace(&format!("{{{i}}}"), argument);
    }
    filled
}

pub fn generic(name: &str, arguments: &[String]) -> String {
    match arguments {
        [] => name.to_owned(),
        _ => format!("{name}<{}>", arguments.join(", ")),
    }
}

pub fn primitive(letter: char) -> &'static str {
    match letter {
        'Z' => "bool",
        'B' => "i8",
        'C' => "u16",
        'S' => "i16",
        'I' => "i32",
        'J' => "i64",
        'F' => "f32",
        'D' => "f64",
        _ => panic!("no primitive {letter}"),
    }
}

struct Reader<'a> {
    bindings: &'a Bindings,
    ids: Ids<'a>,
    /// Fields of `BuiltInRegistries` by the class of what is in them.
    registry_fields: HashMap<String, String>,
    registries: BTreeMap<String, RegistryType>,
    /// `None` for those that are raw.
    types: BTreeMap<String, Option<Shape>>,
}

impl<'a> Reader<'a> {
    fn new(bindings: &'a Bindings) -> Result<Self> {
        let mut registry_fields = HashMap::new();
        for (field, ty) in java::static_fields(class(bindings, REGISTRIES)?)? {
            if let JavaType::Class(_, arguments) = ty
                && let [JavaType::Class(element, _)] = &arguments[..]
                && element.starts_with("net/minecraft/")
                && !MANUAL.iter().any(|(class, ..)| class == element)
                // The server may describe a sound that is in no registry.
                && field != "SOUND_EVENT"
                && field != "REGISTRY"
                && field != "WRITABLE_REGISTRY"
            {
                registry_fields.entry(element.clone()).or_insert(field);
            }
        }
        Ok(Self {
            bindings,
            ids: Ids::new(bindings),
            registry_fields,
            registries: BTreeMap::new(),
            types: BTreeMap::new(),
        })
    }

    fn ty(&mut self, ty: &JavaType) -> Result<Ty> {
        let (name, arguments) = match ty {
            JavaType::Primitive(letter) => return Ok(Ty::Primitive(*letter)),
            JavaType::Variable(name) => return Ok(Ty::Parameter(name.clone())),
            JavaType::Any => return Ok(Ty::Raw),
            JavaType::Array(element) => {
                return Ok(match &**element {
                    JavaType::Primitive(letter) => Ty::PrimitiveArray(*letter),
                    element => Ty::Array(Box::new(self.ty(element)?), descriptor(element)),
                });
            }
            JavaType::Class(name, arguments) => (name.as_str(), arguments),
        };
        if name == "net/minecraft/core/HolderSet" {
            let holder = JavaType::Class("net/minecraft/core/Holder".to_owned(), arguments.clone());
            return Ok(Ty::HolderSet(Box::new(self.ty(&holder)?)));
        }
        if name == "net/minecraft/core/Holder"
            && let [JavaType::Class(element, _)] = &arguments[..]
            && self.registered(element)?
        {
            return Ok(Ty::RegisteredHolder(element.clone()));
        }
        if name == "net/minecraft/core/Holder"
            && let [JavaType::Class(element, _)] = &arguments[..]
            && !DIRECT.contains(&element.as_str())
        {
            return self.ty(&JavaType::Class(name.to_owned(), Vec::new()));
        }
        if let Some(i) = MANUAL.iter().position(|(class, ..)| *class == name) {
            let uses = |argument: &str| MANUAL[i].1.contains(argument);
            let mut types = Vec::new();
            for (argument, place) in arguments.iter().zip(["{0}", "{1}"]) {
                if uses(place) {
                    types.push(self.ty(argument)?);
                }
            }
            return Ok(Ty::Manual(i, types));
        }
        if self.registered(name)? {
            return Ok(Ty::Registered(name.to_owned()));
        }
        if !self.data(name)? {
            return Ok(Ty::Raw);
        }
        let count = match self.types.get(name) {
            Some(Some(Shape::Struct { parameters, .. })) => parameters.len(),
            Some(Some(_)) => 0,
            // It contains itself, and is being read.
            _ => java::type_parameters(class(self.bindings, name)?)?.len(),
        };
        let mut types = Vec::new();
        for i in 0..count {
            types.push(self.ty(arguments.get(i).unwrap_or(&JavaType::Any))?);
        }
        Ok(Ty::Data(name.to_owned(), types))
    }

    /// Whether there is a registry of these, which is added to the model.
    fn registered(&mut self, name: &str) -> Result<bool> {
        let Some(field) = self.registry_fields.get(name).cloned() else {
            return Ok(false);
        };
        if self.registries.contains_key(name) {
            return Ok(true);
        }
        let mut ids = BTreeSet::new();
        // Many of them are in collections, but all have a file in the jar.
        for (registry, directory) in [("BLOCK", "blockstates"), ("ITEM", "items")] {
            if field == registry {
                ids = jar::assets(directory)?;
                // Entities that look like blocks.
                ids.retain(|id| registry != "BLOCK" || !id.ends_with("item_frame"));
            }
        }
        if let Some((_, constants)) = CONSTANTS.iter().find(|(registry, _)| *registry == field) {
            ids.extend(self.ids(constants, name)?);
        }
        self.registries
            .insert(name.to_owned(), RegistryType { field, ids });
        Ok(true)
    }

    /// The IDs of the static fields of a class that are of a type, or of holders or keys of it.
    fn ids(&mut self, constants: &str, name: &str) -> Result<BTreeSet<String>> {
        let constants = format!("net/minecraft/{constants}");
        let mut ids = BTreeSet::new();
        for (constant, ty) in java::static_fields(class(self.bindings, &constants)?)? {
            if holds(&ty, name) {
                ids.extend(self.ids.get(&constants, &constant)?);
            }
        }
        Ok(ids)
    }

    /// Whether the class has a shape, which is added to the model.
    fn data(&mut self, name: &str) -> Result<bool> {
        if let Some(shape) = self.types.get(name) {
            // While it is read it may only turn out to be raw if it is abstract.
            return Ok(shape.is_some());
        }
        if !name.starts_with("net/minecraft/") {
            return Ok(false);
        }
        let Some(class) = self.bindings.class(name) else {
            return Ok(false);
        };
        // Stands for itself while its fields are read.
        self.types
            .insert(name.to_owned(), Some(Shape::Enum(Vec::new())));
        let shape = self.shape(class)?;
        let is_known = shape.is_some();
        self.types.insert(name.to_owned(), shape);
        Ok(is_known)
    }

    fn shape(&mut self, class: Class<'a>) -> Result<Option<Shape>> {
        let access = class.access();
        if access.contains(AccessFlags::ENUM) {
            let constants = class
                .fields()
                .filter(|f| f.access().contains(AccessFlags::ENUM));
            let constants = constants.map(|f| f.name().into_owned()).collect();
            return Ok(Some(Shape::Enum(constants)));
        }
        if access.contains(AccessFlags::ABSTRACT) {
            return self.variants(class);
        }
        // Compared by identity, like an enum.
        let singletons = self.singletons(class)?;
        if singletons.len() > 1 && !class.methods().any(|m| m.name() == "equals") {
            return Ok(Some(Shape::Variants(Variants {
                classes: Vec::new(),
                singletons,
                has_others: false,
            })));
        }
        let Some(construction) = self.construction(class)? else {
            return Ok(None);
        };
        let mut fields = java::fields(class)?;
        if let Construction::Constructor(descriptor) = &construction {
            let constructors = java::constructors(class)?;
            let constructor = constructors.iter().find(|c| c.descriptor == *descriptor);
            let names = constructor.map_or(&[][..], |c| &c.parameters);
            let position = |field: &Field| names.iter().position(|name| *name == field.name);
            fields.retain(|field| position(field).is_some());
            fields.sort_by_key(position);
        }
        let mut read = Vec::new();
        for java in fields {
            let mut ty = self.ty(&java.ty)?;
            let field = (java.owner.as_str(), java.name.as_str());
            if java.is_nullable || NULLABLE.contains(&field) {
                ty = Ty::Nullable(Box::new(ty));
            }
            read.push(StructField { java, ty });
        }
        Ok(Some(Shape::Struct {
            parameters: java::type_parameters(class)?,
            fields: read,
            construction,
        }))
    }

    /// How to make a class that is not abstract. `None` if there is no way known.
    fn construction(&self, class: Class<'a>) -> Result<Option<Construction>> {
        let fields = java::fields(class)?;
        let is_packet = class.is_subtype_of(PACKET)
            || class.name().starts_with("net/minecraft/network/protocol/");
        if fields.is_empty() {
            let is_one =
                |ty: &JavaType| matches!(ty, JavaType::Class(name, _) if name == class.name());
            let mut constants = java::static_fields(class)?.into_iter();
            if let Some((field, _)) = constants.find(|(_, ty)| is_one(ty)) {
                return Ok(Some(Construction::Singleton(field)));
            }
        }
        let is_record = class.super_name().as_deref() == Some("java/lang/Record");
        if BY_FIELDS.contains(&class.name()) || is_packet && !is_record {
            return Ok(Some(Construction::Fields));
        }
        let is_field = |constructor: &Constructor| {
            let descriptors = fields.iter().map(|f| f.descriptor.as_str());
            let descriptors: String = match is_record {
                true => descriptors.collect(),
                false => constructor
                    .parameters
                    .iter()
                    .filter_map(|name| fields.iter().rfind(|f| f.name == *name))
                    .map(|f| f.descriptor.as_str())
                    .collect(),
            };
            constructor.descriptor == format!("({descriptors})V")
        };
        let mut constructors = java::constructors(class)?;
        let is_empty = |c: &Constructor| c.descriptor == "()V";
        if fields.is_empty() && (is_record || constructors.iter().any(is_empty)) {
            return Ok(Some(Construction::Constructor("()V".to_owned())));
        }
        constructors.retain(|c| is_field(c) && !c.parameters.is_empty());
        let constructor = constructors.into_iter().max_by_key(|c| c.parameters.len());
        Ok(constructor.map(|c| Construction::Constructor(c.descriptor)))
    }

    fn variants(&mut self, class: Class<'a>) -> Result<Option<Shape>> {
        const MANY: usize = 40;
        let mut variants: Vec<_> = self
            .bindings
            .classes("net.minecraft.**")
            .filter(|c| {
                !c.access().contains(AccessFlags::ABSTRACT) && c.is_subtype_of(class.name())
            })
            .collect();
        if variants.len() > MANY {
            return Ok(None);
        }
        let all = variants.clone();
        variants.sort_by_key(|c| {
            all.iter()
                .filter(|other| other.is_subtype_of(c.name()))
                .count()
        });
        let mut classes = Vec::new();
        let mut others = Vec::new();
        for variant in &variants {
            let name = variant.name();
            let is_anonymous = names::inner_name(name).starts_with(|c: char| c.is_ascii_digit());
            let ty = match is_anonymous {
                true => Ty::Raw,
                false => self.ty(&JavaType::Class(name.to_owned(), Vec::new()))?,
            };
            match ty {
                Ty::Data(..) | Ty::Manual(..) => classes.push((name.to_owned(), ty)),
                _ => others.push(*variant),
            }
        }
        if classes.is_empty() {
            return Ok(None);
        }
        let has_others = !others.is_empty();
        if has_others {
            others.push(class);
            others.extend(self.bindings.classes("net.minecraft.**").filter(|c| {
                c.access().contains(AccessFlags::ABSTRACT) && c.is_subtype_of(class.name())
            }));
        }
        let mut singletons = Vec::new();
        for class in others {
            singletons.extend(self.singletons(class)?);
        }
        Ok(Some(Shape::Variants(Variants {
            classes,
            singletons,
            has_others,
        })))
    }

    /// The static fields that have an object of the class: there, or in the class around it.
    fn singletons(&self, class: Class<'a>) -> Result<Vec<(String, String)>> {
        let around = class.name().rsplit_once('$').map(|(around, _)| around);
        let mut singletons = Vec::new();
        for owner in [Some(class.name()), around].into_iter().flatten() {
            for (field, ty) in java::static_fields(self::class(self.bindings, owner)?)? {
                if matches!(ty, JavaType::Class(name, _) if name == class.name()) {
                    singletons.push((owner.to_owned(), field));
                }
            }
        }
        Ok(singletons)
    }

    /// The static fields of a class that are of the type `of`, with its type argument.
    fn constants(&mut self, name: &str, of: &str) -> Result<Vec<TypedConstant>> {
        let mut constants = Vec::new();
        for (field, ty) in java::static_fields(class(self.bindings, name)?)? {
            if let JavaType::Class(class, arguments) = &ty
                && class == of
                && let [argument] = &arguments[..]
            {
                constants.push(TypedConstant {
                    id: self.ids.get(name, &field)?.unwrap_or_default(),
                    ty: self.ty(argument)?,
                    field,
                });
            }
        }
        Ok(constants)
    }
}

fn class<'a>(bindings: &'a Bindings, name: &str) -> Result<Class<'a>> {
    let class = bindings.class(name);
    Ok(class.ok_or_else(|| format!("the jar has no {name}; is it Minecraft {}?", jar::VERSION))?)
}

/// Whether it is the class, or a holder or a key of it.
fn holds(ty: &JavaType, class: &str) -> bool {
    match ty {
        JavaType::Class(name, arguments) => match name.as_str() {
            "net/minecraft/core/Holder"
            | "net/minecraft/core/Holder$Reference"
            | "net/minecraft/resources/ResourceKey" => arguments.iter().any(|ty| holds(ty, class)),
            name => {
                name == class
                    || class.ends_with("/ParticleType") && name.ends_with("/SimpleParticleType")
            }
        },
        _ => false,
    }
}

fn descriptor(ty: &JavaType) -> String {
    match ty {
        JavaType::Primitive(letter) => letter.to_string(),
        JavaType::Class(name, _) => format!("L{name};"),
        JavaType::Array(element) => format!("[{}", descriptor(element)),
        JavaType::Variable(_) | JavaType::Any => "Ljava/lang/Object;".to_owned(),
    }
}

/// The positions of the type parameters that the fields of a class have.
fn used_parameters(types: &BTreeMap<String, Shape>) -> HashMap<String, HashSet<usize>> {
    fn uses(ty: &Ty, parameter: &str, used: &HashMap<String, HashSet<usize>>) -> bool {
        match ty {
            Ty::Parameter(name) => name == parameter,
            Ty::Data(class, arguments) => arguments
                .iter()
                .enumerate()
                .any(|(i, ty)| used[class].contains(&i) && uses(ty, parameter, used)),
            _ => ty.inner().iter().any(|ty| uses(ty, parameter, used)),
        }
    }
    let mut used: HashMap<_, _> = types
        .keys()
        .map(|name| (name.clone(), HashSet::new()))
        .collect();
    loop {
        let mut has_grown = false;
        for (name, shape) in types {
            let Shape::Struct {
                parameters, fields, ..
            } = shape
            else {
                continue;
            };
            for (i, parameter) in parameters.iter().enumerate() {
                if fields.iter().any(|field| uses(&field.ty, parameter, &used)) {
                    has_grown |= used.entry(name.clone()).or_default().insert(i);
                }
            }
        }
        if !has_grown {
            return used;
        }
    }
}

/// Finds types that contain themselves other than in a `Vec`, which need a `Box`.
fn circles(types: &BTreeMap<String, Shape>) -> HashMap<String, usize> {
    fn contained<'a>(ty: &'a Ty, classes: &mut Vec<&'a str>) {
        match ty {
            Ty::Data(class, arguments) => {
                classes.push(class);
                arguments.iter().for_each(|ty| contained(ty, classes));
            }
            Ty::Manual(i, arguments) if !MANUAL[*i].1.starts_with("Vec") => {
                arguments.iter().for_each(|ty| contained(ty, classes));
            }
            Ty::Nullable(ty) => contained(ty, classes),
            _ => {}
        }
    }
    let mut reachable: HashMap<&str, HashSet<&str>> = HashMap::new();
    for (name, shape) in types {
        let mut classes = Vec::new();
        match shape {
            Shape::Struct { fields, .. } => {
                fields
                    .iter()
                    .for_each(|field| contained(&field.ty, &mut classes));
            }
            Shape::Variants(variants) => {
                variants
                    .classes
                    .iter()
                    .for_each(|(_, ty)| contained(ty, &mut classes));
            }
            Shape::Enum(_) => {}
        }
        reachable.insert(name, classes.into_iter().collect());
    }
    loop {
        let mut has_grown = false;
        for name in types.keys() {
            let direct = reachable[name.as_str()].clone();
            let further: Vec<&str> = direct
                .iter()
                .filter_map(|class| reachable.get(class))
                .flatten()
                .copied()
                .collect();
            let all = reachable.entry(name).or_default();
            let before = all.len();
            all.extend(further);
            has_grown |= all.len() > before;
        }
        if !has_grown {
            break;
        }
    }
    let mut circles: HashMap<String, usize> = HashMap::new();
    for (number, name) in types.keys().enumerate() {
        let is_with = |other: &str| {
            reachable[name.as_str()].contains(other)
                && reachable
                    .get(other)
                    .is_some_and(|all| all.contains(name.as_str()))
        };
        if !is_with(name) || circles.contains_key(name) {
            continue;
        }
        for other in types.keys().filter(|other| is_with(other)) {
            circles.insert(other.clone(), number);
        }
    }
    circles
}
