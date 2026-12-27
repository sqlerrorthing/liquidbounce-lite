//! How the game's objects become values of [`client::packet::data`], and back.

mod game;
mod java;

use std::any::type_name;

use client::packet::data::RawObject;
use patchit::jni::objects::{JClass, JObject};
use patchit::jni::refs::{Global, LoaderContext, Reference};
use patchit::{Env, Error, Result};

pub use game::*;
pub use java::*;

/// Converts one type of objects. Mostly the Rust type itself, or a type that only names the
/// conversion, where several classes of the game become the same type.
pub trait Codec {
    type Rust;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust>;

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>>;
}

/// An enum of the game.
pub trait Constant: Copy + 'static {
    type Java: Reference;

    /// In the order of the game.
    const ALL: &'static [Self];

    fn java<'local>(self, env: &mut Env<'local>) -> Result<JObject<'local>>;
}

pub fn read_constant<T: Constant>(env: &mut Env, java: JObject) -> Result<T> {
    let java = env.cast_local::<crate::java::JavaEnum>(not_null(java)?)?;
    let ordinal = java.ordinal(env)?;
    let constant = usize::try_from(ordinal).ok().and_then(|i| T::ALL.get(i));
    constant
        .copied()
        .ok_or_else(|| Error::msg(format!("no {} has the number {ordinal}", type_name::<T>())))
}

/// Only what the game declares as `@Nullable` may be null.
pub fn not_null(java: JObject) -> Result<JObject> {
    match java.is_null() {
        true => Err(Error::msg("unexpected null")),
        false => Ok(java),
    }
}

/// The error for a sub class that the generator does not know.
pub fn unknown(env: &mut Env, name: &str, java: &JObject) -> Error {
    let class = env
        .get_object_class(java)
        .and_then(|class| class.get_name(env))
        .and_then(|class| class.try_to_string(env));
    match class {
        Ok(class) => Error::msg(format!("{class} is an unknown {name}")),
        Err(error) => error.into(),
    }
}

/// Makes an object without calling a constructor.
pub fn allocate<'local, T: Reference>(env: &mut Env<'local>) -> Result<T::Kind<'local>> {
    let class = class::<T>(env)?;
    let object = env.alloc_object(&class)?;
    Ok(env.cast_local::<T>(object)?)
}

fn class<'local, T: Reference>(env: &mut Env<'local>) -> Result<JClass<'local>> {
    let class = T::lookup_class(env, &LoaderContext::default())?;
    let class: &Global<JClass<'static>> = &class;
    Ok(env.new_local_ref(class)?)
}

/// An object that is only passed on.
#[derive(Debug)]
pub struct Raw;

impl Codec for Raw {
    type Rust = RawObject;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<RawObject> {
        let java: Global<JObject<'static>> = env.new_global_ref(not_null(java)?)?;
        Ok(RawObject::new(java))
    }

    fn write<'local>(env: &mut Env<'local>, value: &RawObject) -> Result<JObject<'local>> {
        let java = value
            .downcast_ref::<Global<JObject<'static>>>()
            .ok_or_else(|| Error::msg("not an object of the game"))?;
        Ok(env.new_local_ref(java)?)
    }
}
