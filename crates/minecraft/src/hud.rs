//! Has the [`gui`] draw the HUD, and draws over it what only the game can, like items. What
//! the components show of the game they read themselves.
//!
//! All of this runs on the game's thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use bindings::{IntoJava, JavaObject};
use client::Client;
use client::hud::{HudState, Picture, Settings};
use client::modules::render::Hud as HudModule;
use client::world::{self, Level};
use gui::{Gui, PlacedPicture};
use patchit::Result;
use patchit::jni::objects::JObject;
use patchit::prelude::*;

use crate::click_gui::{Renderer, picture_size};
use crate::java::{JavaList, Matrix3x2fStack, java};
use crate::net::minecraft::client::Minecraft;
use crate::net::minecraft::client::gui::components::PlayerFaceExtractor;
use crate::net::minecraft::client::gui::screens::inventory::{
    AbstractContainerScreen, ContainerScreen,
};
use crate::net::minecraft::client::gui::{Font, GuiGraphicsExtractor};
use crate::net::minecraft::client::player::AbstractClientPlayer;
use crate::net::minecraft::client::renderer::RenderPipelines;
use crate::net::minecraft::core::registries::BuiltInRegistries;
use crate::net::minecraft::network::chat::contents::TranslatableContents;
use crate::net::minecraft::resources::Identifier;
use crate::net::minecraft::world::Container;
use crate::net::minecraft::world::entity::player::Player;
use crate::net::minecraft::world::entity::{EquipmentSlot, LivingEntity};
use crate::net::minecraft::world::inventory::{AbstractContainerMenu, Slot};
use crate::net::minecraft::world::item::ItemStack;
use crate::net::minecraft::world::level::ItemLike;
use crate::player::local_player;

/// The size of an item in the game's GUI.
const ITEM_SIZE: f32 = 16.0;
/// And of the icon of an effect.
const EFFECT_SIZE: i32 = 18;

/// Whether the HUD shows the component `T`, in place of what the game has.
pub(crate) fn replaces<T: Settings>() -> bool {
    Client::get()
        .modules()
        .is_running_and(|hud: &HudModule| hud.elements.shows::<T>())
}

/// `None` while there is no HUD, or nobody to have it.
fn state(env: &mut Env) -> Result<Option<HudState>> {
    Ok(match local_player(env)? {
        Some(_) => HudState::read(Client::get().modules()),
        None => None,
    })
}

/// The game's side of the HUD.
pub(crate) struct HudLayer {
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
            ender_chest: RefCell::default(),
            items: RefCell::default(),
            renderer: RefCell::new(Ok(None)),
            pictures: RefCell::default(),
            is_empty: Cell::new(true),
        }
    }
}

impl HudLayer {
    /// Has the components look at the game, once for each tick.
    pub(crate) fn tick(&self, env: &mut Env, minecraft: &Minecraft, gui: &Gui) -> Result<()> {
        if local_player(env)?.is_none() {
            // Nothing of the last world is kept.
            self.ender_chest.borrow_mut().clear();
        }
        self.look_into_ender_chest(env, minecraft)?;
        gui.tick_hud(state(env)?);
        Ok(())
    }

    /// Has the GUI draw the HUD. Called for every frame; `is_edited` while the user may
    /// change something at any time.
    pub(crate) fn frame(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        gui: &Gui,
        is_edited: bool,
    ) -> Result<()> {
        if is_edited {
            gui.update_hud(state(env)?);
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
        let transform = env.cast_local::<Matrix3x2fStack>(transform)?;
        for placed in &*pictures {
            let size = match placed.picture {
                Picture::Effect(_) => EFFECT_SIZE as f32,
                _ => ITEM_SIZE,
            };
            env.with_local_frame(32, |env| {
                let [x, y] = placed.position.map(|at| at / scale);
                let factor = placed.size / scale / size;
                transform.push_matrix(env)?;
                transform.translate(env, x, y)?;
                transform.scale(env, factor, factor)?;
                self.picture(env, graphics, &font, player.as_ref(), &placed.picture)?;
                transform.pop_matrix(env)?;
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
                let slot = slot.into_java(env)?;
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
            Picture::EntityArmor(id, slot) => match entity(*id).and_then(|it| it.armor_item(*slot))
            {
                Some(item) => env.new_local_ref(item.java())?,
                None => return Ok(()),
            },
            Picture::Face(id) => return face(env, graphics, *id),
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
            if !matches!(picture, Picture::EntityArmor(..)) {
                graphics.item_decorations_font_item_stack_int_int(env, font, &stack, 0, 0)?;
            }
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
        if let Some(stacks) = open_ender_chest(env, minecraft)? {
            *self.ender_chest.borrow_mut() = stacks;
        }
        Ok(())
    }
}

fn entity(id: i32) -> Option<world::Entity> {
    Level::get()?.entity(id)
}

fn face(env: &mut Env, graphics: &GuiGraphicsExtractor, id: i32) -> Result<()> {
    let Some(entity) = entity(id) else {
        return Ok(());
    };
    let entity = entity.java();
    if let Some(player) = java!(env, entity.try_to::<AbstractClientPlayer>()) {
        let skin = player.get_skin(env)?;
        #[allow(clippy::cast_possible_truncation)]
        let size = ITEM_SIZE as i32;
        PlayerFaceExtractor::extract_render_state_gui_graphics_extractor_player_skin_int_int_int(
            env, graphics, &skin, 0, 0, size,
        )?;
    }
    Ok(())
}

/// Copies of what is in the ender chest, if it is open.
fn open_ender_chest(
    env: &mut Env,
    minecraft: &Minecraft,
) -> Result<Option<Vec<Global<ItemStack<'static>>>>> {
    const SIZE: i32 = 27;
    let screen = minecraft.gui(env)?.screen(env)?;
    if screen.is_null() {
        return Ok(None);
    }
    let title = screen.get_title(env)?.get_contents(env)?;
    let Ok(title) = env.cast_local::<TranslatableContents>(title) else {
        return Ok(None);
    };
    if title.get_key(env)?.try_to_string(env)? != "container.enderchest" {
        return Ok(None);
    }
    let Ok(screen) = env.cast_local::<ContainerScreen>(screen) else {
        return Ok(None);
    };
    let menu = AsRef::<AbstractContainerScreen>::as_ref(&screen).get_menu(env)?;
    let slots = env.cast_local::<AbstractContainerMenu>(menu)?.slots(env)?;
    let slots = env.cast_local::<JavaList>(slots)?;
    let mut stacks = Vec::new();
    for index in 0..SIZE.min(slots.size(env)?) {
        stacks.push(env.with_local_frame(16, |env| {
            let slot = slots.get(env, index)?;
            let stack = env.cast_local::<Slot>(slot)?.get_item(env)?.copy(env)?;
            Ok::<_, patchit::Error>(env.new_global_ref(&stack)?)
        })?);
    }
    Ok(Some(stacks))
}
