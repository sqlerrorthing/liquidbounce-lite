use std::fmt;
use std::sync::Arc;

use module::events::{Ctx, EventBus};
use module::{DynModule, ModuleCtx};
use parking_lot::Mutex;

use super::{MovementCorrection, ProcessContext, RequestPriority, RotationTarget};
use crate::event::RotationUpdateEvent;
use crate::request::RequestHandler;
use crate::{DVec3, PlayerView, Rotation};

/// What the [`RotationManager`] needs to know about the player every tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerLook {
    /// The camera, as if the manager did nothing.
    pub view: PlayerView,
    /// Where it looked in the previous tick.
    pub last_rotation: Rotation,
    /// What the crosshair is on, or the end of the player's reach. `None` if the game has
    /// not looked yet.
    pub crosshair: Option<DVec3>,
    /// The mouse sensitivity in the game's options, 0 to 1.
    pub sensitivity: f64,
    /// Whether a container (the inventory, a chest, ...) is open.
    pub container_open: bool,
}

impl Default for PlayerLook {
    fn default() -> Self {
        Self {
            view: PlayerView::default(),
            last_rotation: Rotation::ZERO,
            crosshair: None,
            sensitivity: 0.5,
            container_open: false,
        }
    }
}

/// How many degrees the game turns the player by for one count of the mouse.
fn mouse_step(sensitivity: f64) -> f64 {
    let factor = sensitivity * 0.6 + 0.2;
    f64::from((factor * factor * factor * 8.0) as f32 * DEGREES_PER_DELTA)
}

/// `Entity.turn` multiplies the cursor's movement by this.
const DEGREES_PER_DELTA: f32 = 0.15;

#[derive(Default)]
struct State {
    requests: RequestHandler<Arc<RotationTarget>>,
    /// The target of the last step; the player is turned back from it when there are no
    /// requests anymore.
    previous: Option<Arc<RotationTarget>>,
    current: Option<Rotation>,
    /// `current` of the tick before, or the camera then. `None` when idle.
    last: Option<Rotation>,
    /// `current` of the tick before. Unlike `last` it outlives the end of a rotation by a
    /// tick, so the model turns back instead of jumping.
    last_model: Option<Rotation>,
    server: Rotation,
    look: PlayerLook,
    /// Ticks for which nobody may turn.
    paused: u32,
}

impl State {
    fn active(&self) -> Option<&Arc<RotationTarget>> {
        self.requests.active().or(self.previous.as_ref())
    }

    fn may_turn(&self, target: &RotationTarget) -> bool {
        self.paused == 0 && !(target.consider_inventory && self.look.container_open)
    }

    /// The active target, if it turns the camera right now.
    fn changes_look(&self) -> bool {
        self.active().is_some_and(|target| {
            target.movement_correction == MovementCorrection::ChangeLook && self.may_turn(target)
        })
    }

    fn set_current(&mut self, rotation: Option<Rotation>) {
        self.last = rotation.map(|_| self.current.unwrap_or(self.look.view.rotation));
        self.current = rotation;
    }

    /// Makes a rotation one that the player's mouse could reach.
    fn in_mouse_steps(&self, rotation: Rotation) -> Rotation {
        rotation.in_mouse_steps(
            self.current.unwrap_or(self.look.view.rotation),
            mouse_step(self.look.sensitivity),
        )
    }

    fn context(&self) -> ProcessContext {
        ProcessContext {
            last: self.last.unwrap_or(self.look.last_rotation),
            last_managed: self.last,
            server: self.server,
            previous_target: self.previous.as_ref().map(|target| target.rotation),
            entity: None,
        }
    }
}

/// Decides where the player looks for the server; see the [module docs](super).
///
/// A handle: clones are the same manager. Every [`Client`](crate::Client) has
/// [one](crate::Client::rotations), and handlers reach it with [`RotationCtx`].
///
/// The second half of its methods is for the game's hooks, which tell it about the player
/// and ask what to do.
#[derive(Clone, Default)]
pub struct RotationManager(Arc<Mutex<State>>);

impl RotationManager {
    /// Requests a rotation for `module`; handlers have [`RotationCtx::rotate`].
    ///
    /// The request lasts for [`ticks_until_reset`](RotationTarget::ticks_until_reset)
    /// ticks, or until the module is disabled, and replaces the module's previous one. The
    /// target of the most important request is the active one.
    pub fn request(
        &self,
        module: &Arc<dyn DynModule>,
        target: RotationTarget,
        priority: RequestPriority,
    ) {
        let mut state = self.0.lock();
        if state.paused > 0 {
            return;
        }
        // Turning the camera takes it away from the user, so not for longer than asked.
        let ticks = match target.movement_correction {
            MovementCorrection::ChangeLook => 1,
            _ => target.ticks_until_reset,
        };
        state
            .requests
            .request(module, priority, ticks, Arc::new(target));
    }

    /// Withdraws the request of a module.
    pub fn cancel(&self, module: &Arc<dyn DynModule>) {
        self.0.lock().requests.cancel(module);
    }

    /// Where the player looks instead of where the camera does, `None` when that is the
    /// same. The server may not know it yet, see [`server`](Self::server).
    pub fn current(&self) -> Option<Rotation> {
        self.0.lock().current
    }

    /// The rotation before the [current](Self::current) one, to interpolate from.
    pub fn last(&self) -> Option<Rotation> {
        self.0.lock().last
    }

    /// The rotation that was last sent to the server.
    pub fn server(&self) -> Rotation {
        self.0.lock().server
    }

    /// The target that the player turns to, or is turned back from.
    pub fn active_target(&self) -> Option<Arc<RotationTarget>> {
        self.0.lock().active().cloned()
    }

    /// The rotation that moves the player: the [current](Self::current) one, unless the
    /// active target has [no movement correction](MovementCorrection::Off).
    pub fn corrected(&self) -> Option<Rotation> {
        let state = self.0.lock();
        let correction = state.active()?.movement_correction;
        state
            .current
            .filter(|_| correction != MovementCorrection::Off)
    }

    /// `rotation` as the user's mouse could turn the player to it; LiquidBounce's `normalize`.
    pub fn normalized(&self, rotation: Rotation) -> Rotation {
        self.0.lock().in_mouse_steps(rotation)
    }

    /// Stops all rotations for at least `ticks` ticks, for actions that need the player to
    /// look somewhere in particular. LiquidBounce's `pauseRotationForAtLeast`.
    pub fn pause_for_at_least(&self, ticks: u32) {
        let mut state = self.0.lock();
        state.paused = state.paused.max(ticks);
    }

    pub fn is_paused(&self) -> bool {
        self.0.lock().paused > 0
    }

    /// What processors get to know, apart from the entity.
    pub(super) fn context(&self) -> ProcessContext {
        self.0.lock().context()
    }

    /// Called by the game at the start of every tick in a world: asks for requests with a
    /// [`RotationUpdateEvent`] and turns towards the active target.
    ///
    /// Returns the yaw to give the camera when a rotation ends: the direction is the
    /// camera's, but without a jump by a full turn for the server.
    #[must_use = "the camera's yaw has to follow"]
    pub fn update(&self, bus: &EventBus, look: PlayerLook) -> Option<f32> {
        self.0.lock().look = look;
        bus.emit(&mut RotationUpdateEvent {
            player: look.view,
            crosshair: look.crosshair,
        });
        let camera = look.view.rotation;

        // Checking whether a module runs may lock it, so not while `self` is locked.
        let mut providers = self.0.lock().requests.providers();
        providers.retain(|module| !module.is_running());

        let (target, resetting, cx, current) = {
            let mut state = self.0.lock();
            for module in &providers {
                state.requests.cancel(module);
            }
            state.last_model = state.current;
            let requested = state.requests.active().cloned();
            let resetting = requested.is_none();
            let target = requested.or_else(|| state.previous.clone());
            let Some(target) = target.filter(|target| state.may_turn(target)) else {
                state.finish_tick();
                return None;
            };
            let cx = ProcessContext {
                entity: target.entity.filter(|_| !resetting),
                ..state.context()
            };
            (target, resetting, cx, state.current.unwrap_or(camera))
        };

        let goal = if resetting { camera } else { target.rotation };
        // Processors belong to modules, and may do anything too.
        let rotation = target.step(&cx, current, goal);

        let mut state = self.0.lock();
        let rotation = state.in_mouse_steps(rotation);
        let is_done = resetting
            && (target.movement_correction == MovementCorrection::ChangeLook
                || target.processors.is_empty()
                || rotation.distance_to(camera) <= target.reset_threshold);
        if is_done {
            let yaw = state
                .current
                .map(|current| current.yaw + current.delta_to(camera).yaw);
            state.set_current(None);
            state.previous = None;
            state.finish_tick();
            return yaw;
        }
        state.set_current(Some(rotation));
        state.previous = Some(target.clone());
        state.finish_tick();
        drop(state);
        if !resetting {
            target.reached(rotation);
        }
        None
    }

    /// Forgets everything; called by the game when the world changes.
    pub fn reset(&self) {
        *self.0.lock() = State::default();
    }

    /// Called by the game with every rotation it sends, as it is in the packet.
    pub fn sent(&self, rotation: Rotation) {
        // What the server makes of it.
        let delta = Rotation::ZERO.delta_to(rotation);
        self.0.lock().server = Rotation {
            yaw: delta.yaw,
            pitch: delta.pitch.clamp(-90.0, 90.0),
        };
    }

    /// The rotation to give the camera in this frame, for
    /// [`MovementCorrection::ChangeLook`]. `partial_ticks` is how much of the tick is over.
    pub fn camera(&self, partial_ticks: f32) -> Option<Rotation> {
        let state = self.0.lock();
        let current = state.current.filter(|_| state.changes_look())?;
        let last = state.last.unwrap_or(current);
        Some(state.in_mouse_steps(last.interpolate_to(current, partial_ticks)))
    }

    /// Called by the game when the mouse turns the player, with what it passes to
    /// `Entity.turn`. While a target [changes the look](MovementCorrection::ChangeLook)
    /// the rotation has to go along, or the mouse would do nothing.
    pub fn turn(&self, cursor_x: f64, cursor_y: f64) {
        let mut state = self.0.lock();
        if !state.changes_look() {
            return;
        }
        let [yaw, pitch] = [cursor_x, cursor_y].map(|delta| delta as f32 * DEGREES_PER_DELTA);
        let turn = |rotation: Rotation| rotation.turned(yaw, pitch);
        state.current = state.current.map(turn);
        state.last = state.last.map(turn);
        state.last_model = state.last_model.map(turn);
    }

    /// The rotation of the player's own model, between the previous tick's and this one's.
    /// `camera` is what the game would show; it blends with that when a rotation starts
    /// or ends.
    pub fn model(&self, partial_ticks: f32, camera: Rotation) -> Rotation {
        let state = self.0.lock();
        if state.last_model.is_none() && state.current.is_none() {
            return camera;
        }
        let from = state.last_model.unwrap_or(camera);
        let to = state.current.unwrap_or(camera);
        // The yaw takes the shorter way round.
        let delta = from.delta_to(to);
        from.interpolate_to(from + delta, partial_ticks)
    }
}

impl State {
    fn finish_tick(&mut self) {
        self.requests.tick();
        self.paused = self.paused.saturating_sub(1);
    }
}

impl fmt::Debug for RotationManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.0.lock();
        f.debug_struct("RotationManager")
            .field("current", &state.current)
            .field("server", &state.server)
            .field("requests", &state.requests)
            .finish_non_exhaustive()
    }
}

/// Rotates the player from a handler of a module (or of a config in it).
pub trait RotationCtx {
    fn rotations(&self) -> RotationManager;

    /// Requests a rotation for the module this context belongs to, see
    /// [`RotationManager::request`]. Repeat it for as long as the rotation is needed, best
    /// on every [`RotationUpdateEvent`].
    fn rotate(&self, target: RotationTarget, priority: RequestPriority);
}

impl<T: 'static> RotationCtx for Ctx<'_, T> {
    fn rotations(&self) -> RotationManager {
        self.bus().shared()
    }

    /// Does nothing outside of a module.
    fn rotate(&self, target: RotationTarget, priority: RequestPriority) {
        if let Some(module) = self.current_module() {
            self.rotations().request(&module, target, priority);
        }
    }
}
