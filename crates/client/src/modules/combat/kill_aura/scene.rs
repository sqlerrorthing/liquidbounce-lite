use module::ModuleManager;

use crate::combat::{CombatManager, CriticalHits};
use crate::hotbar::SilentHotbar;
use crate::inventory::InventoryManager;
use crate::modules::combat::AutoWeapon;
use crate::rotation::{Reachable, can_see_box};
use crate::server::ServerObserver;
use crate::timer::Timer;
use crate::weapon::Weapons;
use crate::world::{
    Crosshair, Entity, LocalPlayer, Shapes, WeaponKind, World, WorldAccess, entity_in_crosshair,
};
use crate::{DVec3, Rotation};

/// What the module knows about the world in a tick. The game does what modules ask for only
/// after they are done, so this keeps up with it: it is what the player is about to be.
#[derive(Debug)]
pub(super) struct Scene {
    pub player: LocalPlayer,
    pub entities: Vec<Entity>,
    /// The id of the entity to fight.
    pub target: Option<i32>,
    /// How far the player hits.
    pub reach: Reachable,
    /// Whether the survival inventory is open, on the screen or for the server.
    pub inventory_open: bool,
    /// Whether the next hit breaks a shield, with the item in the hand or the one that
    /// [`AutoWeapon`] takes for it.
    pub breaks_shields: bool,
    /// Whether it is the smash attack of a mace, in the same way.
    pub smashes: bool,
    /// What [`AutoWeapon`] chooses from, if it runs.
    weapons: Option<Weapons>,
    pub world: WorldAccess,
    pub modules: ModuleManager,
    combat: CombatManager,
    timer: Timer,
    server: ServerObserver,
}

impl Scene {
    /// Looks at the entities that are at most `distance` away.
    pub fn new(
        modules: ModuleManager,
        player: LocalPlayer,
        reach: Reachable,
        distance: f64,
    ) -> Self {
        let bus = modules.bus();
        let world = bus.shared::<WorldAccess>();
        let mut breaks_shields = player.weapon.kind == WeaponKind::Axe;
        let mut smashes = player.weapon.smashes;
        let mut weapons = None;
        modules.is_running_and(|auto_weapon: &AutoWeapon| {
            let weapons = weapons.insert(world.weapons());
            breaks_shields |= auto_weapon.breaks_shields(weapons);
            smashes |= auto_weapon.smashes(weapons);
            true
        });
        Self {
            entities: world.entities(distance),
            target: None,
            reach,
            inventory_open: player.inventory_open
                || bus.shared::<InventoryManager>().is_open_on_server(),
            breaks_shields,
            smashes,
            weapons,
            player,
            world,
            combat: bus.shared(),
            timer: bus.shared(),
            server: bus.shared(),
            modules,
        }
    }

    /// Lets [`AutoWeapon`] change the weapon for the target.
    pub fn prepare_weapon(&mut self) {
        let (Some(target), Some(weapons)) = (self.target, &self.weapons) else {
            return;
        };
        let hotbar = self.modules.bus().shared::<SilentHotbar>();
        let previous = hotbar.slot();
        self.modules.is_running_and(|auto_weapon: &AutoWeapon| {
            auto_weapon.prepare(target, weapons, &self.world, &hotbar);
            true
        });
        // The player has another item in the hand now.
        if hotbar.slot() != previous
            && let Some(player) = self.world.player_now()
        {
            self.player = player;
        }
    }

    pub fn entity(&self, id: i32) -> Option<&Entity> {
        self.entities.iter().find(|entity| entity.id == id)
    }

    pub fn target(&self) -> Option<&Entity> {
        self.entity(self.target?)
    }

    /// Whether the player cannot do anything outside of its inventory.
    pub fn in_inventory(&self) -> bool {
        self.inventory_open || self.player.chest_open
    }

    /// Where someone who looks at `rotation` sees the entity, if the player reaches that far.
    /// LiquidBounce's `isLookingAtEntity`.
    pub fn hit(&self, entity: &Entity, rotation: Rotation, reach: Reachable) -> Option<DVec3> {
        let eyes = self.player.view.eyes;
        let point = entity_in_crosshair([entity], eyes, rotation, reach.range)?.point;
        let distance = eyes.distance(point);
        let is_reached = distance <= reach.walls_range
            || distance <= reach.range && self.world.is_free(eyes, point, Shapes::Collider);
        is_reached.then_some(point)
    }

    /// Whether the target gets out of reach in so many ticks.
    pub fn loses_target_in(&self, ticks: u32) -> bool {
        let Some(target) = self.target() else {
            return false;
        };
        // It is only just hurt, and cannot be again.
        if target.hurt_time > 7 {
            return false;
        }
        let (Some(player), Some(position)) = (
            self.world.position_in(self.player.id, ticks),
            self.world.position_in(target.id, ticks),
        ) else {
            return false;
        };
        let eyes = player + (self.player.view.eyes - self.player.position);
        let hitbox = target.hitbox.translated(position - target.position);
        !can_see_box(eyes, &hitbox, self.reach, |from, to| {
            self.world.is_free(from, to, Shapes::Collider)
        })
    }

    /// Which part of the attack cooldown is over in so many ticks.
    pub fn cooldown_progress(&self, ticks: i32) -> f32 {
        self.combat
            .cooldown_progress(&self.timer, &self.server, &self.player, ticks)
    }

    /// Whether the game lets the player attack now, and `criticals` too.
    pub fn can_attack(&self, criticals: CriticalHits) -> bool {
        self.player.weapon.usable
            && (self.player.gliding
                || criticals.allows_attack(
                    &self.combat,
                    &self.timer,
                    &self.server,
                    &self.player,
                    &self.world,
                ))
    }

    /// The player swings: with that the cooldown starts again.
    pub fn swing(&mut self) {
        self.combat.restart_cooldown(&self.timer);
        if self.player.weapon.needs_charge {
            self.player.weapon.usable = false;
        }
    }

    /// The player swings and hits nobody. After nothing at all, the game makes it wait.
    pub fn miss(&mut self) {
        if self.player.crosshair == Crosshair::Miss {
            self.player.miss_time = 10;
        }
        self.swing();
    }
}
