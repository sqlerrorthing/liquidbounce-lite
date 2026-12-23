//! Reads what the HUD shows from the game, and draws it: a picture from the [`gui`], and over
//! it what only the game can draw, like items.
//!
//! All of this runs on the game's thread.

mod data;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use client::Client;
use client::hud::{Elements, HudData, HudState, Picture};
use client::modules::render::Hud as HudModule;
use gui::{Gui, PlacedPicture};
use patchit::Result;
use patchit::jni::objects::JObject;
use patchit::jni::{jni_sig, jni_str};
use patchit::prelude::*;

use crate::click_gui::{self, Renderer, picture_size};
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::gui::components::PlayerFaceExtractor;
use crate::net::minecraft::client::gui::{Font, GuiGraphicsExtractor};
use crate::net::minecraft::client::player::AbstractClientPlayer;
use crate::net::minecraft::client::renderer::RenderPipelines;
use crate::net::minecraft::core::registries::BuiltInRegistries;
use crate::net::minecraft::resources::Identifier;
use crate::net::minecraft::world::Container;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{Entity, EquipmentSlot, LivingEntity};
use crate::net::minecraft::world::item::ItemStack;
use crate::net::minecraft::world::level::ItemLike;
use crate::player::local_player;

pub(crate) use data::{caption_arrow, caption_text, clear_captions};

/// The size of an item in the game's GUI.
const ITEM_SIZE: f32 = 16.0;
/// And of the icon of an effect.
const EFFECT_SIZE: i32 = 18;
/// How long someone who was attacked is the target.
const TARGET_TICKS: u32 = 20;

/// Whether the HUD shows something in place of the game's.
pub(crate) fn replaces(what: impl FnOnce(&Elements) -> bool) -> bool {
    Client::get()
        .modules()
        .is_running_and(|hud: &HudModule| what(&hud.elements))
}

/// The player attacks an enemy.
pub(crate) fn attacked<'local>(env: &mut Env<'local>, entity: &Entity<'local>) -> Result<()> {
    let entity = env.new_local_ref(entity)?;
    let Ok(target) = env.cast_local::<LivingEntity>(entity) else {
        return Ok(());
    };
    let target = env.new_global_ref(&target)?;
    click_gui::with(|overlay| {
        *overlay.hud.target.borrow_mut() = Some((target, TARGET_TICKS));
        Ok(())
    })
}

/// The game's side of the HUD.
pub(crate) struct HudLayer {
    /// As it was in the last tick.
    data: RefCell<HudData>,
    is_new: Cell<bool>,
    /// Who was attacked last, and for how many ticks more that counts.
    target: RefCell<Option<(Global<LivingEntity<'static>>, u32)>>,
    /// What was in the ender chest when it was open.
    ender_chest: RefCell<Vec<Global<ItemStack<'static>>>>,
    /// Items that are shown with a count, by their identifier.
    items: RefCell<HashMap<String, Global<ItemStack<'static>>>>,
    /// Made when there is something to draw. An error if it has failed.
    renderer: RefCell<Result<Option<Renderer>, ()>>,
    pictures: RefCell<Vec<PlacedPicture>>,
    is_empty: Cell<bool>,
}

impl Default for HudLayer {
    fn default() -> Self {
        Self {
            data: RefCell::default(),
            is_new: Cell::default(),
            target: RefCell::default(),
            ender_chest: RefCell::default(),
            items: RefCell::default(),
            renderer: RefCell::new(Ok(None)),
            pictures: RefCell::default(),
            is_empty: Cell::new(true),
        }
    }
}

impl HudLayer {
    /// Looks at the game, once for each tick.
    pub(crate) fn tick(&self, env: &mut Env, minecraft: &Minecraft) -> Result<()> {
        if let Some((_, ticks)) = &mut *self.target.borrow_mut() {
            *ticks = ticks.saturating_sub(1);
        }
        self.target.borrow_mut().take_if(|(_, ticks)| *ticks == 0);
        if local_player(env)?.is_none() {
            // Nothing of the last world is kept.
            *self.target.borrow_mut() = None;
            self.ender_chest.borrow_mut().clear();
        }
        self.look_into_ender_chest(env, minecraft)?;

        let elements = {
            let hud = Client::get().modules().get::<HudModule>();
            hud.filter(|hud| hud.is_running())
                .and_then(|hud| Some(hud.read()?.elements.clone()))
        };
        let data = match elements {
            Some(elements) => {
                let target = self.target.borrow();
                let target = target.as_ref().map(|(target, _)| &**target);
                env.with_local_frame(64, |env| data::read(env, minecraft, &elements, target))?
            }
            None => HudData::default(),
        };
        *self.data.borrow_mut() = data;
        self.is_new.set(true);
        Ok(())
    }

    /// Tells the GUI what to show, and has it draw. Called for every frame; `is_edited`
    /// while the user may change something at any time.
    pub(crate) fn frame(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        gui: &Gui,
        is_edited: bool,
    ) -> Result<()> {
        if self.is_new.replace(false) || is_edited {
            let data = self.data.borrow().clone();
            gui.set_hud(HudState::read(Client::get().modules(), data));
        }
        let window = minecraft.get_window(env)?;
        let (width, height) = picture_size(env, &window)?;
        gui.hud_frame(width, height);
        Ok(())
    }

    pub(crate) fn draw(
        &self,
        env: &mut Env,
        graphics: &GuiGraphicsExtractor,
        gui: &Gui,
    ) -> Result<()> {
        if let Err(error) = env.with_local_frame(64, |env| self.try_draw(env, graphics, gui)) {
            // Without the HUD the game goes on; with an exception it would not.
            env.exception_describe();
            env.exception_clear();
            eprintln!("[liquidbounce] cannot draw the HUD: {error}");
            *self.renderer.borrow_mut() = Err(());
        }
        Ok(())
    }

    fn try_draw(&self, env: &mut Env, graphics: &GuiGraphicsExtractor, gui: &Gui) -> Result<()> {
        let mut renderer = self.renderer.borrow_mut();
        let Ok(renderer) = &mut *renderer else {
            return Ok(());
        };
        let renderer = match renderer {
            Some(renderer) => renderer,
            None => renderer.insert(Renderer::new(env, "HUD")?),
        };
        if let Some(frame) = gui.take_hud_frame() {
            self.is_empty.set(!renderer.draw(env, &frame)?);
            *self.pictures.borrow_mut() = frame.pictures;
        }
        if !self.is_empty.get() {
            renderer.show(env, graphics, 1.0, 1.0)?;
        }
        self.draw_pictures(env, graphics)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_pictures(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
        let pictures = self.pictures.borrow();
        if pictures.is_empty() {
            return Ok(());
        }
        let minecraft = Minecraft::get_instance(env)?;
        let Some(player) = local_player(env)? else {
            return Ok(());
        };
        let font = minecraft.font(env)?;
        let scale = minecraft.get_window(env)?.get_gui_scale(env)?.max(1) as f32;
        let transform = graphics.pose(env)?;
        for placed in &*pictures {
            let size = match placed.picture {
                Picture::Effect(_) => EFFECT_SIZE as f32,
                _ => ITEM_SIZE,
            };
            env.with_local_frame(32, |env| {
                let [x, y] = placed.position.map(|at| at / scale);
                let factor = placed.size / scale / size;
                env.call_method(
                    &transform,
                    jni_str!(jni = patchit::jni, "pushMatrix"),
                    jni_sig!(jni = patchit::jni, "()Lorg/joml/Matrix3x2fStack;"),
                    &[],
                )?;
                for (name, [x, y]) in [
                    (jni_str!(jni = patchit::jni, "translate"), [x, y]),
                    (jni_str!(jni = patchit::jni, "scale"), [factor, factor]),
                ] {
                    env.call_method(
                        &transform,
                        name,
                        jni_sig!(jni = patchit::jni, "(FF)Lorg/joml/Matrix3x2f;"),
                        &[x.into(), y.into()],
                    )?;
                }
                let drawn = self.picture(env, graphics, &font, player.as_ref(), &placed.picture);
                drawn?;
                env.call_method(
                    &transform,
                    jni_str!(jni = patchit::jni, "popMatrix"),
                    jni_sig!(jni = patchit::jni, "()Lorg/joml/Matrix3x2fStack;"),
                    &[],
                )?;
                Ok::<_, patchit::Error>(())
            })?;
        }
        Ok(())
    }

    /// Draws a picture at the origin, in its own size.
    fn picture(
        &self,
        env: &mut Env,
        graphics: &GuiGraphicsExtractor,
        font: &Font,
        player: &LivingEntity,
        picture: &Picture,
    ) -> Result<()> {
        let stack = match picture {
            Picture::Inventory(slot) => {
                let player = env.new_local_ref(player)?;
                let inventory = env.cast_local::<Player>(player)?.get_inventory(env)?;
                inventory.get_item(env, i32::from(*slot))?
            }
            Picture::Crafting(slot) => {
                let player = env.new_local_ref(player)?;
                let menu = env.cast_local::<Player>(player)?.inventory_menu(env)?;
                let slots = menu.get_craft_slots(env)?;
                env.cast_local::<Container>(slots)?
                    .get_item(env, i32::from(*slot))?
            }
            Picture::Armor(slot) => {
                let slot = armor_slot(env, *slot)?;
                player.get_item_by_slot(env, &slot)?
            }
            Picture::OffHand => {
                let slot = EquipmentSlot::offhand(env)?;
                player.get_item_by_slot(env, &slot)?
            }
            Picture::EnderChest(slot) => match self.ender_chest.borrow().get(usize::from(*slot)) {
                Some(stack) => env.new_local_ref(stack)?,
                None => return Ok(()),
            },
            Picture::TargetArmor(slot) => match &*self.target.borrow() {
                Some((target, _)) => {
                    let slot = armor_slot(env, *slot)?;
                    target.get_item_by_slot(env, &slot)?
                }
                None => return Ok(()),
            },
            Picture::TargetFace => return self.face(env, graphics),
            Picture::Item { id, count } => {
                let Some(stack) = self.item(env, id)? else {
                    return Ok(());
                };
                let stack = env.new_local_ref(&stack)?;
                graphics.fake_item_item_stack_int_int(env, &stack, 0, 0)?;
                let count = env.new_string(count.to_string())?;
                graphics.item_decorations_font_item_stack_int_int_string(
                    env, font, &stack, 0, 0, &count,
                )?;
                return Ok(());
            }
            Picture::Effect(id) => {
                let id = env.new_string(id)?;
                let id = Identifier::parse(env, &id)?;
                let path = format!("mob_effect/{}", id.get_path(env)?);
                let path = env.new_string(path)?;
                let namespace = id.get_namespace(env)?;
                let sprite = Identifier::from_namespace_and_path(env, &namespace, &path)?;
                let pipeline = RenderPipelines::gui_textured(env)?;
                graphics.blit_sprite_render_pipeline_identifier_int_int_int_int(
                    env,
                    &pipeline,
                    &sprite,
                    0,
                    0,
                    EFFECT_SIZE,
                    EFFECT_SIZE,
                )?;
                return Ok(());
            }
        };
        if !stack.is_empty(env)? {
            graphics.item_item_stack_int_int(env, &stack, 0, 0)?;
            // The target's armor has a bar of its own.
            if !matches!(picture, Picture::TargetArmor(_)) {
                graphics.item_decorations_font_item_stack_int_int(env, font, &stack, 0, 0)?;
            }
        }
        Ok(())
    }

    fn face(&self, env: &mut Env, graphics: &GuiGraphicsExtractor) -> Result<()> {
        let target = self.target.borrow();
        let Some((target, _)) = &*target else {
            return Ok(());
        };
        let target = env.new_local_ref(target)?;
        if let Ok(player) = env.cast_local::<AbstractClientPlayer>(target) {
            let skin = player.get_skin(env)?;
            #[allow(clippy::cast_possible_truncation)]
            let size = ITEM_SIZE as i32;
            PlayerFaceExtractor::extract_render_state_gui_graphics_extractor_player_skin_int_int_int(
                env, graphics, &skin, 0, 0, size,
            )?;
        }
        Ok(())
    }

    /// One item with this identifier, `None` if the game does not know it.
    fn item(&self, env: &mut Env, id: &str) -> Result<Option<Global<ItemStack<'static>>>> {
        if let Some(stack) = self.items.borrow().get(id) {
            return Ok(Some(env.new_global_ref(stack)?));
        }
        let name = env.new_string(id)?;
        let name = Identifier::try_parse(env, &name)?;
        if name.is_null() {
            return Ok(None);
        }
        let item: JObject = BuiltInRegistries::item(env)?.get_value(env, &name)?;
        let item = env.cast_local::<ItemLike>(item)?;
        let stack = ItemStack::new_item_like(env, &item)?;
        if stack.is_empty(env)? {
            return Ok(None);
        }
        let kept = env.new_global_ref(&stack)?;
        self.items.borrow_mut().insert(id.to_owned(), kept);
        Ok(Some(env.new_global_ref(&stack)?))
    }

    /// The client only knows what is in there while it is open.
    fn look_into_ender_chest(&self, env: &mut Env, minecraft: &Minecraft) -> Result<()> {
        if let Some(stacks) = data::open_ender_chest(env, minecraft)? {
            *self.ender_chest.borrow_mut() = stacks;
        }
        Ok(())
    }
}

fn armor_slot<'local>(env: &mut Env<'local>, slot: u8) -> Result<EquipmentSlot<'local>> {
    Ok(match slot {
        0 => EquipmentSlot::head(env)?,
        1 => EquipmentSlot::chest(env)?,
        2 => EquipmentSlot::legs(env)?,
        _ => EquipmentSlot::feet(env)?,
    })
}
