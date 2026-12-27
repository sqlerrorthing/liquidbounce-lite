//! What the player shows and does while [`KillAura`] blocks.

use bindings::{IntoJava, JavaObject};
use client::Client;
use client::item::Hand;
use client::modules::combat::KillAura;
use client::world::HeldItem;
use patchit::{Env, Result};

use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::item::ItemStack;

/// Whether the player blocks because of the module, and not of the key that uses items.
pub fn is_blocking() -> bool {
    let modules = Client::get().modules();
    modules.is_running_and(|aura: &KillAura| {
        aura.auto_blocking.enabled && aura.auto_blocking.is_blocking()
    })
}

fn shows_pose() -> bool {
    let modules = Client::get().modules();
    modules.is_running_and(|aura: &KillAura| {
        aura.auto_blocking.enabled && aura.auto_blocking.shows_pose()
    })
}

/// Whether to draw an item in a hand of the player as if it blocked.
pub fn poses(env: &mut Env, item: &ItemStack, hand: &InteractionHand) -> Result<bool> {
    if !shows_pose() {
        return Ok(false);
    }
    let main_hand = Hand::Main.into_java(env)?;
    Ok(env.is_same_object(hand, &main_hand)? && HeldItem::new(env, item)?.blocks_hits())
}
