//! Java itself, beside the game: classes of the JDK, and classes of our own.

use patchit::jni::strings::JNIStr;
use patchit::prelude::*;
use patchit::{Env, Result};

use crate::net::minecraft::client::Minecraft;

patchit::java_class! {
    pub JavaList => java.util.List,
    methods { static fn of() -> JavaList },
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
