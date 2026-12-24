//! What `.to::<Class>()` in [`java!`](super::java!) expands to.
//!
//! A cast to a super class needs no check, and there is a trait for it. Which of the two
//! kinds of casts it is follows from the types: [`Probe`] has a method `direction` from
//! [`IsUp`] if there is that trait, and only otherwise, as it takes one more reference, the
//! one from [`IsDown`].

use std::marker::PhantomData;

use patchit::Env;
use patchit::jni::errors::Result;
use patchit::jni::refs::{Cast, Reference};
use patchit::prelude::*;

pub struct Probe<T, To>(PhantomData<(T, To)>);

impl<T, To> Probe<T, To> {
    pub fn of(_: &T) -> Self {
        Self(PhantomData)
    }
}

/// To a super class or an interface that the bindings know of.
pub struct Up;

/// To anything else, which the object may turn out not to be.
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

// Both have the same methods, so that the macro need not know which one it has.
#[allow(clippy::unused_self, clippy::unnecessary_wraps)]
impl Up {
    pub fn owned<T: Into<To>, To>(self, _: &Env, object: T) -> Result<To> {
        Ok(object.into())
    }

    pub fn borrowed<'from, T: AsRef<To>, To>(self, _: &Env, object: &'from T) -> Result<&'from To> {
        Ok(object.as_ref())
    }
}

#[allow(clippy::unused_self)]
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
}
