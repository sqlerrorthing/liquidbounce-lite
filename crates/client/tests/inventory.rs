//! Clicking in the inventory, against a game that has one.

use std::time::{Duration, Instant};

use client::event::GameTickEvent;
use client::inventory::{
    Click, ClickKind, HotbarSwap, InventoryCommand, InventoryPacket, InventoryView, Menu, MenuSlot,
    MenuStack,
};
use client::modules::client::Inventory;
use client::{Client, MovementKeys, Vec2};
use events::Registration;

const DIRT: MenuStack = MenuStack { item: 1, count: 64 };
const PICKAXE: MenuStack = MenuStack { item: 2, count: 1 };
/// The slot of the pickaxe in the inventory, and in the menu that of the hotbar.
const FROM: usize = 20;
const TO: usize = 36;

/// A tick is 50 ms, a frame 10 ms.
struct Game {
    client: Client,
    swap: Registration<HotbarSwap>,
    view: InventoryView,
    start: Instant,
    millis: u64,
    /// When something was done.
    log: Vec<(u64, InventoryCommand)>,
}

impl Game {
    /// The hotbar is full, and the pickaxe is in the inventory.
    fn new() -> Self {
        let client = Client::new();
        let mut swap = HotbarSwap::default();
        swap.constraints.start_delay = 30..=30;
        swap.constraints.click_delay = 70..=70;
        swap.constraints.close_delay = 40..=40;
        swap.constraints.slot_multiplier = 0.0;
        let slot = |slot| MenuSlot {
            position: Vec2::ZERO,
            stack: match slot {
                FROM => PICKAXE,
                36..45 => DIRT,
                _ => MenuStack::default(),
            },
            in_container: false,
        };
        let menu = Menu {
            is_own: true,
            slots: (0..46).map(slot).collect(),
            ..Menu::default()
        };
        Self {
            swap: client.bus().register(swap),
            client,
            view: InventoryView {
                menu,
                ..InventoryView::default()
            },
            start: Instant::now(),
            millis: 0,
            log: Vec::new(),
        }
    }

    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.millis)
    }

    fn packet(&self, packet: InventoryPacket) -> bool {
        self.client.inventory().packet(packet, self.now())
    }

    /// The server says what is in the slot of the pickaxe.
    fn answer(&self, stack: MenuStack) {
        self.packet(InventoryPacket::Slot {
            menu_id: 0,
            slot: FROM,
            stack,
        });
    }

    fn request(&self) {
        self.swap.write().unwrap().request(FROM, 2);
    }

    fn run(&mut self, millis: u64) {
        let settings = self.client.modules().get::<Inventory>().unwrap();
        let settings = settings.read().unwrap().settings();
        let end = self.millis + millis;
        while self.millis < end {
            if self.millis.is_multiple_of(50) {
                self.client.start_tick();
                self.client.bus().post(GameTickEvent {
                    player: None,
                    keys: MovementKeys::default(),
                });
            }
            let (manager, now) = (self.client.inventory(), self.now());
            while manager.is_due(now)
                && let Some(command) =
                    manager.run(self.client.bus(), settings, self.view.clone(), now)
            {
                self.log.push((self.millis, command));
                match command {
                    InventoryCommand::Click(click) => self.click(click),
                    InventoryCommand::Close => {
                        assert!(self.packet(InventoryPacket::Close { menu_id: 0 }));
                    }
                }
            }
            self.millis += 10;
        }
    }

    fn click(&mut self, click: Click) {
        let ClickKind::Swap { hotbar } = click.kind else {
            panic!("another click: {click:?}");
        };
        let slots = &mut self.view.menu.slots;
        let stack = slots[click.slot].stack;
        slots[click.slot].stack = std::mem::replace(&mut slots[TO + hotbar].stack, stack);
        self.packet(InventoryPacket::Click {
            menu_id: 0,
            carried: MenuStack::default(),
        });
    }
}

const SWAP: InventoryCommand = InventoryCommand::Click(Click {
    container: None,
    slot: FROM,
    kind: ClickKind::Swap { hotbar: 0 },
});

#[test]
fn swaps_and_puts_back() {
    let mut game = Game::new();
    assert!(!game.packet(InventoryPacket::Close { menu_id: 0 }));
    game.request();
    game.run(100);
    // The start delay is over between two ticks.
    assert_eq!(game.log, [(30, SWAP)]);
    assert_eq!(game.view.menu.slots[TO].stack, PICKAXE);

    // The third tick that the pickaxe is not needed is at 150. The inventory is closed
    // since 140: 70 ms after the click and 40 ms after that. The next click has the start
    // delay twice, as the server took the first one for opening the inventory.
    game.run(500);
    let close = InventoryCommand::Close;
    assert_eq!(game.log[1..], [(140, close), (210, SWAP), (320, close)]);
    assert_eq!(game.view.menu.slots[FROM].stack, PICKAXE);
}

#[test]
fn waits_for_the_server() {
    let mut game = Game::new();
    game.run(10);
    game.packet(InventoryPacket::Interact);
    game.request();
    game.run(390);
    assert_eq!(game.log, [], "a container may open");
    game.run(100);
    assert_eq!(game.log.len(), 1);
}

#[test]
fn notices_rejected_clicks() {
    let mut game = Game::new();
    let manager = game.client.inventory();
    for rejections in 0..3 {
        assert!(!manager.is_locked(PICKAXE), "{rejections}");
        let clicks = game.log.len();
        game.request();
        while game.log.len() == clicks {
            game.run(10);
        }
        // Takes it back once, and rejects the click the next time.
        for stack in [PICKAXE, DIRT] {
            game.answer(stack);
        }
        game.view.menu.slots.swap(FROM, TO);
        game.swap.write().unwrap().reset();
        game.run(1000);
        assert!(!manager.is_locked(PICKAXE));

        game.request();
        let clicks = game.log.len();
        while !game.log[clicks..].iter().any(|(_, it)| *it == SWAP) {
            game.run(10);
        }
        game.answer(PICKAXE);
        game.view.menu.slots.swap(FROM, TO);
        game.swap.write().unwrap().reset();
        game.run(1000);
    }
    assert!(manager.is_locked(PICKAXE));
    assert!(!manager.is_locked(DIRT));
}
