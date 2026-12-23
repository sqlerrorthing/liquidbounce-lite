//! Java itself, beside the game: classes of the JDK, and classes of our own.

use patchit::jni::strings::JNIStr;
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;

patchit::java_class! {
    pub JavaList => java.util.List,
    methods {
        static fn of() -> JavaList,
        fn size() -> jint,
        fn get(index: jint) -> JObject,
    },
}

patchit::java_class! {
    pub JavaMap => java.util.Map,
    methods { fn contains_key(key: JObject) -> bool },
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
    pub JavaOptional => java.util.Optional,
    methods { fn or_else(other: JObject) -> JObject },
}

impl<'local> JavaOptional<'local> {
    /// What is in it.
    pub fn get<'env>(&self, env: &mut Env<'env>) -> Result<Option<JObject<'env>>> {
        let value = self.or_else(env, JObject::null())?;
        Ok((!value.is_null()).then_some(value))
    }
}

patchit::java_class! {
    JavaIterable => java.lang.Iterable,
    methods { fn iterator() -> JIterator },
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
