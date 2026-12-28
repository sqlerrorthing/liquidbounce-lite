//! Typed event bus, a Rust take on LiquidBounce's `EventManager` / `EventListener`.
//!
//! * An [`Event`] is any `'static` type; derive it with `#[derive(Event)]`. Mark a
//!   `bool` field with `#[event(cancel)]` to make the event [`Cancellable`].
//! * An [`EventListener`] is registered on an [`EventBus`]. The bus owns it behind an
//!   [`RwLock`] and hands out a [`Registration`]: [`read`](Registration::read) for
//!   shared access (GUIs, APIs, other threads), [`write`](Registration::write) for
//!   exclusive access; handlers run with exclusive access, and checking whether a
//!   listener is running only needs shared access. While registering, the listener declares
//!   its handlers in [`EventListener::subscribe`] through a [`Subscriber`].
//! * A handler is either a [`Handler<E>`] impl on the listener (with an overridable
//!   [`Handler::priority`]) or a closure (`on`, [`Once`], [`Until`], [`Repeated`]).
//!   Closures get `&mut` access to the listener, so they do not need to capture it.
//! * Child listeners (nested configs, the active mode of a mode group, a
//!   [`ComputedOn`] field...) are subscribed through [`Subscriber::child`]: their
//!   handlers only run while every listener on the path to the root is running.
//! * Timed work: [`Ctx::after`] / [`Ctx::every`] count events of any type (LiquidBounce's
//!   `after(ticks)` / `every(ticks)`), and [`Ctx::sequence`] runs an `async` block that
//!   awaits events between steps ([`Seq::wait`], [`Seq::until`], [`Seq::event`]),
//!   LiquidBounce's `sequenceHandler`.
//!
//! ```
//! use events::{Ctx, Event, EventBus, EventListener, Handler, Priority, Subscriber};
//!
//! #[derive(Event)]
//! struct Tick;
//!
//! #[derive(Event, Default)]
//! struct Chat { message: String, #[event(cancel)] cancelled: bool }
//!
//! #[derive(Default)]
//! struct Spammer { ticks: u32 }
//!
//! impl Handler<Tick> for Spammer {
//!     fn handle(&mut self, _: &mut Tick, _: &mut Ctx<'_, Self>) { self.ticks += 1; }
//! }
//!
//! impl EventListener for Spammer {
//!     fn subscribe(sub: &mut Subscriber<'_, Self>) {
//!         sub.handler::<Tick>();
//!         sub.on_priority::<Chat>(Priority::HIGH, |this, chat, _| {
//!             if chat.message.is_empty() { chat.cancelled = true; }
//!             this.ticks = 0;
//!         });
//!     }
//! }
//!
//! let bus = EventBus::new();
//! let spammer = bus.register(Spammer::default());
//! bus.emit(&mut Tick);
//! bus.emit(&mut Tick);
//! assert_eq!(spammer.with(|s, _| s.ticks), Some(2));
//! assert!(bus.post(Chat::default()).cancelled);
//! ```
//!
//! # Re-entrancy
//!
//! A listener is locked while one of its handlers runs. If that handler emits an event
//! the *same* listener also handles, the nested call skips that listener instead of
//! deadlocking. Work that must touch the listener afterwards can be queued with
//! [`defer`] / [`Ctx::defer`]: it runs as soon as no listener is locked on this thread.

extern crate self as events;

mod access;
mod bus;
mod computed;
mod context;
mod event;
mod guard;
mod handler;
mod listener;
mod priority;
mod reentry;
mod sequence;

pub use bus::{EventBus, HookId, ListenerId, ScopeId};
pub use computed::ComputedOn;
pub use context::{Ctx, Handle, Registration, Subscriber};
pub use event::{Cancellable, Event};
pub use guard::{ReadGuard, WriteGuard};
pub use handler::{EventHandler, FnHandler, Handler, Once, Repeated, Until};
pub use listener::{EventListener, Handlers};

#[doc(hidden)]
pub mod __private {
    pub use crate::listener::probe::{Probe, ViaHandlers, ViaNothing};
}
pub use priority::Priority;
pub use reentry::defer;
pub use sequence::Seq;

/// `#[derive(Event)]`: implements [`Event`], and [`Cancellable`] when a `bool` field is
/// marked `#[event(cancel)]`. `#[event(crate = path)]` overrides the path to this crate.
pub use macros::Event;

/// Turns the methods of an inherent impl block marked `#[on]` into hooks
/// (LiquidBounce's `val tickHandler = handler<Tick> { ... }`), implementing [`Handlers`].
///
/// A method takes `&mut self`, then the event (`&mut E` or `&E`) and/or the context
/// (`&mut Ctx<'_, Self>`), in any order. `#[on(priority = HIGH)]` sets the priority
/// (a bare name is a [`Priority`] constant); `#[on(Event)]` names the event of a method
/// that does not take it. `#[handlers(crate = path)]` overrides the path to this crate.
///
/// ```
/// use events::{Ctx, Event, EventBus, EventListener, Handlers, Subscriber, handlers};
///
/// #[derive(Event)]
/// struct Tick;
/// #[derive(Event)]
/// struct Chat(String);
///
/// #[derive(Default)]
/// struct Bot { ticks: u32, last: String }
///
/// #[handlers]
/// impl Bot {
///     #[on]
///     fn tick(&mut self, _: &mut Tick) { self.ticks += 1; }
///
///     #[on(priority = HIGH)]
///     fn chat(&mut self, chat: &Chat, _cx: &mut Ctx<'_, Self>) { self.last = chat.0.clone(); }
/// }
///
/// impl EventListener for Bot {
///     fn subscribe(sub: &mut Subscriber<'_, Self>) { Self::subscribe_handlers(sub); }
/// }
///
/// let bus = EventBus::new();
/// let bot = bus.register(Bot::default());
/// bus.emit(&mut Tick);
/// bus.post(Chat("hi".into()));
/// assert_eq!(bot.with(|b, _| (b.ticks, b.last.clone())), Some((1, "hi".into())));
/// ```
pub use macros::handlers;

/// The lock listeners are stored behind (see [`EventBus::register_shared`]).
pub use parking_lot::RwLock;
