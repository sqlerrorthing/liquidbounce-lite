//! Per-thread bookkeeping of the listeners that are currently locked.

use std::cell::RefCell;

use crate::ListenerId;

thread_local! {
    static ACTIVE: RefCell<Vec<ListenerId>> = const { RefCell::new(Vec::new()) };
    static DEFERRED: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

/// Proof that this thread entered a listener; leaving runs the deferred queue once no
/// listener is entered anymore.
pub(crate) struct Entered(ListenerId);

pub(crate) fn enter(id: ListenerId) -> Option<Entered> {
    ACTIVE.with_borrow_mut(|active| {
        if active.contains(&id) {
            None
        } else {
            active.push(id);
            Some(Entered(id))
        }
    })
}

impl Drop for Entered {
    fn drop(&mut self) {
        let idle = ACTIVE.with_borrow_mut(|active| {
            if let Some(pos) = active.iter().rposition(|id| *id == self.0) {
                active.remove(pos);
            }
            active.is_empty()
        });
        if idle && !std::thread::panicking() {
            // What a task defers itself, in handlers of its events, comes before the next
            // task, as if each had run right where it was deferred.
            loop {
                let tasks = DEFERRED.take();
                if tasks.is_empty() {
                    break;
                }
                tasks.into_iter().for_each(|task| task());
            }
        }
    }
}

/// Runs `task` as soon as no listener is locked on this thread: right away when called
/// outside of handlers, otherwise after the outermost handler returns.
///
/// Use it for work that needs a listener that is locked right now, e.g. a module
/// disabling itself from one of its own handlers.
pub fn defer(task: impl FnOnce() + 'static) {
    if ACTIVE.with_borrow(Vec::is_empty) {
        task();
    } else {
        DEFERRED.with_borrow_mut(|queue| queue.push(Box::new(task)));
    }
}
