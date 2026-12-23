use std::cmp::Reverse;
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::{Duration, Instant};

use events::{EventBus, ListenerId};
use glam::Vec2;
use parking_lot::Mutex;

use super::sent_clicks::{SentClick, SentClicks};
use super::{
    Chain, ChainPerformedEvent, Click, ClickKind, InventoryPlanEvent, InventoryView, MenuStack,
    OWN_HOTBAR, OWN_INVENTORY, OWN_MENU, Screen,
};

/// How far apart slots are, in pixels.
const SLOT_SIZE: f32 = 18.0;

/// What the game has to do for the [`InventoryManager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryCommand {
    Click(Click),
    /// Tells the server that the player's inventory is closed.
    Close,
}

/// How to deal with a server that answers late, or puts clicked items back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventorySettings {
    /// How long the server gets to answer.
    pub response_time: Duration,
    /// How often it may put an item back before the item is left alone.
    pub lock_after_rejections: u32,
}

/// The packets that change what is known about the inventory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InventoryPacket<'a> {
    /// The player clicks, with this on the cursor afterwards.
    Click {
        menu_id: i32,
        carried: MenuStack,
    },
    /// The player closes a menu.
    Close {
        menu_id: i32,
    },
    /// The player uses an entity, or a block that has a menu.
    Interact,
    /// The server opens a menu.
    Opened,
    /// The server closes the menu.
    Closed,
    Content {
        menu_id: i32,
        stacks: &'a [MenuStack],
        carried: MenuStack,
    },
    Slot {
        menu_id: i32,
        slot: usize,
        stack: MenuStack,
    },
    Carried(MenuStack),
}

/// Where the performance of a chain is.
#[derive(Debug, Clone, Copy)]
enum Stage {
    Begin,
    /// The inventory is open, or closed for a click in a container.
    Prepare,
    CloseOwn,
    Miss,
    MoveCursor,
    Click,
    Sent(Option<SentClick>),
    /// The delay after the click is over.
    Clicked,
}

#[derive(Debug)]
struct Performance {
    requester: ListenerId,
    chain: Chain,
    /// Of the click that is next.
    index: usize,
    stage: Stage,
}

/// What to do next. It starts over with each tick, unless something is still going on.
#[derive(Debug, Default)]
enum Step {
    #[default]
    Idle,
    /// Puts items on the cursor back that nobody holds there on purpose.
    ClearCursor,
    PutDown(usize),
    /// Performs the next chain, and closes the inventory after the last one.
    Next,
    Perform(Performance),
    Close,
}

/// What has to be done without the lock.
enum Request {
    Wait,
    Plan,
    Performed(ListenerId),
    Run(InventoryCommand),
}

#[derive(Debug, Default)]
struct State {
    settings: Option<InventorySettings>,
    step: Step,
    /// When to go on.
    wait_until: Option<Instant>,
    wait_ticks: u32,
    /// The longest close delay of the chains since the inventory was opened.
    close_delay: u32,
    /// Whether the server takes the player's inventory for open.
    is_open_on_server: bool,
    /// Whether an inventory was opened and not clicked in since.
    was_opened: bool,
    /// Where the cursor is taken to be, in pixels of the menu. `None` for in the middle,
    /// where opening puts it.
    cursor: Option<Vec2>,
    /// The menu on the screen.
    shown_menu: Option<i32>,
    /// After using a block or an entity, the server may have a container open that the
    /// client does not know of yet. It drops clicks in others then.
    container_until: Option<Instant>,
    clicks: SentClicks,
    /// What was on the cursor after the last click.
    sent_carried: MenuStack,
    /// Whether the server has put something else there.
    is_carried_from_server: bool,
}

/// Knows whether the inventory is open for the server, and performs the clicks that modules
/// [plan](InventoryPlanEvent), one chain at a time.
///
/// A handle: clones are the same. Every [`Client`](crate::Client) has
/// [one](crate::Client::inventory), and handlers reach it with `cx.bus().shared()`.
#[derive(Debug, Clone, Default)]
pub struct InventoryManager(Arc<Mutex<State>>);

impl InventoryManager {
    /// Whether the server does not let the player move the item: it put it back too often.
    pub fn is_locked(&self, stack: MenuStack) -> bool {
        self.0.lock().clicks.is_locked(stack)
    }

    /// Whether the server takes the player's inventory for open, on the screen or not.
    pub fn is_open_on_server(&self) -> bool {
        self.0.lock().is_open_on_server
    }

    /// Called by the game when a tick starts, before [`run`](Self::run).
    pub(crate) fn tick(&self) {
        let mut state = self.0.lock();
        state.wait_ticks = state.wait_ticks.saturating_sub(1);
        if matches!(state.step, Step::Idle) {
            state.step = Step::ClearCursor;
        }
    }

    /// Whether [`run`](Self::run) has something to do. The game asks in every frame: delays
    /// end between ticks too.
    pub fn is_due(&self, now: Instant) -> bool {
        let state = self.0.lock();
        !matches!(state.step, Step::Idle) && !state.is_waiting(now)
    }

    /// Goes on until something has to be waited for. The game carries out the command and
    /// calls this again, with a new view, until there is none.
    pub fn run(
        &self,
        bus: &EventBus,
        settings: InventorySettings,
        view: InventoryView,
        now: Instant,
    ) -> Option<InventoryCommand> {
        let view = Arc::new(view);
        self.0.lock().update(settings, &view, now);
        loop {
            // Handlers may ask something here, so the lock must not be held for them.
            let request = self.0.lock().advance(&view, now);
            match request {
                Request::Wait => return None,
                Request::Run(command) => return Some(command),
                Request::Performed(requester) => {
                    bus.post(ChainPerformedEvent { requester });
                }
                Request::Plan => {
                    let event = bus.post(InventoryPlanEvent::new(view.clone()));
                    self.0.lock().choose(event.requests, &view, now);
                }
            }
        }
    }

    /// Called by the game for each such packet. Returns whether to send it.
    pub fn packet(&self, packet: InventoryPacket, now: Instant) -> bool {
        self.0.lock().packet(packet, now)
    }

    pub(crate) fn reset(&self) {
        *self.0.lock() = State::default();
    }
}

impl State {
    fn is_waiting(&self, now: Instant) -> bool {
        self.wait_ticks > 0 || self.wait_until.is_some_and(|until| now < until)
    }

    fn pause(&mut self, millis: u32, now: Instant) {
        self.wait_until = Some(now + Duration::from_millis(millis.into()));
    }

    fn response_time(&self) -> Duration {
        self.settings
            .map_or_default(|settings| settings.response_time)
    }

    /// Takes in what has changed since the last time.
    fn update(&mut self, settings: InventorySettings, view: &InventoryView, now: Instant) {
        self.settings = Some(settings);
        let lock_after = settings.lock_after_rejections;
        self.clicks.expire(now, settings.response_time, lock_after);

        let shown = matches!(view.screen, Screen::Inventory | Screen::Container);
        let shown_menu = shown.then_some(view.menu.id);
        if shown_menu.is_some() && shown_menu != self.shown_menu {
            self.was_opened = true;
        }
        self.shown_menu = shown_menu;
    }

    fn advance(&mut self, view: &InventoryView, now: Instant) -> Request {
        loop {
            if self.is_waiting(now) {
                return Request::Wait;
            }
            self.wait_until = None;
            match std::mem::take(&mut self.step) {
                Step::Idle => return Request::Wait,
                Step::ClearCursor => {
                    self.step = Step::Next;
                    self.close_delay = 0;
                    if (view.screen == Screen::None || self.is_carried_from_server)
                        && !view.menu.carried.is_empty()
                        && self.can_click_inventory(view, now)
                        && let Some(slot) = view
                            .menu
                            .find_empty(OWN_INVENTORY)
                            .or_else(|| view.menu.find_empty(OWN_HOTBAR..OWN_HOTBAR + 9))
                    {
                        self.wait_ticks = u32::from(!self.is_open(view));
                        self.step = Step::PutDown(slot);
                    }
                }
                Step::PutDown(slot) => {
                    self.step = Step::Next;
                    if !view.menu.is_own
                        || view.menu.carried.is_empty()
                        || !view.menu.stack(slot).is_empty()
                    {
                        continue;
                    }
                    self.wait_ticks = 1;
                    return Request::Run(InventoryCommand::Click(Click {
                        container: None,
                        slot,
                        kind: ClickKind::Pickup,
                    }));
                }
                Step::Next => {
                    self.step = Step::Next;
                    return Request::Plan;
                }
                Step::Close => return Request::Run(InventoryCommand::Close),
                Step::Perform(performance) => {
                    if let Some(request) = self.perform(performance, view, now) {
                        return request;
                    }
                }
            }
        }
    }

    /// Starts the chain that is first: those that do not need the inventory come before the
    /// others, then the priority counts. Without one, the inventory gets closed.
    fn choose(&mut self, requests: Vec<(ListenerId, Chain)>, view: &InventoryView, now: Instant) {
        let next = requests
            .into_iter()
            .filter(|(_, chain)| !chain.clicks.is_empty() && self.can_perform(chain, view, now))
            .min_by_key(|(_, chain)| (chain.needs_inventory(), Reverse(chain.priority)));
        self.step = match next {
            Some((requester, chain)) => Step::Perform(Performance {
                requester,
                chain,
                index: 0,
                stage: Stage::Begin,
            }),
            None if !self.can_close(view) => Step::Idle,
            // Modules may plan something else until then.
            None if self.close_delay > 0 => {
                let delay = std::mem::take(&mut self.close_delay);
                self.pause(delay, now);
                Step::Next
            }
            None => Step::Close,
        };
    }

    /// Takes a performance one stage further. The chain's module goes on right after the
    /// last click, the delay after it passes before the next chain.
    fn perform(
        &mut self,
        mut performance: Performance,
        view: &InventoryView,
        now: Instant,
    ) -> Option<Request> {
        let Performance {
            chain,
            index,
            stage,
            requester,
        } = &mut performance;
        let (constraints, click) = (&chain.constraints, chain.clicks[*index]);
        let is_last = *index + 1 == chain.clicks.len();
        let mut request = None;
        *stage = match *stage {
            Stage::Begin => {
                if std::mem::take(&mut self.was_opened) {
                    self.pause(random(&constraints.start_delay), now);
                }
                Stage::Prepare
            }
            Stage::Prepare if click.container.is_none() => {
                if !self.is_open(view) {
                    self.pause(random(&constraints.start_delay), now);
                }
                Stage::Miss
            }
            Stage::Prepare if self.can_close(view) => {
                self.pause(random(&constraints.close_delay), now);
                Stage::CloseOwn
            }
            Stage::Prepare => Stage::Miss,
            Stage::CloseOwn => {
                request = Some(Request::Run(InventoryCommand::Close));
                Stage::Miss
            }
            Stage::Miss => {
                if *index == 0
                    && random(&constraints.miss_chance) > fastrand::u32(0..100)
                    && click.kind != ClickKind::Throw
                    && self.can_perform(chain, view, now)
                    && let Some(miss) = miss(click, view)
                {
                    self.pause(random(&constraints.click_delay), now);
                    request = Some(Request::Run(InventoryCommand::Click(miss)));
                }
                Stage::MoveCursor
            }
            Stage::MoveCursor => {
                let delay = self.move_cursor(click, chain, view);
                self.pause(delay, now);
                Stage::Click
            }
            Stage::Click => {
                // The delays may outlive the chain, for example when its menu closes.
                let is_possible = if *index == 0 {
                    self.can_perform(chain, view, now)
                } else {
                    chain.clicks.iter().all(|it| it.menu_id() == view.menu.id)
                };
                if !is_possible {
                    self.step = Step::Next;
                    return None;
                }
                let stack = view.menu.stack(click.slot);
                let sent = (!stack.is_empty()).then_some(SentClick {
                    menu_id: click.menu_id(),
                    slot: click.slot,
                    kind: click.kind,
                    stack,
                    was_moving: view.moving,
                });
                request = Some(Request::Run(InventoryCommand::Click(click)));
                Stage::Sent(sent)
            }
            Stage::Sent(sent) => {
                if let Some(sent) = sent {
                    self.clicks.push(sent, now + self.response_time());
                }
                self.pause(random(&constraints.click_delay), now);
                if is_last {
                    request = Some(Request::Performed(*requester));
                }
                Stage::Clicked
            }
            Stage::Clicked if is_last => {
                let delay = random(&constraints.close_delay);
                self.close_delay = self.close_delay.max(delay);
                self.step = Step::Next;
                return None;
            }
            Stage::Clicked => {
                *index += 1;
                Stage::Begin
            }
        };
        self.step = Step::Perform(performance);
        request
    }

    /// Takes the cursor to a slot. Returns how long that takes, which is longer the farther
    /// it is.
    fn move_cursor(&mut self, click: Click, chain: &Chain, view: &InventoryView) -> u32 {
        let Some(slot) = view.menu.slots.get(click.slot) else {
            return 0;
        };
        let constraints = &chain.constraints;
        let (from, delay) = match self.cursor {
            Some(cursor) => (cursor, &constraints.click_delay),
            // Nothing was clicked since opening.
            None => (view.menu.center(), &constraints.start_delay),
        };
        // Somewhere on the slot: nobody hits the middle every time.
        let within = Vec2::new(fastrand::f32(), fastrand::f32()) * 12.0 + 2.0;
        let to = slot.position + within;
        self.cursor = Some(to);
        let slots = from.distance(to) / SLOT_SIZE;
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let millis = (random(delay) as f32 * slots * constraints.slot_multiplier) as u32;
        millis
    }

    /// Whether the player's inventory is open, for the player or the server.
    fn is_open(&self, view: &InventoryView) -> bool {
        view.screen == Screen::Inventory || self.is_open_on_server
    }

    /// Whether the server takes the inventory for open while the player does not see it.
    fn can_close(&self, view: &InventoryView) -> bool {
        view.screen != Screen::Inventory && view.menu.id == OWN_MENU && self.is_open_on_server
    }

    fn can_click_inventory(&self, view: &InventoryView, now: Instant) -> bool {
        view.menu.is_own
            && !view.server_controlled
            && self.container_until.is_none_or(|until| until <= now)
            && !self.clicks.is_reverting(now)
    }

    fn can_perform(&self, chain: &Chain, view: &InventoryView, now: Instant) -> bool {
        chain.constraints.allow(view)
            && chain.clicks.iter().all(|click| {
                let has_free_cursor = view.menu.carried.is_empty()
                    || matches!(click.kind, ClickKind::Pickup | ClickKind::PickupAll);
                has_free_cursor
                    && match click.container {
                        None => self.can_click_inventory(view, now),
                        Some(id) => view.screen == Screen::Container && view.menu.id == id,
                    }
            })
    }

    fn packet(&mut self, packet: InventoryPacket, now: Instant) -> bool {
        let until = now + self.response_time();
        match packet {
            InventoryPacket::Click { menu_id, carried } => {
                self.sent_carried = carried;
                self.is_carried_from_server = false;
                if menu_id == OWN_MENU && !self.is_open_on_server {
                    self.is_open_on_server = true;
                    self.was_opened = true;
                }
            }
            InventoryPacket::Close { menu_id } => {
                self.clicks.keep_only(OWN_MENU);
                // The game says so whenever the screen closes, even if nothing was clicked.
                if menu_id == OWN_MENU && !self.is_open_on_server {
                    return false;
                }
                self.close();
            }
            InventoryPacket::Interact => self.container_until = Some(until),
            InventoryPacket::Opened => {
                self.container_until = None;
                self.close();
            }
            InventoryPacket::Closed => {
                self.clicks.keep_only(OWN_MENU);
                self.close();
            }
            InventoryPacket::Content {
                menu_id,
                stacks,
                carried,
            } => {
                let stack = |slot| Some(stacks.get(slot).copied().unwrap_or_default());
                self.clicks.resync(menu_id, stack, until);
                self.carried(carried);
            }
            InventoryPacket::Slot {
                menu_id,
                slot,
                stack,
            } => {
                if menu_id == OWN_MENU {
                    let stack = |it| (it == slot).then_some(stack);
                    self.clicks.resync(menu_id, stack, until);
                }
            }
            InventoryPacket::Carried(stack) => self.carried(stack),
        }
        true
    }

    fn close(&mut self) {
        self.is_open_on_server = false;
        self.cursor = None;
    }

    fn carried(&mut self, stack: MenuStack) {
        self.is_carried_from_server = !stack.is_empty() && stack != self.sent_carried;
    }
}

/// A click next to the slot instead: on the closest empty one of the container.
fn miss(click: Click, view: &InventoryView) -> Option<Click> {
    click.container?;
    let slots = &view.menu.slots;
    let wanted = slots.get(click.slot).filter(|slot| slot.in_container)?;
    let distance = |slot: usize| slots[slot].position.distance_squared(wanted.position);
    let slot = (0..slots.len())
        .filter(|slot| slots[*slot].in_container && slots[*slot].stack.is_empty())
        .min_by(|left, right| distance(*left).total_cmp(&distance(*right)))?;
    Some(Click {
        slot,
        kind: ClickKind::Pickup,
        ..click
    })
}

fn random(range: &RangeInclusive<u32>) -> u32 {
    fastrand::u32(range.clone())
}
