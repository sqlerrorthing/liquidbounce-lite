//! Events of the game.

use events::Event;
use module::{Input, InputAction, Key};

use crate::item::{Equipment, Hand, Tool};
use crate::math::mouse_turn;
use crate::packet::{Packet, TransferOrigin};
use crate::render::{Camera, Drawing, OverlayShape};
use crate::{DVec3, MovementKeys, PlayerState, PlayerStatus, PlayerView, Rotation, Vec2};

/// Which part of the game asks whether the player sprints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprintSource {
    /// The sprint key, read while the keyboard input is polled.
    Input,
    /// The checks that start and stop sprinting in the player's movement tick.
    MovementTick,
    /// The sprint state sent to the server.
    Network,
}

/// Decides whether the player sprints; handlers change [`sprint`](Self::sprint).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SprintEvent {
    pub player: PlayerState,
    pub source: SprintSource,
    pub sprint: bool,
}

/// The local player jumps off the ground.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct PlayerJumpEvent {
    pub player: PlayerState,
    /// Upwards speed of the jump.
    pub motion: f32,
    /// Direction of the sprint boost.
    pub yaw: f32,
    #[event(cancel)]
    pub cancelled: bool,
}

/// The game starts a tick.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct GameTickEvent {
    /// `None` outside of a world.
    pub player: Option<PlayerView>,
    /// The keys that are down, whatever handlers of [`MovementInputEvent`] make of them.
    pub keys: MovementKeys,
}

/// What the local player is doing, at the start of every tick in a world. Follows
/// [`GameTickEvent`]; the [actions](crate::action) its handlers queue are done right after.
#[derive(Event, Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerUpdateEvent {
    pub player: PlayerStatus,
    /// The keys that are down, like in [`GameTickEvent`].
    pub keys: MovementKeys,
    /// Whether the key that uses items is down.
    pub use_key: bool,
    /// Whether the survival inventory or a chest is on the screen.
    pub inventory_or_chest_open: bool,
}

/// What the local player has, at the start of a tick in a world. Follows
/// [`PlayerUpdateEvent`], but only while [`FastExp`](crate::modules::player::FastExp)
/// runs, as it takes a look at every entity.
#[derive(Event, Debug, Clone, Copy, PartialEq, Default)]
pub struct EquipmentEvent {
    pub view: PlayerView,
    pub equipment: Equipment,
    pub dead: bool,
    /// Whether a container (the inventory, a chest, ...) is open.
    pub container_open: bool,
    /// Whether experience is flying to the player.
    pub experience_coming: bool,
}

/// The player breaks a block with the attack key, this tick too. Only while
/// [`AutoTool`](crate::modules::world::AutoTool) runs, as it takes a look at every slot.
#[derive(Event, Debug, Clone, PartialEq)]
pub struct BlockBreakingEvent {
    /// The identifier of the block, like `minecraft:stone`.
    pub block: String,
    pub position: [i32; 3],
    /// How many ticks the player exists.
    pub age: u32,
    pub sneaking: bool,
    /// Whether the player breaks blocks at once, with whatever tool.
    pub creative: bool,
    /// The hotbar and the inventory, seen as tools for the block.
    pub slots: [Tool; 36],
    /// The hotbar slot the player uses for the server.
    pub selected_slot: usize,
    /// How far the nearest bed is, if [`AutoTool`](crate::modules::world::AutoTool) needs
    /// one and there is one in its range.
    pub bed_distance: Option<f32>,
}

/// The player does not break a block, or stops breaking it.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopBreakingEvent;

/// The user presses, holds or releases a key, whatever is on the screen; LiquidBounce's
/// `KeyboardKeyEvent`. The binds of the modules are handlers of it, too.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardKeyEvent {
    pub key: Key,
    pub action: InputAction,
    /// SDL's bit set of the modifiers that are held.
    pub modifiers: i32,
    /// Whether a screen is open, such as the chat, that the key may be for.
    pub screen_open: bool,
}

/// The same for a button of the mouse; LiquidBounce's `MouseButtonEvent`.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseButtonEvent {
    pub key: Key,
    pub action: InputAction,
    /// SDL's bit set of the modifiers that are held.
    pub modifiers: i32,
    pub screen_open: bool,
}

macro_rules! key_events {
    ($($event:ident),*) => {$(
        impl $event {
            pub const fn new(input: Input, modifiers: i32, screen_open: bool) -> Self {
                Self {
                    key: input.source(),
                    action: input.action,
                    modifiers,
                    screen_open,
                }
            }

            pub const fn input(&self) -> Input {
                Input {
                    device: self.key.device,
                    key: self.key.code,
                    action: self.action,
                }
            }

            /// Whether `key`, the value of a setting, goes down while no screen is open.
            pub fn presses(&self, key: Option<Key>) -> bool {
                !self.screen_open && self.action == InputAction::Press && key == Some(self.key)
            }
        }
    )*};
}

key_events!(KeyboardKeyEvent, MouseButtonEvent);

/// The user turns the wheel of the mouse; LiquidBounce's `MouseScrollEvent`. When cancelled,
/// the game does not get to know.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct MouseScrollEvent {
    pub horizontal: f64,
    /// Above 0 if it turns away from the user.
    pub vertical: f64,
    /// Whether a screen is open that the wheel may be for.
    pub screen_open: bool,
    #[event(cancel)]
    pub cancelled: bool,
}

/// The wheel of the mouse is about to select another hotbar slot, or to do what it does for
/// a spectator; LiquidBounce's `MouseScrollInHotbarEvent`. Follows [`MouseScrollEvent`].
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseScrollInHotbarEvent {
    #[event(cancel)]
    pub cancelled: bool,
}

/// The local player ticks.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTickEvent {
    /// Whether the player is in water or lava.
    pub in_liquid: bool,
}

/// The keys that move the player this tick; handlers change [`keys`](Self::keys).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementInputEvent {
    pub keys: MovementKeys,
}

/// Decides whether the player jumps onto the blocks it walks into, as the game does with the
/// auto-jump option.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoJumpEvent {
    pub allowed: bool,
}

/// The local player is moved, by itself or by something else.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct PlayerMoveEvent {
    pub movement: DVec3,
}

/// The local player is about to attack an entity.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackEntityEvent {
    /// The id of the entity.
    pub entity: i32,
    #[event(cancel)]
    pub cancelled: bool,
}

/// The player blocks, because a module asked for a
/// [`Block`](crate::action::PlayerAction::Block).
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockingEvent {
    /// The hand with the item that blocks.
    pub hand: Hand,
}

/// The user presses the key that attacks, and no screen is open: the game attacks too.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackKeyEvent;

/// The game sends a packet to the server, or gets one from it, which happens on the thread
/// of the network.
///
/// Handlers may change the packet or put another one in its place. A cancelled one is not
/// sent, or not handled by the game.
#[derive(Event, Debug, Clone, PartialEq)]
pub struct PacketEvent {
    pub origin: TransferOrigin,
    pub packet: Packet,
    #[event(cancel)]
    pub cancelled: bool,
}

/// The server puts the local player somewhere else.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerTeleportEvent;

/// The server turned the local player.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct ServerRotationEvent {
    /// Where the player looks now. The server got its answer already.
    pub rotation: Rotation,
    /// Turns the camera back to where it was.
    pub keep_camera: bool,
}

/// The server selects a hotbar slot. When cancelled, the player keeps the own one and
/// tells the server so.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerSlotEvent {
    pub slot: i32,
    #[event(cancel)]
    pub cancelled: bool,
}

/// The server sets the health of the local player.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct HealthUpdateEvent {
    pub health: f32,
    pub previous_health: f32,
}

/// The player leaves the world, or enters another one.
#[derive(Event, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldChangeEvent;

/// The mouse turns the local player.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct MouseRotationEvent {
    pub delta_x: f64,
    pub delta_y: f64,
    #[event(cancel)]
    pub cancelled: bool,
}

impl MouseRotationEvent {
    /// How far the game turns the player by this.
    pub fn turn(&self) -> Rotation {
        mouse_turn(self.delta_x, self.delta_y)
    }
}

/// How the camera shows the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perspective {
    FirstPerson,
    ThirdPersonBack,
    ThirdPersonFront,
}

/// Decides where the camera is in the next tick; handlers change it.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct PerspectiveEvent {
    pub perspective: Perspective,
    /// How far the camera is from the player in third person. Only counts with
    /// [`no_clip`](Self::no_clip).
    pub distance: f32,
    /// Whether the camera goes through walls.
    pub no_clip: bool,
    /// What the last tick showed.
    pub last_perspective: Perspective,
    /// Where the camera starts to move to [`distance`](Self::distance): there it was in the
    /// last tick, unless a handler changes it.
    pub last_distance: f32,
}

impl PerspectiveEvent {
    /// What the game does on its own, and did in the last tick.
    pub const fn new(perspective: Perspective, distance: f32) -> Self {
        Self {
            perspective,
            distance,
            no_clip: false,
            last_perspective: perspective,
            last_distance: distance,
        }
    }
}

/// Asks for rotations, at the start of every tick in a world and before the
/// [`RotationManager`](crate::rotation::RotationManager) turns: what a handler requests
/// with [`RotationCtx::rotate`](crate::rotation::RotationCtx::rotate) counts in this tick.
#[derive(Event, Debug, Clone, Copy, PartialEq)]
pub struct RotationUpdateEvent {
    /// The player's own view, whatever the manager made of it.
    pub player: PlayerView,
    /// What the crosshair is on, or the end of the player's reach. `None` if the game has
    /// not looked yet.
    pub crosshair: Option<DVec3>,
}

/// The game has drawn the world, and handlers draw into it.
#[derive(Event, Debug, Clone, PartialEq)]
pub struct WorldRenderEvent {
    pub camera: Camera,
    /// How much of the current tick is over, from 0 to 1.
    pub partial_ticks: f32,
    /// What to draw, the lowest one first.
    pub drawings: Vec<Drawing>,
}

impl WorldRenderEvent {
    /// Draws a [`Shape`](crate::render::Shape). Nothing covers it, unless it is
    /// [`covered`](crate::render::Shape::covered).
    pub fn draw(&mut self, drawing: impl Into<Drawing>) {
        self.drawings.push(drawing.into());
    }
}

/// The game draws the HUD, and handlers draw below it.
#[derive(Event, Debug, Clone, PartialEq)]
pub struct OverlayRenderEvent {
    pub camera: Camera,
    /// How much of the current tick is over, from 0 to 1.
    pub partial_ticks: f32,
    /// The size of the screen, in the pixels of the game's GUI.
    pub size: Vec2,
    /// What to draw, the lowest one first.
    pub shapes: Vec<OverlayShape>,
}

impl OverlayRenderEvent {
    pub fn draw(&mut self, shape: OverlayShape) {
        self.shapes.push(shape);
    }

    /// Where a point of the world is on the screen. `None` if it is behind the camera.
    pub fn project(&self, point: DVec3) -> Option<Vec2> {
        self.camera.project(point, self.size)
    }
}
