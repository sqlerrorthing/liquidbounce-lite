//! Java itself, beside the game: classes of the JDK, and classes of our own.

use client::Mat4;
use patchit::jni::objects::JFloatArray;
use patchit::jni::strings::JNIStr;
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;

#[doc(hidden)]
pub mod cast;

/// Calls methods of Java objects in a chain, without `env` and `?` at every one of them.
///
/// ```ignore
/// let stack = java!(env, player.to::<Player>()
///     .get_inventory()
///     .get_non_equipment_items().to::<JavaList>()
///     .get(index).to::<ItemStack>());
/// ```
///
/// * Every call is one of Java, static ones (`Minecraft::get_instance()`) too. It gets `env`
///   as its first argument and a `?` behind it, so the function around it returns the errors.
/// * `.to::<Class>()` casts, up or down. Only a cast down looks at the object, and is an
///   error if it is something else. What the chain starts with stays usable: a variable is
///   borrowed.
/// * `.try_to::<Class>()` is Kotlin's `as?`: the chain makes an `Option`, `None` if the object
///   is something else or null. Calls behind it only happen if it is not, like with `?.`:
///   `java!(env, entity.try_to::<LivingEntity>().get_health())` is an `Option<f32>`.
/// * Arguments are chains too: `equipment.set(&slot, &from.get_item_by_slot(&slot).copy())`.
/// * Rust code with calls goes in braces, and may use `env`: `inventory.get_item({ slot()? })`.
pub use macros::java;

patchit::java_class! {
    pub JavaList => java.util.List,
    methods {
        static fn of() -> JavaList,
        static fn copy_of { sig = (elements: "java.util.Collection") -> JavaList, name = "copyOf" },
        fn size() -> jint,
        fn get(index: jint) -> JObject,
    },
}

patchit::java_class! {
    pub JavaMap => java.util.Map,
    methods {
        fn contains_key(key: JObject) -> bool,
        fn entry_set { sig = () -> "java.util.Set", name = "entrySet" },
        fn put(key: JObject, value: JObject) -> JObject,
    },
}

patchit::java_class! {
    pub JavaMapEntry => "java.util.Map$Entry",
    methods {
        fn get_key { sig = () -> JObject, name = "getKey" },
        fn get_value { sig = () -> JObject, name = "getValue" },
    },
}

patchit::java_class! {
    pub JavaLinkedHashMap => java.util.LinkedHashMap,
    constructors { fn new() },
}

patchit::java_class! {
    pub JavaLinkedHashSet => java.util.LinkedHashSet,
    constructors { fn new { sig = (elements: "java.util.Collection") } },
}

patchit::java_class! {
    pub JavaEnumSet => java.util.EnumSet,
    methods { static fn none_of { sig = (class: JClass) -> JavaEnumSet, name = "noneOf" } },
}

patchit::java_class! {
    pub JavaOptional => java.util.Optional,
    methods {
        static fn of_nullable { sig = (value: JObject) -> JavaOptional, name = "ofNullable" },
        fn or_else(other: JObject) -> JObject,
    },
}

patchit::java_class! {
    pub JavaOptionalInt => java.util.OptionalInt,
    methods {
        static fn of(value: jint) -> JavaOptionalInt,
        static fn empty() -> JavaOptionalInt,
        fn is_present() -> bool,
        fn get_as_int() -> jint,
    },
}

patchit::java_class! {
    pub JavaEnum => java.lang.Enum,
    methods { fn ordinal() -> jint },
}

patchit::java_class! {
    pub JavaIterable => java.lang.Iterable,
    methods { fn iterator { sig = () -> "java.util.Iterator" } },
}

patchit::java_class! {
    pub JavaCollection => java.util.Collection,
    methods {
        fn add(element: JObject) -> bool,
        fn to_array { sig = () -> JObject[], name = "toArray" },
    },
}

patchit::java_class! {
    pub JavaArrayList => java.util.ArrayList,
    constructors { fn new() },
    methods { fn add { sig = (element: JObject) -> bool, name = "add" } },
}

patchit::java_class! {
    pub JavaBitSet => java.util.BitSet,
    methods {
        static fn value_of { sig = (words: jlong[]) -> JavaBitSet, name = "valueOf" },
        fn to_long_array { sig = () -> jlong[], name = "toLongArray" },
    },
}

patchit::java_class! {
    pub JavaUuid => java.util.UUID,
    constructors { fn new(high: jlong, low: jlong) },
    methods {
        fn get_most_significant_bits() -> jlong,
        fn get_least_significant_bits() -> jlong,
    },
}

patchit::java_class! {
    pub JavaInstant => java.time.Instant,
    methods {
        static fn of_epoch_second(seconds: jlong, nanoseconds: jlong) -> JavaInstant,
        fn get_epoch_second() -> jlong,
        fn get_nano() -> jint,
    },
}

patchit::java_class! {
    pub JavaKey => java.security.Key,
    methods { fn get_encoded { sig = () -> jbyte[], name = "getEncoded" } },
}

patchit::java_class! {
    pub JavaUri => java.net.URI,
    methods {
        static fn create(uri: JString) -> JavaUri,
        fn to_string() -> JString,
    },
}

patchit::java_class! {
    pub JavaByteArrayInputStream => java.io.ByteArrayInputStream,
    constructors { fn new(bytes: jbyte[]) },
}

patchit::java_class! {
    pub JavaByteArrayOutputStream => java.io.ByteArrayOutputStream,
    constructors { fn new() },
    methods { fn to_byte_array { sig = () -> jbyte[], name = "toByteArray" } },
}

patchit::java_class! {
    pub JavaDataInputStream => java.io.DataInputStream,
    constructors { fn new { sig = (input: "java.io.InputStream") } },
}

patchit::java_class! {
    pub JavaDataOutputStream => java.io.DataOutputStream,
    constructors { fn new { sig = (output: "java.io.OutputStream") } },
}

// Of the libraries that come with the game.
patchit::java_class! {
    pub JavaIntList => it.unimi.dsi.fastutil.ints.IntList,
    methods { fn to_int_array { sig = () -> jint[], name = "toIntArray" } },
}

patchit::java_class! {
    pub JavaIntArrayList => it.unimi.dsi.fastutil.ints.IntArrayList,
    constructors { fn new(elements: jint[]) },
}

patchit::java_class! {
    pub JavaIntMap => it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap,
    constructors { fn new { sig = (map: "java.util.Map") } },
}

patchit::java_class! {
    pub JavaCounts => it.unimi.dsi.fastutil.objects.Object2IntOpenHashMap,
    constructors { fn new { sig = (map: "java.util.Map") } },
}

patchit::java_class! {
    pub JavaEither => com.mojang.datafixers.util.Either,
    methods {
        static fn left_of { sig = (value: JObject) -> JavaEither, name = "left" },
        static fn right_of { sig = (value: JObject) -> JavaEither, name = "right" },
        fn left() -> JavaOptional,
        fn right() -> JavaOptional,
    },
    type_map = { JavaOptional => java.util.Optional },
}

patchit::java_class! {
    pub JavaPair => com.mojang.datafixers.util.Pair,
    constructors { fn new(first: JObject, second: JObject) },
    methods {
        fn get_first() -> JObject,
        fn get_second() -> JObject,
    },
}

patchit::java_class! {
    pub JavaMultimap => com.google.common.collect.Multimap,
    methods {
        fn put(key: JObject, value: JObject) -> bool,
        fn values { sig = () -> "java.util.Collection" },
    },
}

patchit::java_class! {
    pub JavaLinkedHashMultimap => com.google.common.collect.LinkedHashMultimap,
    methods { static fn create() -> JavaLinkedHashMultimap },
}

patchit::java_class! {
    pub JavaProfile => com.mojang.authlib.GameProfile,
    constructors {
        fn new { sig = (id: JavaUuid, name: JString, properties: JavaPropertyMap) },
    },
    methods {
        fn id() -> JavaUuid,
        fn name() -> JString,
        fn properties() -> JavaPropertyMap,
    },
    type_map = {
        JavaUuid => java.util.UUID,
        JavaPropertyMap => com.mojang.authlib.properties.PropertyMap,
    },
}

patchit::java_class! {
    pub JavaPropertyMap => com.mojang.authlib.properties.PropertyMap,
    constructors { fn new { sig = (properties: "com.google.common.collect.Multimap") } },
}

patchit::java_class! {
    pub JavaProperty => com.mojang.authlib.properties.Property,
    constructors { fn new(name: JString, value: JString, signature: JString) },
    methods {
        fn name() -> JString,
        fn value() -> JString,
        fn signature() -> JString,
    },
}

patchit::java_class! {
    pub Vector3f => org.joml.Vector3f,
    constructors { fn new(x: jfloat, y: jfloat, z: jfloat) },
}

patchit::java_class! {
    pub Quaternionf => org.joml.Quaternionf,
    constructors { fn new(x: jfloat, y: jfloat, z: jfloat, w: jfloat) },
}

patchit::java_class! {
    pub Quaternionfc => org.joml.Quaternionfc,
    methods {
        fn x() -> jfloat,
        fn y() -> jfloat,
        fn z() -> jfloat,
        fn w() -> jfloat,
    },
}

patchit::java_class! {
    pub Vector3fc => org.joml.Vector3fc,
    methods {
        fn x() -> jfloat,
        fn y() -> jfloat,
        fn z() -> jfloat,
    },
}

impl<'local> JavaOptional<'local> {
    /// What is in it.
    pub fn get<'env>(&self, env: &mut Env<'env>) -> Result<Option<JObject<'env>>> {
        let value = self.or_else(env, JObject::null())?;
        Ok((!value.is_null()).then_some(value))
    }
}

/// Whether `f` is true for one of the elements of an `Iterable`.
pub fn any<'local>(
    env: &mut Env<'local>,
    iterable: impl Into<JObject<'local>>,
    mut f: impl for<'frame> FnMut(&mut Env<'frame>, JObject<'frame>) -> Result<bool>,
) -> Result<bool> {
    let iterable = iterable.into();
    let iterator = env.cast_local::<JavaIterable>(iterable)?.iterator(env)?;
    while iterator.has_next(env)? {
        let found = env.with_local_frame(16, |env| match iterator.next(env)? {
            Some(element) => f(env, element),
            None => Ok(false),
        })?;
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Calls `f` with all elements of an `Iterable`.
pub fn for_each<'local>(
    env: &mut Env<'local>,
    iterable: impl Into<JObject<'local>>,
    mut f: impl for<'frame> FnMut(&mut Env<'frame>, JObject<'frame>) -> Result<()>,
) -> Result<()> {
    any(env, iterable, |env, element| {
        f(env, element)?;
        Ok(false)
    })?;
    Ok(())
}

patchit::java_class! {
    pub Matrix3x2fStack => org.joml.Matrix3x2fStack,
    methods {
        fn push_matrix() -> Matrix3x2fStack,
        fn pop_matrix() -> Matrix3x2fStack,
        fn translate { sig = (x: jfloat, y: jfloat) -> "org.joml.Matrix3x2f" },
        fn scale { sig = (x: jfloat, y: jfloat) -> "org.joml.Matrix3x2f" },
    },
}

patchit::java_class! {
    pub Matrix4fc => org.joml.Matrix4fc,
    methods { fn get(columns: jfloat[]) -> jfloat[] },
}

/// Reads one of the game's matrices, which are `Matrix4fc`s.
pub fn matrix(env: &mut Env, matrix: JObject) -> Result<Mat4> {
    let matrix = env.cast_local::<Matrix4fc>(matrix)?;
    let mut columns = [0.0; 16];
    let array = JFloatArray::new(env, columns.len())?;
    matrix.get(env, &array)?;
    array.get_region(env, 0, &mut columns)?;
    Ok(Mat4::from_cols_array(&columns))
}

/// Makes a class next to the game's.
pub fn define_class<'local>(
    env: &mut Env<'local>,
    name: &JNIStr,
    bytes: &[u8],
) -> Result<JClass<'local>> {
    let minecraft = Minecraft::get_instance(env)?;
    let loader = env.get_object_class(&minecraft)?.get_class_loader(env)?;
    Ok(env.define_class(Some(name), &loader, bytes)?)
}
