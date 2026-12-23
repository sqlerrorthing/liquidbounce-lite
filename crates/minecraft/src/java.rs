//! Java itself, beside the game: classes of the JDK, and classes of our own.

use patchit::jni::strings::JNIStr;
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;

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
    methods { fn or_else(other: JObject) -> JObject },
}

patchit::java_class! {
    pub Vector3fc => org.joml.Vector3fc,
    methods {
        fn x() -> jfloat,
        fn y() -> jfloat,
        fn z() -> jfloat,
    },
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
