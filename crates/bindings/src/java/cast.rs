//! What `.to::<Class>()` and `.try_to::<Class>()` in [`java!`](super::java!) expand to.
//!
//! A cast to a super class needs no check, and there is a trait for it. Which of the two
//! kinds of casts it is follows from the types: [`Probe`] has a method `direction` from
//! [`IsUp`] if there is that trait, and only otherwise, as it takes one more reference, the
//! one from [`IsDown`].

use std::marker::PhantomData;

use patchit::Env;
use patchit::jni::errors::{Error, Result};
use patchit::jni::refs::{Cast, Reference};
use patchit::prelude::*;

#[derive(Debug)]
pub struct Probe<T, To>(PhantomData<(T, To)>);

impl<T, To> Probe<T, To> {
    pub fn of(_: &T) -> Self {
        Self(PhantomData)
    }
}

/// To a super class or an interface that the bindings know of.
#[derive(Debug)]
pub struct Up;

/// To anything else, which the object may turn out not to be.
#[derive(Debug)]
pub struct Down;

pub trait IsUp {
    fn direction(&self) -> Up {
        Up
    }
}

impl<T: AsRef<To>, To> IsUp for Probe<T, To> {}

pub trait IsDown {
    fn direction(&self) -> Down {
        Down
    }
}

impl<T, To> IsDown for &Probe<T, To> {}

// Both have the same methods, so that the macro need not know which one it has. Not every
// kind of cast is in use all the time.
#[allow(dead_code, clippy::unused_self, clippy::unnecessary_wraps)]
impl Up {
    pub fn owned<T: Into<To>, To>(self, _: &Env, object: T) -> Result<To> {
        Ok(object.into())
    }

    pub fn borrowed<'from, T: AsRef<To>, To>(self, _: &Env, object: &'from T) -> Result<&'from To> {
        Ok(object.as_ref())
    }

    pub fn try_owned<T: Reference + Into<To>, To>(self, _: &Env, object: T) -> Result<Option<To>> {
        Ok((!object.is_null()).then(|| object.into()))
    }

    pub fn try_borrowed<'from, T: Reference + AsRef<To>, To>(
        self,
        _: &Env,
        object: &'from T,
    ) -> Result<Option<&'from To>> {
        Ok((!object.is_null()).then(|| object.as_ref()))
    }
}

#[allow(dead_code, clippy::unused_self)]
impl Down {
    pub fn owned<'local, T, To: Reference>(self, env: &Env, object: T) -> Result<To::Kind<'local>>
    where
        T: Reference + Into<JObject<'local>> + AsRef<JObject<'local>>,
    {
        env.cast_local::<To>(object)
    }

    pub fn borrowed<'from, 'local: 'from, T, To: Reference>(
        self,
        env: &Env,
        object: &'from T,
    ) -> Result<Cast<'from, 'local, To>>
    where
        T: Reference + AsRef<JObject<'local>>,
    {
        env.as_cast::<To>(object)
    }

    pub fn try_owned<'local, T, To: Reference>(
        self,
        env: &Env,
        object: T,
    ) -> Result<Option<To::Kind<'local>>>
    where
        T: Reference + Into<JObject<'local>> + AsRef<JObject<'local>>,
    {
        if object.is_null() {
            return Ok(None);
        }
        some_if_right(env.cast_local::<To>(object))
    }

    pub fn try_borrowed<'from, 'local: 'from, T, To: Reference>(
        self,
        env: &Env,
        object: &'from T,
    ) -> Result<Option<Cast<'from, 'local, To>>>
    where
        T: Reference + AsRef<JObject<'local>>,
    {
        if object.is_null() {
            return Ok(None);
        }
        some_if_right(env.as_cast::<To>(object))
    }
}

/// `None` for an object of another class. Other errors stay errors.
fn some_if_right<T>(cast: Result<T>) -> Result<Option<T>> {
    match cast {
        Ok(object) => Ok(Some(object)),
        Err(Error::WrongObjectType) => Ok(None),
        Err(error) => Err(error),
    }
}
