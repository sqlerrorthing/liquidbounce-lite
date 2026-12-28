use configuration::{Config, MultiChoice, Toggleable};
use events::{Ctx, Priority};
use module::{Key, Module, ModuleCtx, handlers, module};

use crate::event::{
    GameTickEvent, HealthUpdateEvent, KeyboardKeyEvent, MouseButtonEvent, MouseRotationEvent,
    MovementInputEvent, Perspective, PerspectiveEvent, PlayerMoveEvent, PlayerTeleportEvent,
    PlayerTickEvent, RotationUpdateEvent, WorldChangeEvent,
};
use crate::rotation::{RequestPriority, RotationConfig, RotationCtx};
use crate::world::{LocalPlayer, Shapes};
use crate::{DVec3, MovementKeys, PlayerView, Rotation};

/// How far away the block may be that the camera teleports to.
const TELEPORT_RANGE: f64 = 200.0;

/// What turns the module off.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOn {
    Damage,
    Teleport,
    Move,
    Liquid,
}

/// Interacts from the camera instead of the body, also with what is behind the player
/// or a wall.
#[derive(Config, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraInteract {
    /// Turns the body to what the camera looks at.
    #[config(default = true)]
    pub look_at: bool,
}

/// The camera, away from the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: DVec3,
    /// Where it was a tick ago.
    pub last_position: DVec3,
    pub rotation: Rotation,
}

impl Camera {
    fn at(view: PlayerView) -> Self {
        Self {
            position: view.eyes,
            last_position: view.eyes,
            rotation: view.rotation,
        }
    }

    fn move_to(&mut self, position: DVec3) {
        self.last_position = self.position;
        self.position = position;
    }

    /// Where it is between two ticks.
    pub fn position_at(&self, partial_ticks: f32) -> DVec3 {
        self.last_position
            .lerp(self.position, f64::from(partial_ticks))
    }
}

/// Moves the camera out of your body.
#[module(category = Render, name = "FreeCam", disable_on_quit)]
#[derive(Debug)]
pub struct FreeCam {
    /// Blocks per tick.
    #[config(range = 0.1..=2.0, default = 1.0)]
    pub speed: f32,
    #[config(default = Toggleable::enabled(CameraInteract::default()))]
    pub allow_camera_interact: Toggleable<CameraInteract>,
    pub cancel_on: MultiChoice<CancelOn>,
    /// Moves the camera to what it looks at. A button of the mouse works, too.
    pub teleport_key: Option<Key>,
    pub keep_sneaking: bool,
    /// How the body turns with `look_at`.
    pub rotations: RotationConfig,
    /// Leaves the body with the first tick in a world after the module was enabled.
    #[config(skip)]
    camera: Option<Camera>,
}

impl Module for FreeCam {
    fn on_enabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.camera = None;
    }

    fn on_disabled(&mut self, _: &mut Ctx<'_, Self>) {
        self.camera = None;
    }
}

#[handlers]
impl FreeCam {
    #[on]
    fn tick(&mut self, event: &GameTickEvent) {
        let Some(player) = event.player else {
            return;
        };
        let velocity = self.velocity(event.keys);
        match &mut self.camera {
            Some(camera) => camera.move_to(camera.position + velocity(camera.rotation)),
            None => self.camera = Some(Camera::at(player)),
        }
    }

    #[on]
    fn turn(&mut self, event: &mut MouseRotationEvent) {
        if let Some(camera) = &mut self.camera {
            let turn = event.turn();
            camera.rotation = camera.rotation.turned(turn.yaw, turn.pitch);
            event.cancelled = true;
        }
    }

    #[on]
    fn key(&mut self, event: &KeyboardKeyEvent) {
        if event.presses(self.teleport_key) {
            self.teleport_to_crosshair();
        }
    }

    #[on]
    fn button(&mut self, event: &MouseButtonEvent) {
        if event.presses(self.teleport_key) {
            self.teleport_to_crosshair();
        }
    }

    #[on]
    fn look_at(&mut self, event: &RotationUpdateEvent, cx: &mut Ctx<'_, Self>) {
        if !self.interacts() || !self.allow_camera_interact.look_at {
            return;
        }
        if let Some(target) = event.crosshair {
            let rotation = Rotation::looking_at(target, event.player.eyes);
            cx.rotate(
                self.rotations.target(rotation),
                RequestPriority::NOT_IMPORTANT,
            );
        }
    }

    /// The keys move the camera, not the body. Runs first, so that other modules can
    /// still move the body.
    #[on(priority = HIGHEST)]
    fn stop_body(&mut self, event: &mut MovementInputEvent) {
        event.keys = MovementKeys::default();
    }

    /// After every module that could stop it.
    #[on(priority = Priority::new(-100))]
    fn sneak(&mut self, event: &mut MovementInputEvent) {
        if self.keep_sneaking {
            event.keys.sneak = true;
        }
    }

    #[on]
    fn perspective(&mut self, event: &mut PerspectiveEvent) {
        event.perspective = Perspective::FirstPerson;
    }

    #[on]
    fn damage(&mut self, event: &HealthUpdateEvent, cx: &mut Ctx<'_, Self>) {
        self.cancel_if(CancelOn::Damage, event.health < event.previous_health, cx);
    }

    #[on(PlayerTeleportEvent)]
    fn teleport(&mut self, cx: &mut Ctx<'_, Self>) {
        self.cancel_if(CancelOn::Teleport, true, cx);
    }

    /// Falling does not count.
    #[on]
    fn body_moved(&mut self, event: &PlayerMoveEvent, cx: &mut Ctx<'_, Self>) {
        let moves = event.movement.x != 0.0 || event.movement.z != 0.0;
        self.cancel_if(CancelOn::Move, moves, cx);
    }

    #[on]
    fn liquid(&mut self, event: &PlayerTickEvent, cx: &mut Ctx<'_, Self>) {
        self.cancel_if(CancelOn::Liquid, event.in_liquid, cx);
    }

    #[on(WorldChangeEvent)]
    fn world_changed(&mut self, cx: &mut Ctx<'_, Self>) {
        disable(cx);
    }
}

fn disable(cx: &Ctx<'_, FreeCam>) {
    if let Some(module) = cx.current_module() {
        module.disable();
    }
}

impl FreeCam {
    /// `None` while the camera is still in the body.
    pub fn camera(&self) -> Option<&Camera> {
        self.camera.as_ref()
    }

    /// Whether the player interacts with what the camera looks at.
    pub fn interacts(&self) -> bool {
        self.camera.is_some() && self.allow_camera_interact.enabled
    }

    fn teleport_to_crosshair(&mut self) {
        let (Some(camera), Some(player)) = (self.camera, LocalPlayer::get()) else {
            return;
        };
        let to = camera.position + camera.rotation.direction_vector() * TELEPORT_RANGE;
        if let Some(target) = player.end_of_ray(camera.position, to, Shapes::Outline) {
            self.teleport_camera(target);
        }
    }

    /// Moves the camera to `target`, stopping short of the block there.
    pub fn teleport_camera(&mut self, target: DVec3) {
        if let Some(camera) = &mut self.camera {
            camera.move_to(camera.position.lerp(target, 0.9));
        }
    }

    /// The movement in a tick, for where the camera looks.
    fn velocity(&self, keys: MovementKeys) -> impl Fn(Rotation) -> DVec3 + use<> {
        let speed = f64::from(self.speed);
        move |rotation| {
            let vertical = f64::from(i8::from(keys.jump) - i8::from(keys.sneak)) * speed;
            if !keys.input.is_moving() {
                return DVec3::new(0.0, vertical, 0.0);
            }
            let yaw = f64::from(keys.input.movement_yaw(rotation.yaw)).to_radians();
            DVec3::new(-yaw.sin() * speed, vertical, yaw.cos() * speed)
        }
    }

    fn cancel_if(&self, reason: CancelOn, happened: bool, cx: &Ctx<'_, Self>) {
        if happened && self.cancel_on.contains(reason) {
            disable(cx);
        }
    }
}
