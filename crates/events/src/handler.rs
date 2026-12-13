use std::marker::PhantomData;
use crate::Event;
use crate::priority::Priority;

pub trait EventHandler {
    fn running(&self) -> bool;
}

pub struct HookContext {
    pub(crate) is_unregister_requested: bool
}

impl HookContext {
    pub fn unregister(&mut self) {
        self.is_unregister_requested = true;
    }
}

pub trait EventHook<T: Event> {
    fn priority(&self) -> Priority;

    fn handle(&mut self, cx: &mut HookContext, event: &mut T);
}

pub trait Handler<T: Event> {
    fn priority(&self) -> Priority {
        Priority::Normal
    }

    fn handle(&mut self, event: &mut T);
}

pub struct Handle<T>(T);

impl<E: Event, T: Handler<E>> EventHook<E> for Handle<T> {
    fn priority(&self) -> Priority {
        <T as Handler<E>>::priority(&self.0)
    }

    fn handle(&mut self, _cx: &mut HookContext, event: &mut E) {
        <T as Handler<E>>::handle(&mut self.0, event)
    }
}

pub trait HandleOnce<E: Event> {
    fn priority(&self) -> Priority;

    fn handle_once(&mut self, event: &mut E);
}

pub struct Once<T>(T);

impl<E: Event, T: HandleOnce<E>> HandleUntil<E> for Once<T> {
    fn priority(&self) -> Priority {
        <T as HandleOnce<E>>::priority(&self.0)
    }

    fn handle_until(&mut self, event: &mut E) -> bool {
        self.0.handle_once(event);
        true
    }
}

pub trait HandleUntil<E: Event> {
    fn priority(&self) -> Priority;

    fn handle_until(&mut self, event: &mut E) -> bool;
}

pub struct Until<T>(T);

impl<E: Event, T: HandleUntil<E>> EventHook<E> for Until<T> {
    fn priority(&self) -> Priority {
        <T as HandleUntil<E>>::priority(&self.0)
    }

    fn handle(&mut self, cx: &mut HookContext, event: &mut E) {
        if self.0.handle_until(event) {
            cx.unregister();
        }
    }
}
