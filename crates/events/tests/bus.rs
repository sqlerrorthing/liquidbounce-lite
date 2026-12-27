use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use events::{
    Cancellable, ComputedOn, Ctx, Event, EventBus, EventListener, Handler, Priority, Subscriber,
    defer,
};

#[derive(Event)]
struct Tick;

#[derive(Event, Default)]
struct Packet {
    id: u32,
    #[event(cancel)]
    cancelled: bool,
}

#[derive(Default)]
struct Recorder {
    log: Vec<&'static str>,
    enabled: bool,
}

impl EventListener for Recorder {
    fn running(&self, _: &EventBus) -> bool {
        self.enabled
    }

    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.on_priority::<Tick>(Priority::LOW, |this, _, _| this.log.push("low"));
        sub.handler::<Tick>();
        sub.on_priority::<Tick>(Priority::HIGHEST, |this, _, _| this.log.push("highest"));
        sub.on::<Tick>(|this, _, _| this.log.push("normal"));
    }
}

impl Handler<Tick> for Recorder {
    fn priority(&self) -> Priority {
        Priority::HIGH
    }

    fn handle(&mut self, _: &mut Tick, _: &mut Ctx<'_, Self>) {
        self.log.push("high (trait)");
    }
}

#[test]
fn priorities_and_running() {
    let bus = EventBus::new();
    let rec = bus.register(Recorder::default());
    bus.emit(&mut Tick);
    assert_eq!(rec.with(|r, _| r.log.len()), Some(0), "not running yet");

    rec.with(|r, _| r.enabled = true);
    bus.emit(&mut Tick);
    assert_eq!(
        rec.with(|r, _| r.log.clone()).unwrap(),
        ["highest", "high (trait)", "normal", "low"]
    );

    rec.unregister();
    assert!(!bus.has_hooks::<Tick>());
}

#[derive(Default)]
struct Counter {
    count: u32,
}

impl EventListener for Counter {}

#[test]
fn once_until_repeated() {
    let bus = EventBus::new();
    let counter = bus.register(Counter::default());
    counter.with(|_, cx| {
        cx.once::<Tick>(|this, _, _| this.count += 1);
        cx.repeated::<Tick>(3, |this, _, _| this.count += 10);
        cx.until::<Packet>(|this, packet, _| {
            this.count += 100;
            packet.id == 7
        });
    });
    for _ in 0..5 {
        bus.emit(&mut Tick);
    }
    assert_eq!(counter.with(|c, _| c.count), Some(31));

    bus.post(Packet {
        id: 1,
        ..Default::default()
    });
    bus.post(Packet {
        id: 7,
        ..Default::default()
    });
    bus.post(Packet {
        id: 7,
        ..Default::default()
    });
    assert_eq!(counter.with(|c, _| c.count), Some(231));
    assert!(!bus.has_hooks::<Tick>());
    assert!(!bus.has_hooks::<Packet>());
}

#[test]
fn transient_hooks_are_removed() {
    let bus = EventBus::new();
    let counter = bus.register(Counter::default());
    counter.with(|_, cx| cx.on::<Tick>(|this, _, _| this.count += 1));
    bus.emit(&mut Tick);
    bus.remove_transient(counter.id());
    bus.emit(&mut Tick);
    assert_eq!(counter.with(|c, _| c.count), Some(1));
}

struct Canceller;

impl EventListener for Canceller {
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.on::<Packet>(|_, packet, _| {
            if packet.id == 0 {
                packet.cancel();
            }
        });
    }
}

#[test]
fn cancellable() {
    let bus = EventBus::new();
    let _c = bus.register(Canceller);
    assert!(bus.post(Packet::default()).is_cancelled());
    assert!(
        !bus.post(Packet {
            id: 3,
            cancelled: false
        })
        .is_cancelled()
    );
}

/// A child listener that only runs while the parent's `speed` group is enabled.
#[derive(Default)]
struct Speed {
    enabled: bool,
    ticks: u32,
}

struct Module {
    enabled: bool,
    speed: Speed,
    timer: ComputedOn<Tick, u32>,
}

impl EventListener for Module {
    fn running(&self, _: &EventBus) -> bool {
        self.enabled
    }

    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.child(
            |m| Some(&mut m.speed),
            |s, _| s.enabled,
            |sub| {
                sub.on::<Tick>(|speed, _, _| speed.ticks += 1);
            },
        );
        sub.child(|m| Some(&mut m.timer), |_, _| true, ComputedOn::subscribe);
    }
}

#[test]
fn nested_listeners_follow_parents() {
    let bus = EventBus::new();
    let module = bus.register(Module {
        enabled: false,
        speed: Speed::default(),
        timer: ComputedOn::new(0, |_, t| *t += 1),
    });
    bus.emit(&mut Tick);
    module.with(|m, _| m.enabled = true);
    bus.emit(&mut Tick);
    module.with(|m, _| m.speed.enabled = true);
    bus.emit(&mut Tick);
    bus.emit(&mut Tick);
    assert_eq!(module.with(|m, _| (m.speed.ticks, *m.timer)), Some((2, 3)));
}

struct Echo {
    seen: u32,
}

impl EventListener for Echo {
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.on::<Tick>(|this, _, cx| {
            this.seen += 1;
            // Re-entrant: this listener is skipped instead of deadlocking.
            cx.emit(&mut Tick);
        });
    }
}

#[test]
fn reentrant_emit_skips_locked_listener() {
    let bus = EventBus::new();
    let echo = bus.register(Echo { seen: 0 });
    bus.emit(&mut Tick);
    assert_eq!(echo.with(|e, _| e.seen), Some(1));
}

#[test]
fn defer_runs_after_handlers() {
    let bus = EventBus::new();
    let counter = bus.register(Counter::default());
    let hits = Arc::new(AtomicUsize::new(0));
    let (c2, h2) = (counter.clone(), hits.clone());
    counter.with(move |_, cx| {
        cx.on::<Tick>(move |_, _, _| {
            let (c3, h3) = (c2.clone(), h2.clone());
            // Locked right now, so `with` would return None; defer it instead.
            assert!(c2.with(|_, _| ()).is_none());
            defer(move || {
                c3.with(|c, _| c.count += 1)
                    .expect("unlocked after the handler");
                h3.fetch_add(1, Ordering::SeqCst);
            });
        });
    });
    bus.emit(&mut Tick);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(counter.with(|c, _| c.count), Some(1));
}

#[test]
fn dropped_listener_hooks_disappear() {
    let bus = EventBus::new();
    let rec = bus.register(Recorder {
        enabled: true,
        ..Default::default()
    });
    drop(rec);
    bus.emit(&mut Tick);
    assert!(!bus.has_hooks::<Tick>());
}

#[test]
fn panicking_handler_does_not_stop_others() {
    struct Boom;
    impl EventListener for Boom {
        fn subscribe(sub: &mut Subscriber<'_, Self>) {
            sub.on_priority::<Tick>(Priority::HIGH, |_, _, _| panic!("boom"));
        }
    }
    let bus = EventBus::new();
    let _boom = bus.register(Boom);
    let counter = bus.register(Counter::default());
    counter.with(|_, cx| cx.on::<Tick>(|c, _, _| c.count += 1));
    bus.emit(&mut Tick);
    assert_eq!(counter.with(|c, _| c.count), Some(1));
}

#[derive(Default)]
struct Timer {
    log: Vec<String>,
    running: bool,
}

impl EventListener for Timer {
    fn running(&self, _: &EventBus) -> bool {
        self.running
    }
}

#[test]
fn after_and_every_count_events() {
    let bus = EventBus::new();
    let timer = bus.register(Timer {
        running: true,
        ..Timer::default()
    });
    timer.with(|_, cx| {
        cx.after::<Tick>(3, |this, _| this.log.push("after".into()));
        cx.every::<Tick>(2, |this, _| this.log.push("every".into()));
    });
    for _ in 0..4 {
        bus.emit(&mut Tick);
    }
    assert_eq!(
        timer.with(|t, _| t.log.clone()).unwrap(),
        ["every", "after", "every"]
    );
}

#[test]
fn sequences_wait_for_events() {
    let bus = EventBus::new();
    let timer = bus.register(Timer {
        running: true,
        ..Timer::default()
    });
    timer.with(|_, cx| {
        cx.sequence(|seq| async move {
            seq.with(|this, _| this.log.push("start".into()));
            seq.wait::<Tick>(2).await;
            seq.with(|this, _| this.log.push("waited".into()));
            let id = seq.event::<Packet, _>(|p| (p.id > 1).then_some(p.id)).await;
            seq.with(|this, _| this.log.push(format!("packet {id}")));
            seq.until::<Tick>(|this| this.log.len() > 4).await;
            seq.with(|this, _| this.log.push("done".into()));
        });
        // Not started before the current handler returns.
    });
    assert_eq!(timer.with(|t, _| t.log.clone()).unwrap(), ["start"]);
    bus.emit(&mut Tick);
    bus.emit(&mut Packet {
        id: 5,
        ..Default::default()
    });
    bus.emit(&mut Tick);
    assert_eq!(timer.with(|t, _| t.log.len()).unwrap(), 2);
    bus.emit(&mut Packet::default());
    bus.emit(&mut Packet {
        id: 7,
        ..Default::default()
    });
    assert_eq!(
        timer.with(|t, _| t.log.clone()).unwrap(),
        ["start", "waited", "packet 7"]
    );
    // Paused while the listener is not running.
    timer.with(|t, _| t.running = false);
    bus.emit(&mut Tick);
    timer.with(|t, _| {
        t.running = true;
        t.log.push("x".into());
        t.log.push("y".into());
    });
    bus.emit(&mut Tick);
    assert_eq!(
        timer.with(|t, _| t.log.last().cloned()).unwrap().unwrap(),
        "done"
    );
}

#[test]
fn removing_transient_hooks_stops_sequences() {
    let bus = EventBus::new();
    let timer = bus.register(Timer {
        running: true,
        ..Timer::default()
    });
    timer.with(|_, cx| {
        cx.sequence(|seq| async move {
            loop {
                seq.next::<Tick>().await;
                seq.with(|this, _| this.log.push("tick".into()));
            }
        });
    });
    bus.emit(&mut Tick);
    bus.remove_transient(timer.id());
    bus.emit(&mut Tick);
    assert_eq!(timer.with(|t, _| t.log.len()).unwrap(), 1);
    assert!(!bus.has_hooks::<Tick>());
}

#[test]
fn nested_guards_on_one_thread_return_none() {
    let bus = EventBus::new();
    let timer = bus.register(Timer {
        running: true,
        ..Timer::default()
    });
    {
        let _read = timer.read().unwrap();
        assert!(timer.read().is_none(), "read inside read");
        assert!(timer.write().is_none(), "write inside read");
        assert!(timer.with(|_, _| ()).is_none());
    }
    {
        let _write = timer.write().unwrap();
        assert!(timer.read().is_none(), "read inside write");
        assert!(timer.write().is_none(), "write inside write");
    }
    let inner = timer.clone();
    timer.with(|_, cx| {
        cx.on::<Tick>(move |this, _, _| {
            // Inside a handler the listener is held for writing.
            assert!(inner.read().is_none() && inner.write().is_none());
            this.log.push("tick".into());
        });
    });
    bus.emit(&mut Tick);
    assert_eq!(timer.read().unwrap().log, ["tick"]);
}

#[test]
fn shared_values_belong_to_their_bus() {
    #[derive(Clone, Default)]
    struct Counter(Arc<AtomicUsize>);

    let bus = EventBus::new();
    bus.shared::<Counter>().0.fetch_add(1, Ordering::Relaxed);
    let clone = bus.clone();
    assert_eq!(clone.shared::<Counter>().0.load(Ordering::Relaxed), 1);
    let other = EventBus::new();
    assert_eq!(other.shared::<Counter>().0.load(Ordering::Relaxed), 0);
}
