//! What modules get to know about breaking blocks, and about the tools for it.

use std::cell::RefCell;

use client::event::{BlockBreakingEvent, InventoryEvent};
use client::item::Tool;
use client::modules::world::AutoTool;
use client::{Client, DVec3};
use patchit::classfile::{AccessFlags, ClassBuilder, Hierarchy};
use patchit::jni::{jni_sig, jni_str};
use patchit::prelude::*;
use patchit::{Env, Error, Result};

use crate::java::define_class;
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::gui::screens::inventory::AbstractContainerScreen;
use crate::net::minecraft::client::player::LocalPlayer;
use crate::net::minecraft::core::registries::BuiltInRegistries;
use crate::net::minecraft::core::{BlockPos, Vec3i};
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, LivingEntity};
use crate::net::minecraft::world::item::ItemStack;
use crate::net::minecraft::world::item::enchantment::Enchantments;
use crate::net::minecraft::world::level::block::state::{
    BlockBehaviour_BlockStateBase, BlockState,
};
use crate::net::minecraft::world::level::chunk::ChunkAccess;
use crate::net::minecraft::world::level::{Level, LevelHeightAccessor};
use crate::player::{player_view, silent_slot};
use crate::status::{enchantment_level, unsigned};

patchit::java_class! {
    JavaPredicate => java.util.function.Predicate,
    methods { fn test(value: JObject) -> jboolean },
}

/// How long to use the beds that were found, in ticks. A search takes a while.
const BEDS_AGE: u32 = 20;
/// The width of a section of a chunk.
const SECTION: i32 = 16;

/// The beds around the player.
struct Beds {
    found_at: u32,
    range: f32,
    centers: Vec<DVec3>,
}

thread_local! {
    static BEDS: RefCell<Option<Beds>> = const { RefCell::new(None) };
    static IS_BED: RefCell<Option<Global<JavaPredicate<'static>>>> = const { RefCell::new(None) };
}

/// Emits a [`BlockBreakingEvent`], if someone needs it.
pub fn break_block(
    env: &mut Env,
    minecraft: &Minecraft,
    player: &LocalPlayer,
    position: &BlockPos,
) -> Result<()> {
    let mut bed_range = None;
    let is_needed = Client::get()
        .modules()
        .is_running_and(|auto_tool: &AutoTool| {
            bed_range = auto_tool.bed_range();
            true
        });
    if !is_needed {
        return Ok(());
    }
    let level = minecraft.level(env)?;
    let state = AsRef::<Level>::as_ref(&level).get_block_state(env, position)?;
    let block = AsRef::<BlockBehaviour_BlockStateBase>::as_ref(&state).get_block(env)?;
    let block = BuiltInRegistries::block(env)?.get_key(env, &block)?;
    let block = block.to_string(env)?.to_string();

    let entity: &Entity = player.as_ref();
    let age = unsigned(entity.tick_count(env)?);
    let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
    let mut slots = [Tool::default(); 36];
    for (slot, tool) in (0..).zip(&mut slots) {
        *tool = env.with_local_frame(32, |env| {
            let stack = inventory.get_item(env, slot)?;
            read_tool(env, &stack, &state)
        })?;
    }
    let at: &Vec3i = position.as_ref();
    let event = BlockBreakingEvent {
        block,
        position: [at.get_x(env)?, at.get_y(env)?, at.get_z(env)?],
        age,
        sneaking: player.is_shift_key_down(env)?,
        creative: AsRef::<Player>::as_ref(player).is_creative(env)?,
        slots,
        selected_slot: selected_slot(env, player)?,
        bed_distance: match bed_range {
            Some(range) => {
                let eyes = player_view(env, player)?.eyes;
                bed_distance(env, level.as_ref(), eyes, age, range)?
            }
            None => None,
        },
    };
    Client::get().bus().post(event);
    Ok(())
}

fn read_tool(env: &mut Env, stack: &ItemStack, block: &BlockState) -> Result<Tool> {
    let destroy_speed = stack.get_destroy_speed(env, block)?;
    if stack.is_empty(env)? {
        return Ok(Tool {
            destroy_speed,
            ..Tool::default()
        });
    }
    let max_damage = unsigned(stack.get_max_damage(env)?);
    let (efficiency, silk_touch) = (
        Enchantments::efficiency(env)?,
        Enchantments::silk_touch(env)?,
    );
    Ok(Tool {
        destroy_speed,
        efficiency: enchantment_level(env, stack, &efficiency)?,
        silk_touch: enchantment_level(env, stack, &silk_touch)?,
        durability: max_damage.saturating_sub(unsigned(stack.get_damage_value(env)?)),
        max_damage,
    })
}

/// The hotbar slot the player uses for the server.
fn selected_slot(env: &mut Env, player: &LocalPlayer) -> Result<usize> {
    let slot = match silent_slot() {
        Some(slot) => slot,
        None => {
            let inventory = AsRef::<Player>::as_ref(player).get_inventory(env)?;
            inventory.get_selected_slot(env)?
        }
    };
    Ok(slot.try_into().unwrap_or(0))
}

/// Emits an [`InventoryEvent`].
pub fn update_inventory(env: &mut Env, minecraft: &Minecraft, player: &LocalPlayer) -> Result<()> {
    if !Client::get().modules().is_running_and(|_: &AutoTool| true) {
        return Ok(());
    }
    let user: &Player = player.as_ref();
    let (menu, own_menu) = (user.container_menu(env)?, user.inventory_menu(env)?);
    let is_own = env.is_same_object(&menu, &own_menu)?;
    let carries = !menu.get_carried(env)?.is_empty(env)?;
    let game_mode = minecraft.game_mode(env)?;
    // A horse has the slots instead.
    let clickable = is_own && !carries && !game_mode.is_server_controlled_inventory(env)?;

    let inventory = user.get_inventory(env)?;
    let mut empty_hotbar_slot = None;
    for slot in 0..9 {
        if inventory.get_item(env, slot)?.is_empty(env)? {
            empty_hotbar_slot = usize::try_from(slot).ok();
            break;
        }
    }
    let screen = minecraft.gui(env)?.screen(env)?;
    let movement = player.input(env)?.move_vector(env)?;
    let living: &LivingEntity = player.as_ref();
    let event = InventoryEvent {
        clickable,
        inventory_open: !screen.is_null()
            && is_own
            && env.cast_local::<AbstractContainerScreen>(screen).is_ok(),
        empty_hotbar_slot,
        selected_slot: selected_slot(env, player)?,
        moving: movement.x(env)? != 0.0 || movement.y(env)? != 0.0 || living.jumping(env)?,
        rotating: is_rotating(env, player.as_ref())?,
        using_item: living.is_using_item(env)?,
        breaking: game_mode.is_destroying(env)?,
    };
    Client::get().bus().post(event);
    Ok(())
}

fn is_rotating(env: &mut Env, player: &Entity) -> Result<bool> {
    let rotations = Client::get().rotations();
    if let Some(rotation) = rotations.current() {
        return Ok(rotations.last() != Some(rotation));
    }
    #[allow(clippy::float_cmp)] // Nothing has changed them.
    Ok(player.get_y_rot(env)? != player.y_rot_o(env)?
        || player.get_x_rot(env)? != player.x_rot_o(env)?)
}

/// How far the nearest bed is, if there is one within `range`.
fn bed_distance(
    env: &mut Env,
    level: &Level,
    eyes: DVec3,
    now: u32,
    range: f32,
) -> Result<Option<f32>> {
    #[allow(clippy::float_cmp)] // The same setting.
    let is_known = BEDS.with_borrow(|beds| {
        beds.as_ref()
            .is_some_and(|beds| beds.range == range && now.wrapping_sub(beds.found_at) < BEDS_AGE)
    });
    if !is_known {
        let centers = find_beds(env, level, eyes, range)?;
        BEDS.set(Some(Beds {
            found_at: now,
            range,
            centers,
        }));
    }
    #[allow(clippy::cast_possible_truncation)]
    let distance = |center: &DVec3| center.distance(eyes) as f32;
    Ok(BEDS.with_borrow(|beds| {
        let distances = beds.iter().flat_map(|beds| &beds.centers).map(distance);
        distances
            .filter(|distance| *distance <= range)
            .min_by(f32::total_cmp)
    }))
}

/// The centers of the beds' heads in the sections of chunks around `eyes`.
fn find_beds(env: &mut Env, level: &Level, eyes: DVec3, range: f32) -> Result<Vec<DVec3>> {
    let is_bed = is_bed(env)?;
    // Some more, as the player moves until the next search.
    let range = f64::from(range) + 8.0;
    #[allow(clippy::cast_possible_truncation)]
    let sections = |at: f64| {
        let section = |at: f64| (at.floor() as i32).div_euclid(SECTION);
        section(at - range)..=section(at + range)
    };
    let heights: &LevelHeightAccessor = level.as_ref();
    let (lowest, highest) = (
        heights.get_min_section_y(env)?,
        heights.get_max_section_y(env)?,
    );
    let mut beds = Vec::new();
    for x in sections(eyes.x) {
        for z in sections(eyes.z) {
            for y in sections(eyes.y).filter(|y| (lowest..=highest).contains(y)) {
                env.with_local_frame(16, |env| -> Result<()> {
                    let index = heights.get_section_index_from_section_y(env, y)?;
                    let section = level.get_chunk_int_int(env, x, z)?;
                    let section = AsRef::<ChunkAccess>::as_ref(&section).get_section(env, index)?;
                    if section.has_only_air(env)? || !section.maybe_has(env, &is_bed)? {
                        return Ok(());
                    }
                    for (x_in, y_in, z_in) in cells() {
                        let found = env.with_local_frame(4, |env| -> Result<bool> {
                            let state = section.get_block_state(env, x_in, y_in, z_in)?;
                            Ok(is_bed.test(env, &state)?)
                        })?;
                        if found {
                            let block =
                                [x * SECTION + x_in, y * SECTION + y_in, z * SECTION + z_in];
                            let [x, y, z] = block.map(|at| f64::from(at) + 0.5);
                            beds.push(DVec3::new(x, y, z));
                        }
                    }
                    Ok(())
                })?;
            }
        }
    }
    Ok(beds)
}

fn cells() -> impl Iterator<Item = (i32, i32, i32)> {
    let columns = (0..SECTION).flat_map(|x| (0..SECTION).map(move |y| (x, y)));
    columns.flat_map(|(x, y)| (0..SECTION).map(move |z| (x, y, z)))
}

/// A predicate for the game that finds the heads of beds.
fn is_bed<'local>(env: &mut Env<'local>) -> Result<JavaPredicate<'local>> {
    const STATE: &str = "net/minecraft/world/level/block/state/BlockState";
    const BED: &str = "net/minecraft/world/level/block/AbstractBedBlock";
    const PART: &str = "net/minecraft/world/level/block/state/properties/BedPart";

    if let Some(known) = IS_BED.with_borrow(|known| {
        let known = known.as_ref()?;
        Some(env.new_local_ref(known))
    }) {
        return Ok(known?);
    }
    let bytes = ClassBuilder::new("liquidbounce/IsBed")
        .implements("java/util/function/Predicate")
        .default_constructor()
        .method(AccessFlags::PUBLIC, "test", "(Ljava/lang/Object;)Z", |code| {
            let other = code.new_label();
            code.aload(1)
                .checkcast(STATE)
                .invokevirtual(STATE, "getBlock", "()Lnet/minecraft/world/level/block/Block;")
                .instanceof(BED)
                .ifeq(other);
            code.aload(1)
                .checkcast(STATE)
                .getstatic(BED, "PART", "Lnet/minecraft/world/level/block/state/properties/EnumProperty;")
                .invokevirtual(
                    STATE,
                    "getValue",
                    "(Lnet/minecraft/world/level/block/state/properties/Property;)Ljava/lang/Comparable;",
                )
                .getstatic(PART, "HEAD", "Lnet/minecraft/world/level/block/state/properties/BedPart;")
                .if_acmpne(other)
                .iconst(1)
                .ireturn();
            code.place(other).iconst(0).ireturn();
        })
        .to_bytes(&Hierarchy::new())
        .map_err(|error| Error::msg(format!("cannot make the predicate for beds: {error}")))?;
    let class = define_class(
        env,
        jni_str!(jni = patchit::jni, "liquidbounce/IsBed"),
        &bytes,
    )?;
    let predicate = env.new_object(class, jni_sig!(jni = patchit::jni, "()V"), &[])?;
    let predicate = env.cast_local::<JavaPredicate>(predicate)?;
    IS_BED.set(Some(env.new_global_ref(&predicate)?));
    Ok(predicate)
}
