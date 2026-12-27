//! The classes of Minecraft 26.3 and of Java, for Rust.
//!
//! * [`net`] and [`com`]: bindings to the game's classes with all their methods and fields,
//!   generated from its jar. `build.rs` lists the classes.
//! * [`java`]: classes of the JDK, and [`java!`](java::java) for chains of calls.
//! * [`java_object`]: a type of ours for a class, whose methods need no [`Env`] and return
//!   types of Rust. It holds a reference to the object and copies nothing: every call asks
//!   the game.
//! * [`java_enum!`] and [`java_struct!`]: conversions of enums and of plain values.

include!(concat!(env!("OUT_DIR"), "/bindings.rs"));

pub mod convert;
pub mod java;

use std::panic::Location;

use patchit::jni::JavaVM;
use patchit::jni::refs::Reference;

pub use convert::{FromJava, IntoJava};
/// Wraps a class of Java. On a struct, it makes the type:
///
/// ```ignore
/// #[java_object(minecraft::world::entity::Entity)]
/// pub struct Entity;
///
/// /// Has all methods of `Entity` too.
/// #[java_object(minecraft::client::player::LocalPlayer, extends = Entity)]
/// pub struct LocalPlayer;
/// ```
///
/// On an `impl`, it makes the methods. A method is written once, and its types say how to
/// convert (see [`FromJava`] and [`IntoJava`]):
///
/// ```ignore
/// #[java_object]
/// impl Entity {
///     pub fn position(&self) -> DVec3 {
///         self.position()
///     }
///
///     pub fn push(&self, by: DVec3) {
///         self.add_delta_movement(&by)
///     }
///
///     pub fn health(&self) -> Option<f32> {
///         self.try_to::<LivingEntity>().get_health()
///     }
///
///     pub fn is_player(&self) -> bool {
///         self.try_to::<Player>()
///     }
/// }
/// ```
///
/// The body is a chain as in [`java!`](java::java): `self` is the object of Java, and the
/// arguments are converted already.
///
/// * An `Option` is `None` for null, or if a `.try_to::<Class>()` fails. Anything else is its
///   `Default` then.
/// * A `bool` whose chain ends with `.try_to::<Class>()` is whether the object is one.
/// * Without `self` it is a function: `{ Minecraft::get_instance().player() }`.
///
/// What is more than a chain takes `env: &mut Env` and returns a `Result`. That is ordinary
/// Rust, where `self` is the wrapper and [`self.java()`](JavaObject::java) the object. The
/// method that others call has no `env`, and no `Result`:
///
/// ```ignore
/// pub fn is_near(&self, env: &mut Env, point: DVec3) -> Result<bool> { ... }
///
/// entity.is_near(point) // is a bool
/// ```
///
/// If the game throws, that is logged and the method returns the `Default`.
pub use macros::java_object;
pub use patchit::{Env, Error, Result};

/// The game's jar the bindings were generated from; for tests that run its classes.
pub const CLIENT_JAR: &str = env!("MINECRAFT_CLIENT_JAR");

/// A type of [`java_object`].
pub trait JavaObject: Sized {
    type Java<'local>: Reference<Kind<'local> = Self::Java<'local>>;

    /// Keeps a reference to an object, which must not be null.
    fn new(env: &mut Env, java: &Self::Java<'_>) -> Result<Self>;

    fn java(&self) -> &Self::Java<'static>;
}

/// Lets `f` do something in the JVM this library is loaded into. The `Default` if that
/// throws, or if there is no JVM, as in tests.
#[track_caller]
pub fn with_env<T: Default>(f: impl FnOnce(&mut Env) -> Result<T>) -> T {
    let Ok(vm) = JavaVM::singleton() else {
        return T::default();
    };
    vm.attach_current_thread(f).unwrap_or_else(|error| {
        eprintln!("[liquidbounce] {}: {error}", Location::caller());
        T::default()
    })
}
