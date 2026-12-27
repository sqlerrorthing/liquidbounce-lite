//! What packets are made of, from the game's objects and back.

use client::item::Hand;
use client::packet::{
    BlockHit, ClientCommandKind, Direction, PlayerActionKind, PlayerCommandKind, PlayerInput,
    PositionAndRotation, PositionMoveRotation, Relative,
};
use client::{DVec3, Rotation};
use patchit::jni::objects::{JObject, JSet, JString};
use patchit::{Env, Result};

use crate::java::{JavaEnum, JavaOptional};
use crate::net::minecraft::core;
use crate::net::minecraft::network::protocol::game::{
    ServerboundClientCommandPacket_Action, ServerboundPlayerActionPacket_Action,
    ServerboundPlayerCommandPacket_Action,
};
use crate::net::minecraft::world::InteractionHand;
use crate::net::minecraft::world::entity;
use crate::net::minecraft::world::entity::player::Input;
use crate::net::minecraft::world::phys::{BlockHitResult, HitResult, Vec3};
use crate::player::{dvec3, vec3};

/// Something the game has another type for.
pub trait Value: Sized {
    type Java<'local>;

    fn read<'local>(env: &mut Env<'local>, java: Self::Java<'local>) -> Result<Self>;

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<Self::Java<'local>>;
}

macro_rules! primitives {
    ($($type:ty)*) => {$(
        impl Value for $type {
            type Java<'local> = $type;

            fn read<'local>(_: &mut Env<'local>, java: $type) -> Result<Self> {
                Ok(java)
            }

            fn write<'local>(&self, _: &mut Env<'local>) -> Result<$type> {
                Ok(*self)
            }
        }
    )*};
}

primitives! { bool i32 i64 f32 f64 }

macro_rules! enums {
    ($($type:ident => $java:ident { $($constant:ident = $name:literal,)* })*) => {$(
        impl Value for $type {
            type Java<'local> = $java<'local>;

            fn read<'local>(env: &mut Env<'local>, java: $java<'local>) -> Result<Self> {
                let java = env.cast_local::<JavaEnum>(java)?;
                let name = java.name(env)?.try_to_string(env)?;
                match name.as_str() {
                    $($name => Ok(Self::$constant),)*
                    _ => Err(patchit::Error::msg(format!(
                        "no {} named {name}",
                        stringify!($type)
                    ))),
                }
            }

            fn write<'local>(&self, env: &mut Env<'local>) -> Result<$java<'local>> {
                let name = match self {
                    $(Self::$constant => $name,)*
                };
                let name = env.new_string(name)?;
                Ok($java::value_of(env, &name)?)
            }
        }
    )*};
}

type JavaDirection<'local> = core::Direction<'local>;

enums! {
    Hand => InteractionHand {
        Main = "MAIN_HAND",
        Off = "OFF_HAND",
    }
    Direction => JavaDirection {
        Down = "DOWN",
        Up = "UP",
        North = "NORTH",
        South = "SOUTH",
        West = "WEST",
        East = "EAST",
    }
    PlayerActionKind => ServerboundPlayerActionPacket_Action {
        StartDestroyBlock = "START_DESTROY_BLOCK",
        ChangeDestroyDirection = "CHANGE_DESTROY_DIRECTION",
        AbortDestroyBlock = "ABORT_DESTROY_BLOCK",
        StopDestroyBlock = "STOP_DESTROY_BLOCK",
        DropAllItems = "DROP_ALL_ITEMS",
        DropItem = "DROP_ITEM",
        ReleaseUseItem = "RELEASE_USE_ITEM",
        SwapItemWithOffhand = "SWAP_ITEM_WITH_OFFHAND",
        Stab = "STAB",
    }
    PlayerCommandKind => ServerboundPlayerCommandPacket_Action {
        StopSleeping = "STOP_SLEEPING",
        StartSprinting = "START_SPRINTING",
        StopSprinting = "STOP_SPRINTING",
        StartRidingJump = "START_RIDING_JUMP",
        StopRidingJump = "STOP_RIDING_JUMP",
        OpenInventory = "OPEN_INVENTORY",
        StartFallFlying = "START_FALL_FLYING",
    }
    ClientCommandKind => ServerboundClientCommandPacket_Action {
        PerformRespawn = "PERFORM_RESPAWN",
        RequestStats = "REQUEST_STATS",
        RequestGameruleValues = "REQUEST_GAMERULE_VALUES",
    }
}

impl Value for String {
    type Java<'local> = JString<'local>;

    fn read<'local>(env: &mut Env<'local>, java: JString<'local>) -> Result<Self> {
        Ok(java.try_to_string(env)?)
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<JString<'local>> {
        Ok(env.new_string(self)?)
    }
}

impl Value for DVec3 {
    type Java<'local> = Vec3<'local>;

    fn read<'local>(env: &mut Env<'local>, java: Vec3<'local>) -> Result<Self> {
        dvec3(env, &java)
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<Vec3<'local>> {
        vec3(env, *self)
    }
}

/// An `Optional<Vec3>`.
impl Value for Option<DVec3> {
    type Java<'local> = JObject<'local>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self> {
        let java = env.cast_local::<JavaOptional>(java)?;
        let vector = java.or_else(env, JObject::null())?;
        if vector.is_null() {
            return Ok(None);
        }
        let vector = env.cast_local::<Vec3>(vector)?;
        dvec3(env, &vector).map(Some)
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<JObject<'local>> {
        let vector = match self {
            Some(vector) => vec3(env, *vector)?.into(),
            None => JObject::null(),
        };
        Ok(JavaOptional::of_nullable(env, &vector)?.into())
    }
}

/// A position of a block.
impl Value for [i32; 3] {
    type Java<'local> = core::BlockPos<'local>;

    fn read<'local>(env: &mut Env<'local>, java: core::BlockPos<'local>) -> Result<Self> {
        let java: &core::Vec3i = java.as_ref();
        Ok([java.get_x(env)?, java.get_y(env)?, java.get_z(env)?])
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<core::BlockPos<'local>> {
        let [x, y, z] = *self;
        Ok(core::BlockPos::new(env, x, y, z)?)
    }
}

impl Value for BlockHit {
    type Java<'local> = BlockHitResult<'local>;

    fn read<'local>(env: &mut Env<'local>, java: BlockHitResult<'local>) -> Result<Self> {
        let (block, side) = (java.get_block_pos(env)?, java.get_direction(env)?);
        let location = AsRef::<HitResult>::as_ref(&java).get_location(env)?;
        Ok(Self {
            block: Value::read(env, block)?,
            side: Value::read(env, side)?,
            location: Value::read(env, location)?,
            inside: java.is_inside(env)?,
            world_border: java.is_world_border_hit(env)?,
        })
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<BlockHitResult<'local>> {
        let (location, side) = (self.location.write(env)?, self.side.write(env)?);
        let block = self.block.write(env)?;
        let (inside, border) = (self.inside, self.world_border);
        Ok(BlockHitResult::new_vec3_direction_block_pos_bool_bool(
            env, &location, &side, &block, inside, border,
        )?)
    }
}

impl Value for PositionAndRotation {
    type Java<'local> = core::PositionAndRotation<'local>;

    fn read<'local>(
        env: &mut Env<'local>,
        java: core::PositionAndRotation<'local>,
    ) -> Result<Self> {
        let position = java.position(env)?;
        Ok(Self {
            position: Value::read(env, position)?,
            rotation: Rotation::new(java.y_rot(env)?, java.x_rot(env)?),
        })
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<core::PositionAndRotation<'local>> {
        let position = self.position.write(env)?;
        let Rotation { yaw, pitch } = self.rotation;
        let java = core::PositionAndRotation_Immutable::new(env, &position, yaw, pitch)?;
        Ok(env.cast_local::<core::PositionAndRotation>(java)?)
    }
}

impl Value for PositionMoveRotation {
    type Java<'local> = entity::PositionMoveRotation<'local>;

    fn read<'local>(
        env: &mut Env<'local>,
        java: entity::PositionMoveRotation<'local>,
    ) -> Result<Self> {
        let (position, movement) = (java.position(env)?, java.delta_movement(env)?);
        Ok(Self {
            position: Value::read(env, position)?,
            movement: Value::read(env, movement)?,
            rotation: Rotation::new(java.y_rot(env)?, java.x_rot(env)?),
        })
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<entity::PositionMoveRotation<'local>> {
        let (position, movement) = (self.position.write(env)?, self.movement.write(env)?);
        let Rotation { yaw, pitch } = self.rotation;
        Ok(entity::PositionMoveRotation::new(
            env, &position, &movement, yaw, pitch,
        )?)
    }
}

/// In the order of their bits in the game.
const RELATIVES: [Relative; 9] = [
    Relative::X,
    Relative::Y,
    Relative::Z,
    Relative::Yaw,
    Relative::Pitch,
    Relative::MovementX,
    Relative::MovementY,
    Relative::MovementZ,
    Relative::RotateMovement,
];

/// A `Set<Relative>`.
impl Value for Vec<Relative> {
    type Java<'local> = JSet<'local>;

    fn read<'local>(env: &mut Env<'local>, java: JSet<'local>) -> Result<Self> {
        let bits = entity::Relative::pack(env, &java)?;
        let relatives = RELATIVES.into_iter().enumerate();
        Ok(relatives
            .filter_map(|(bit, relative)| (bits & (1 << bit) != 0).then_some(relative))
            .collect())
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<JSet<'local>> {
        let relatives = RELATIVES.into_iter().enumerate();
        let bits = relatives
            .filter(|(_, relative)| self.contains(relative))
            .fold(0, |bits, (bit, _)| bits | 1 << bit);
        Ok(entity::Relative::unpack(env, bits)?)
    }
}

impl Value for PlayerInput {
    type Java<'local> = Input<'local>;

    fn read<'local>(env: &mut Env<'local>, java: Input<'local>) -> Result<Self> {
        Ok(Self {
            forward: java.forward(env)?,
            backward: java.backward(env)?,
            left: java.left(env)?,
            right: java.right(env)?,
            jump: java.jump(env)?,
            sneak: java.shift(env)?,
            sprint: java.sprint(env)?,
        })
    }

    fn write<'local>(&self, env: &mut Env<'local>) -> Result<Input<'local>> {
        let Self {
            forward,
            backward,
            left,
            right,
            jump,
            sneak,
            sprint,
        } = *self;
        Ok(Input::new(
            env, forward, backward, left, right, jump, sneak, sprint,
        )?)
    }
}
