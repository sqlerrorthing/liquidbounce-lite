//! Conversions between types of Java and of Rust.

use patchit::jni::objects::{JList, JString};
use patchit::jni::refs::Reference;
use patchit::{Env, Error, Result};

use crate::JavaObject;
use crate::java::JavaList;

/// Made from what Java returns.
pub trait FromJava<'local, Java>: Sized {
    fn from_java(env: &mut Env<'local>, java: Java) -> Result<Self>;
}

/// Can be passed to Java.
pub trait IntoJava<'local> {
    type Java;

    fn into_java(self, env: &mut Env<'local>) -> Result<Self::Java>;
}

macro_rules! same {
    ($($type:ty)*) => {$(
        impl<'local> FromJava<'local, $type> for $type {
            fn from_java(_: &mut Env<'local>, java: $type) -> Result<Self> {
                Ok(java)
            }
        }

        impl<'local> IntoJava<'local> for $type {
            type Java = $type;

            fn into_java(self, _: &mut Env<'local>) -> Result<$type> {
                Ok(self)
            }
        }
    )*};
}

same! { () bool i8 i16 i32 i64 f32 f64 }

impl<'local> FromJava<'local, f32> for f64 {
    fn from_java(_: &mut Env<'local>, java: f32) -> Result<Self> {
        Ok(java.into())
    }
}

/// Java has no unsigned numbers. Those below 0 are 0.
macro_rules! counts {
    ($($type:ty)*) => {$(
        impl<'local> FromJava<'local, i32> for $type {
            fn from_java(_: &mut Env<'local>, java: i32) -> Result<Self> {
                Ok(java.try_into().unwrap_or(0))
            }
        }
    )*};
}

counts! { u32 usize }

impl<'local> FromJava<'local, JString<'local>> for String {
    fn from_java(env: &mut Env<'local>, java: JString<'local>) -> Result<Self> {
        Ok(java.try_to_string(env)?)
    }
}

impl<'local> IntoJava<'local> for &str {
    type Java = JString<'local>;

    fn into_java(self, env: &mut Env<'local>) -> Result<JString<'local>> {
        Ok(env.new_string(self)?)
    }
}

impl<'local, T: JavaObject> FromJava<'local, T::Java<'local>> for T {
    fn from_java(env: &mut Env<'local>, java: T::Java<'local>) -> Result<Self> {
        T::new(env, &java)
    }
}

impl<'object, T: JavaObject> IntoJava<'_> for &'object T {
    type Java = &'object T::Java<'static>;

    fn into_java(self, _: &mut Env) -> Result<Self::Java> {
        Ok(self.java())
    }
}

impl<'local, T: JavaObject> FromJava<'local, JList<'local>> for Vec<T> {
    fn from_java(env: &mut Env<'local>, java: JList<'local>) -> Result<Self> {
        let list = env.cast_local::<JavaList>(java)?;
        (0..list.size(env)?)
            .map(|index| {
                env.with_local_frame(4, |env| {
                    let element = list.get(env, index)?;
                    let element = env.cast_local::<T::Java<'_>>(element)?;
                    T::new(env, &element)
                })
            })
            .collect()
    }
}

/// Converts an enum, or a part of one:
///
/// ```ignore
/// java_enum! { Hand => InteractionHand { Main = main_hand, Off = off_hand } }
/// ```
///
/// On the right are the fields of the binding.
#[macro_export]
macro_rules! java_enum {
    ($rust:ident => $java:ident { $($variant:ident = $constant:ident),* $(,)? }) => {
        impl<'local> $crate::FromJava<'local, &$java<'_>> for $rust {
            fn from_java(env: &mut $crate::Env<'local>, java: &$java) -> $crate::Result<Self> {
                $(
                    let constant = $java::$constant(env)?;
                    if env.is_same_object(java, &constant)? {
                        return Ok(Self::$variant);
                    }
                )*
                Err($crate::Error::msg(concat!("unknown ", stringify!($java))))
            }
        }

        impl<'local> $crate::FromJava<'local, $java<'local>> for $rust {
            fn from_java(
                env: &mut $crate::Env<'local>,
                java: $java<'local>,
            ) -> $crate::Result<Self> {
                $crate::FromJava::from_java(env, &java)
            }
        }

        impl<'local> $crate::IntoJava<'local> for $rust {
            type Java = $java<'local>;

            fn into_java(self, env: &mut $crate::Env<'local>) -> $crate::Result<$java<'local>> {
                Ok(match self {
                    $(Self::$variant => $java::$constant(env)?,)*
                })
            }
        }
    };
}

/// Converts a plain value, which is copied:
///
/// ```ignore
/// java_struct! {
///     Aabb => AABB::new { min.x = min_x, min.y = min_y, ... }
/// }
/// ```
///
/// On the left are the fields, in the order of the constructor, and on the right the methods
/// or fields of the binding. Without `::new`, the value is only read.
#[macro_export]
macro_rules! java_struct {
    ($rust:ident => $java:ident { $($($field:ident).+ = $get:ident),* $(,)? }) => {
        impl<'local> $crate::FromJava<'local, &$java<'_>> for $rust {
            fn from_java(env: &mut $crate::Env<'local>, java: &$java) -> $crate::Result<Self> {
                let mut value = Self::default();
                $(value.$($field).+ = $crate::FromJava::from_java(env, java.$get(env)?)?;)*
                Ok(value)
            }
        }

        impl<'local> $crate::FromJava<'local, $java<'local>> for $rust {
            fn from_java(
                env: &mut $crate::Env<'local>,
                java: $java<'local>,
            ) -> $crate::Result<Self> {
                $crate::FromJava::from_java(env, &java)
            }
        }
    };
    ($rust:ident => $java:ident::$new:ident {
        $($($field:ident).+ = $get:ident),* $(,)?
    }) => {
        $crate::java_struct! { $rust => $java { $($($field).+ = $get),* } }

        impl<'local> $crate::IntoJava<'local> for $rust {
            type Java = $java<'local>;

            fn into_java(self, env: &mut $crate::Env<'local>) -> $crate::Result<$java<'local>> {
                Ok($java::$new(env $(, self.$($field).+)*)?)
            }
        }
    };
}

mod values {
    use glam::DVec3;

    use crate::net::minecraft::world::phys::Vec3;

    java_struct! { DVec3 => Vec3::new_double_double_double { x = x, y = y, z = z } }
}

/// The error for null where there must be an object.
#[doc(hidden)]
pub fn not_null<T: Reference>(java: &T) -> Result<()> {
    match java.is_null() {
        true => Err(Error::msg("unexpected null")),
        false => Ok(()),
    }
}

/// Finds out whether a value is null, whatever its type: `(&Nullable(&value)).is_null()`
/// takes the method of [`IsObject`] if the value is one, and only otherwise, as it takes one
/// more reference, the one of [`IsPrimitive`].
#[doc(hidden)]
#[derive(Debug)]
pub struct Nullable<'a, T>(pub &'a T);

#[doc(hidden)]
pub trait IsObject {
    fn is_null(&self) -> bool;
}

impl<T: Reference> IsObject for Nullable<'_, T> {
    fn is_null(&self) -> bool {
        self.0.is_null()
    }
}

#[doc(hidden)]
pub trait IsPrimitive {
    fn is_null(&self) -> bool;
}

impl<T> IsPrimitive for &Nullable<'_, T> {
    fn is_null(&self) -> bool {
        false
    }
}
