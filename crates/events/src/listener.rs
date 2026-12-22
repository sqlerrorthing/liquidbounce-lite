use crate::Subscriber;

/// Something that owns event handlers.
///
/// Register it with [`EventBus::register`](crate::EventBus::register); the bus calls
/// [`subscribe`](EventListener::subscribe) once to collect its handlers.
///
/// # Parents
///
/// A listener subscribed as a child ([`Subscriber::child`]) has the listener it was
/// subscribed through as its parent. It runs only while its own [`running`] returns
/// `true` *and* its parent runs, all the way up to the root; LiquidBounce's
/// `parent()?.running`. There is no back-pointer: the bus resolves the path on every
/// dispatch, so the parent always owns the child.
///
/// [`running`]: EventListener::running
pub trait EventListener: Send + 'static {
    /// Whether the handlers of this listener (and of its children) run right now.
    ///
    /// LiquidBounce's `running`: a module returns whether it is enabled, a toggleable
    /// group whether its `enabled` value is set.
    fn running(&self) -> bool {
        true
    }

    /// Declares the handlers of this listener and subscribes its children.
    fn subscribe(sub: &mut Subscriber<'_, Self>)
    where
        Self: Sized,
    {
        let _ = sub;
    }
}

/// Plain data has no hooks: these impls let any value be a child listener (a field of a
/// config struct, say) without special-casing.
macro_rules! no_hooks {
    ($($ty:ty),* $(,)?) => {$(
        impl EventListener for $ty {}
    )*};
}

no_hooks!(
    (),
    bool,
    char,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    f32,
    f64,
    String,
    &'static str,
);

impl<T: Send + 'static> EventListener for Vec<T> {}

impl<T: Send + 'static> EventListener for Option<T> {}
