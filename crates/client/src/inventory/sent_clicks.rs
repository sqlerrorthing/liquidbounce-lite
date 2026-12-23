use std::time::{Duration, Instant};

use super::{ClickKind, MenuStack};

/// A click that the server may still reject.
#[derive(Debug, Clone, Copy)]
pub(super) struct SentClick {
    pub menu_id: i32,
    pub slot: usize,
    pub kind: ClickKind,
    /// What was in the slot.
    pub stack: MenuStack,
    pub was_moving: bool,
}

impl SentClick {
    /// Whether it took the items out of the slot, so that they are back if the server says
    /// so.
    const fn takes_items(&self) -> bool {
        matches!(
            self.kind,
            ClickKind::Throw | ClickKind::Swap { .. } | ClickKind::QuickMove
        )
    }
}

#[derive(Debug)]
struct Pending {
    click: SentClick,
    /// Until the server has answered or will not anymore, then until it had the time to
    /// take a restore back.
    until: Instant,
    /// Whether the server has put the items back.
    is_restored: bool,
}

#[derive(Debug, Clone, Copy)]
struct Rejection {
    item: i32,
    count: u32,
}

/// Finds out which clicks the server rejects, and which items it does not let the player
/// move at all, such as those of a lobby's menu.
#[derive(Debug, Default)]
pub(super) struct SentClicks {
    pending: Vec<Pending>,
    rejections: Vec<Rejection>,
    locked: Vec<i32>,
    /// A pause after a rejected click, so that the same one is not sent right again.
    pause_until: Option<Instant>,
}

impl SentClicks {
    pub fn push(&mut self, click: SentClick, until: Instant) {
        self.pending.push(Pending {
            click,
            until,
            is_restored: false,
        });
    }

    /// Whether the server has put items back and may still take that back, or did reject a
    /// click just now. The inventory is about to change again.
    pub fn is_reverting(&self, now: Instant) -> bool {
        self.pause_until.is_some_and(|until| now < until)
            || self.pending.iter().any(|pending| pending.is_restored)
    }

    pub fn is_locked(&self, stack: MenuStack) -> bool {
        !stack.is_empty() && self.locked.contains(&stack.item)
    }

    /// Ends the waits that are over. A click that the server took as predicted is never
    /// answered; one whose items are still back is rejected.
    pub fn expire(&mut self, now: Instant, response_time: Duration, lock_after: u32) {
        let over: Vec<_> = self
            .pending
            .extract_if(.., |pending| pending.until <= now)
            .collect();
        for Pending { click, .. } in over.into_iter().filter(|it| it.is_restored) {
            self.pause_until = Some(now + response_time);
            self.reject(click, lock_after);
        }
    }

    fn reject(&mut self, click: SentClick, lock_after: u32) {
        // Servers that reject clicks of a moving player reject any item, which says nothing
        // about this one.
        if click.was_moving || self.is_locked(click.stack) {
            return;
        }
        let item = click.stack.item;
        let known = self.rejections.iter().position(|it| it.item == item);
        let at = known.unwrap_or_else(|| {
            self.rejections.push(Rejection { item, count: 0 });
            self.rejections.len() - 1
        });
        self.rejections[at].count += 1;
        if self.rejections[at].count >= lock_after {
            self.locked.push(item);
        }
    }

    /// The server says what is in slots of a menu; `stack` is `None` for the others.
    ///
    /// The first time that it puts the items back, it gets until `until` to change that: a
    /// server that sends the inventory after every click may only have answered the click
    /// before.
    pub fn resync(
        &mut self,
        menu_id: i32,
        stack: impl Fn(usize) -> Option<MenuStack>,
        until: Instant,
    ) {
        self.pending.retain_mut(|pending| {
            let click = pending.click;
            let Some(stack) = stack(click.slot).filter(|_| click.menu_id == menu_id) else {
                return true;
            };
            let is_restored = click.takes_items()
                && stack.item == click.stack.item
                && stack.count >= click.stack.count;
            if is_restored && !pending.is_restored {
                pending.is_restored = true;
                pending.until = until;
            }
            is_restored
        });
    }

    /// The menus other than `menu_id` are closed. They are not sent anymore, so nothing can
    /// be said about clicks in them.
    pub fn keep_only(&mut self, menu_id: i32) {
        self.pending
            .retain(|pending| pending.click.menu_id == menu_id);
    }
}
