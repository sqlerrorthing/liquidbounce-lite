use std::ops::RangeInclusive;

use configuration::{Config, Toggleable};
use module::handlers;

use super::scene::Scene;
use crate::Rotation;
use crate::action::{ActionCtx, Block, Interact, PlayerAction};
use crate::blink::{BlinkAction, BlinkEvent};
use crate::event::{BlockingEvent, GameTickEvent, PacketEvent, WorldChangeEvent};
use crate::item::Hand;
use crate::math::chance;
use crate::packet::ServerboundPlayerActionPacketAction;
use crate::packet::{Packet, ServerboundUseItemPacket};
use crate::rotation::Reachable;
use crate::world::{Entity, Shapes};

/// How to block.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockMode {
    /// Uses the item.
    Basic,
    /// Clicks on what the player looks at first, like the game does.
    #[config(default)]
    Interact,
    /// Only looks like it.
    Fake,
}

/// How to stop blocking for an attack.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnblockMode {
    StopUsingItem,
    /// Selects another hotbar slot and the old one again. Not for items in the offhand.
    ChangeSlot,
    /// Exchanges the items in the hands and back again.
    SwapHand,
    /// Attacks while blocking.
    None,
}

/// Blocks only while someone could hit you.
#[derive(Config, Debug)]
pub struct OnlyWhenInDanger {
    /// By how much they may miss you.
    #[config(range = 0.0..=1.0, default = 0.3, suffix = "blocks")]
    pub tolerance: f64,
    /// Distances that are dangerous even if there is a wall in between.
    #[config(range = 0.0..=6.0, default = 0.0..=1.0)]
    pub force_active_range: RangeInclusive<f64>,
}

impl OnlyWhenInDanger {
    fn is_threatened_by(&self, target: &Entity, scene: &Scene) -> bool {
        let Reachable { range, walls_range } = scene.reach;
        let eyes = target.eyes();
        let own = scene.player.hitbox();
        if own.distance_squared(eyes) > range * range {
            return false;
        }
        let end = eyes + target.rotation().direction_vector() * range;
        let hitbox = own.inflated(self.tolerance);
        hitbox.first_hit(eyes, end).is_some_and(|point| {
            let distance = eyes.distance(point);
            self.force_active_range.contains(&distance)
                || distance <= walls_range
                || distance <= range && scene.player.is_free(eyes, point, Shapes::Collider)
        })
    }
}

/// Blocks with a shield, or a sword that can, between the attacks.
#[derive(Config, Debug)]
pub struct AutoBlocking {
    pub block_mode: BlockMode,
    /// Tries both hands one after the other, as the game does, and not only the one with the
    /// item.
    #[config(default = true)]
    pub simulate_vanilla_use: bool,
    pub unblock_mode: UnblockMode,
    /// How long to wait after an attack.
    #[config(range = 0..=3, default = 0..=0, suffix = "ticks", on_changed = Self::roll_reblock)]
    pub reblock: RangeInclusive<u32>,
    /// How long to wait with the attack after that.
    #[config(range = 0..=3, default = 0..=0, suffix = "ticks", on_changed = Self::roll_pause)]
    pub pause_on_unblock: RangeInclusive<u32>,
    #[config(range = 0..=100, default = 100, suffix = "%")]
    pub chance: u32,
    /// For how long the server does not learn that you stopped blocking.
    #[config(range = 0..=10, suffix = "ticks")]
    pub blink: u32,
    /// Blocks once between two attacks, even if that makes them slower.
    #[config(default = true)]
    pub prioritize_blocking: bool,
    /// Blocks already when the target is in the scan range.
    #[config(default = true)]
    pub on_scan_range: bool,
    pub only_when_in_danger: Toggleable<OnlyWhenInDanger>,
    #[config(skip)]
    reblock_ticks: Option<u32>,
    #[config(skip)]
    pause_ticks: Option<u32>,
    /// The hand that blocks, if the module started that.
    #[config(skip)]
    hand: Option<Hand>,
    /// Whether to look like blocking. Between two attacks this goes on.
    #[config(skip)]
    poses: bool,
    /// Whether the item in the main hand can block.
    #[config(skip)]
    main_hand_blocks: bool,
    #[config(skip)]
    has_blocked_since_attack: bool,
    #[config(skip)]
    is_in_danger: bool,
    /// The ticks since packets were held back.
    #[config(skip)]
    flush_ticks: u32,
}

impl AutoBlocking {
    fn roll_reblock(&mut self) {
        self.reblock_ticks = None;
    }

    fn roll_pause(&mut self) {
        self.pause_ticks = None;
    }

    pub(super) fn reblock_ticks(&mut self) -> u32 {
        let roll = || fastrand::u32(self.reblock.clone());
        *self.reblock_ticks.get_or_insert_with(roll)
    }

    pub(super) fn pause_ticks(&mut self) -> u32 {
        let roll = || fastrand::u32(self.pause_on_unblock.clone());
        *self.pause_ticks.get_or_insert_with(roll)
    }

    /// Whether the player blocks because of the module, which only the module ends then.
    pub fn is_blocking(&self) -> bool {
        self.hand.is_some()
    }

    /// Whether the item in the main hand is shown as if it blocked, even in the moments when
    /// it does not.
    pub fn shows_pose(&self) -> bool {
        self.poses && self.main_hand_blocks
    }

    /// Looks at what the player has in its hand, and at its enemies.
    pub(super) fn look_around(&mut self, enemies: &[&Entity], scene: &Scene) {
        self.main_hand_blocks = scene
            .player
            .held_item()
            .is_some_and(|item| item.blocks_hits());
        let danger = &self.only_when_in_danger;
        self.is_in_danger = enemies
            .iter()
            .any(|enemy| danger.is_threatened_by(enemy, scene));
    }

    pub(super) fn pose(&mut self) {
        self.poses = true;
    }

    pub(super) fn attacked(&mut self) {
        self.has_blocked_since_attack = false;
    }

    /// Whether to block before the next attack.
    pub(super) fn comes_first(&mut self, scene: &Scene) -> bool {
        // Or there would never be an attack again: nobody blocks twice at once.
        if scene.uses_item {
            self.has_blocked_since_attack = true;
        }
        self.prioritize_blocking
            && self.block_mode != BlockMode::Fake
            && scene.player.blocking_hand().is_some()
            && !self.has_blocked_since_attack
            && (!self.only_when_in_danger.enabled || self.is_in_danger)
    }

    pub(super) fn start(
        &mut self,
        scene: &mut Scene,
        rotation: Rotation,
        facing: Interact,
        cx: &impl ActionCtx,
    ) {
        if self.only_when_in_danger.enabled && !self.is_in_danger {
            self.stop(false, scene, cx);
            return;
        }
        if scene.uses_item {
            self.has_blocked_since_attack = true;
            return;
        }
        if !chance(self.chance) {
            return;
        }
        let Some(hand) = scene.player.blocking_hand() else {
            return;
        };
        self.poses = true;
        let interact = match self.block_mode {
            BlockMode::Basic => Interact::Nothing,
            BlockMode::Interact => facing,
            BlockMode::Fake => return,
        };
        cx.act(PlayerAction::Block(Block {
            hand,
            rotation,
            interact,
            both_hands: self.simulate_vanilla_use,
        }));
    }

    /// Stops blocking, either for good or for an attack. Returns whether there was something
    /// to stop.
    pub(super) fn stop(
        &mut self,
        for_attack: bool,
        scene: &mut Scene,
        cx: &impl ActionCtx,
    ) -> bool {
        if !for_attack {
            self.poses = false;
            // Then it is the user who blocks.
            if scene.player.holds_use_key() {
                return false;
            }
        }
        // Not what the user does with other items, like eating.
        if self.hand.is_none() && !scene.blocking {
            return false;
        }
        self.roll_pause();
        match self.unblock_mode {
            UnblockMode::ChangeSlot => {
                cx.act(PlayerAction::SwitchSlotAndBack);
                let stops = self.hand == Some(Hand::Main);
                if stops {
                    self.reset();
                }
                return stops;
            }
            UnblockMode::SwapHand => {
                cx.act(PlayerAction::SwapHandsAndBack);
                self.reset();
                return true;
            }
            UnblockMode::None if for_attack => return false,
            UnblockMode::StopUsingItem | UnblockMode::None => {}
        }
        cx.act(PlayerAction::StopUsingItem);
        scene.uses_item = false;
        scene.blocking = false;
        self.hand = None;
        true
    }

    fn reset(&mut self) {
        self.hand = None;
        self.poses = false;
    }

    pub(super) fn disable(&mut self, scene: Option<&mut Scene>, cx: &impl ActionCtx) {
        if let Some(scene) = scene {
            self.stop(false, scene, cx);
        }
        self.reset();
        self.has_blocked_since_attack = false;
        self.is_in_danger = false;
    }
}

#[handlers]
impl AutoBlocking {
    #[on(GameTickEvent)]
    fn count_ticks(&mut self) {
        self.flush_ticks = self.flush_ticks.saturating_add(1);
    }

    #[on]
    fn blocked(&mut self, event: &BlockingEvent) {
        self.hand = Some(event.hand);
        self.has_blocked_since_attack = true;
        self.roll_reblock();
    }

    /// The server stops the use of an item that is not in the hand anymore.
    #[on(priority = MONITOR)]
    fn item_changed(&mut self, event: &PacketEvent) {
        if event.cancelled {
            return;
        }
        match &event.packet {
            Packet::ServerboundSetCarriedItemPacket(_) if self.hand == Some(Hand::Main) => {
                self.reset();
            }
            Packet::ServerboundPlayerActionPacket(packet)
                if packet.action == ServerboundPlayerActionPacketAction::SwapItemWithOffhand =>
            {
                self.reset();
            }
            _ => {}
        }
    }

    #[on]
    fn hold_back(&mut self, event: &mut BlinkEvent) {
        let uses_item = |packet: &Packet| packet.is::<ServerboundUseItemPacket>();
        let is_blocking = self.hand.is_some() || event.packet.as_ref().is_some_and(uses_item);
        if !self.shows_pose() || is_blocking || self.flush_ticks >= self.blink {
            self.flush_ticks = 0;
        } else {
            event.request(BlinkAction::Hold);
        }
    }

    #[on(WorldChangeEvent)]
    fn change_world(&mut self) {
        self.hand = None;
    }
}
