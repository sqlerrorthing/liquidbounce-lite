use std::marker::PhantomData;
use crate::Event;
use crate::priority::Priority;

pub trait EventListener {
    fn running(&self) -> bool;
}

// pub struct HookContext {
//     pub(crate) is_unregister_requested: bool
// }
// 
// impl HookContext {
//     pub fn unregister(&mut self) {
//         self.is_unregister_requested = true;
//     }
// }
// 
// pub trait EventHook<T: Event> {
//     fn priority(&self) -> Priority;
// 
//     fn handle(&mut self, cx: &mut HookContext, event: &mut T);
// }
