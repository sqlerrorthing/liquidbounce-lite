use configuration::{Config, Modes, MultiChoice};
use events::Ctx;
use module::{Module, ModuleCtx, handlers, module};

use crate::DirectionalInput;
use crate::PlayerStatus;
use crate::action::{ActionCtx, MovePacket, PlayerAction};
use crate::event::{MovementInputEvent, PlayerUpdateEvent};
use crate::item::ItemKind;
use crate::request::RequestPriority;
use crate::timer::Timer;

/// Finishes as soon as the item is used.
#[derive(Config, Debug, Clone)]
pub struct ImmediateUse {
    #[config(range = 0..=10, suffix = "ticks")]
    pub delay: u32,
    /// How fast the game runs meanwhile.
    #[config(range = 0.1..=5.0, default = 1.0)]
    pub timer: f32,
    /// How many ticks of using the item each tick makes up for.
    #[config(range = 1..=35, default = 20, suffix = "packets")]
    pub speed: u32,
    /// How much of the delay is left, while there is one.
    #[config(skip)]
    waiting: Option<u32>,
}

/// Uses the item normally at first, and finishes then.
#[derive(Config, Debug, Clone)]
pub struct ItemUseTime {
    #[config(range = 0..=20, default = 15, suffix = "ticks")]
    pub consume_time: u32,
    #[config(range = 1..=35, default = 20, suffix = "packets")]
    pub speed: u32,
}

/// Shoots a crossbow again and again by exchanging the hands.
#[derive(Config, Debug, Clone)]
pub struct CrossbowUse {
    #[config(range = 1..=20, default = 1, suffix = "ticks")]
    pub tick_cooldown: u32,
}

#[derive(Config, Debug, Clone)]
pub enum FastUseMode {
    Immediate(ImmediateUse),
    ItemUseTime(ItemUseTime),
    Crossbow(CrossbowUse),
}

/// When not to eat faster.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseCondition {
    NotInTheAir,
    NotDuringMove,
    NotDuringRegeneration,
}

impl UseCondition {
    fn forbids(self, player: &PlayerStatus) -> bool {
        match self {
            Self::NotInTheAir => !player.on_ground,
            Self::NotDuringMove => player.moving,
            Self::NotDuringRegeneration => player.regenerating,
        }
    }
}

/// Lets you use items faster, on servers that count your packets instead of the time.
#[module(category = Player, aliases("FastEat"), tag = "mode")]
#[derive(Debug)]
pub struct FastUse {
    pub mode: Modes<FastUseMode>,
    #[config(default = [UseCondition::NotInTheAir].into_iter().collect())]
    pub conditions: MultiChoice<UseCondition>,
    /// Stands still while the use key is down.
    pub stop_input: bool,
    /// What tells the server that time passed. Clients send full ones when they use items
    /// since 1.17, so these are the least suspicious. But servers of 26.3 disconnect players
    /// that send more than one position in a tick: take one without a position there.
    pub packet_type: MovePacket,
    #[config(skip)]
    use_key: bool,
}

impl Module for FastUse {
    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.use_key = false;
        if let FastUseMode::Immediate(mode) = self.mode.get_mut() {
            mode.waiting = None;
        }
    }
}

#[handlers]
impl FastUse {
    #[on]
    fn use_faster(&mut self, event: &PlayerUpdateEvent, cx: &mut Ctx<'_, Self>) {
        self.use_key = event.use_key;
        let accelerates = self.accelerates(&event.player);
        let packet = self.packet_type;
        match self.mode.get_mut() {
            FastUseMode::Immediate(mode) => {
                mode.waiting = match mode.waiting {
                    _ if !accelerates => None,
                    Some(ticks) => Some(ticks - 1),
                    None => {
                        if let Some(module) = cx.current_module() {
                            cx.bus().shared::<Timer>().request(
                                &module,
                                mode.timer,
                                RequestPriority::IMPORTANT_FOR_USAGE_1,
                                1 + mode.delay,
                            );
                        }
                        Some(mode.delay)
                    }
                };
                if mode.waiting == Some(0) {
                    mode.waiting = None;
                    finish(packet, mode.speed, cx);
                }
            }
            FastUseMode::ItemUseTime(mode) => {
                let used_for = event.player.used_item.map_or(0, |item| item.ticks);
                if accelerates && used_for >= mode.consume_time {
                    finish(packet, mode.speed, cx);
                }
            }
            FastUseMode::Crossbow(mode) => {
                if let Some(item) = event.player.used_item
                    && item.kind == ItemKind::Crossbow
                    && event.player.age.is_multiple_of(mode.tick_cooldown.max(1))
                {
                    for hand in [item.hand.opposite(), item.hand] {
                        cx.act(PlayerAction::SwapHands);
                        cx.act(PlayerAction::UseItem {
                            hand,
                            rotation: None,
                        });
                    }
                }
            }
        }
    }

    #[on(priority = HIGHEST)]
    fn stand_still(&mut self, event: &mut MovementInputEvent) {
        if self.stop_input && self.use_key {
            event.keys.input = DirectionalInput::default();
        }
    }
}

/// Lets the server count `speed` ticks at once, in which it finishes the item.
fn finish(packet: MovePacket, speed: u32, cx: &Ctx<'_, FastUse>) {
    cx.act(PlayerAction::SendMovement {
        packet,
        count: speed,
    });
    cx.act(PlayerAction::ReleaseItem);
}

impl FastUse {
    fn accelerates(&self, player: &PlayerStatus) -> bool {
        let consumes = player.used_item.is_some_and(|item| item.consumable);
        consumes && !self.conditions.iter().any(|it| it.forbids(player))
    }
}
