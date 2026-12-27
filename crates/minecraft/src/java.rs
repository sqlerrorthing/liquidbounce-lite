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
    methods { fn contains_key(key: JObject) -> bool },
}

patchit::java_class! {
    pub JavaOptional => java.util.Optional,
    methods {
        static fn of_nullable { sig = (value: JObject) -> JavaOptional, name = "ofNullable" },
        fn or_else(other: JObject) -> JObject,
    },
}

patchit::java_class! {
    pub JavaEnum => java.lang.Enum,
    methods { fn name() -> JString },
}

patchit::java_class! {
    pub JavaIterable => java.lang.Iterable,
    methods { fn iterator { sig = () -> "java.util.Iterator" } },
}

patchit::java_class! {
    pub JavaArrayList => java.util.ArrayList,
    constructors { fn new() },
    methods { fn add { sig = (element: JObject) -> bool, name = "add" } },
}

// Of the library that the game uses for collections of numbers.
patchit::java_class! {
    pub JavaIntList => it.unimi.dsi.fastutil.ints.IntList,
    methods { fn to_int_array { sig = () -> jint[], name = "toIntArray" } },
}

patchit::java_class! {
    pub Vector3fc => org.joml.Vector3fc,
    methods {
        fn x() -> jfloat,
        fn y() -> jfloat,
        fn z() -> jfloat,
    },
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
