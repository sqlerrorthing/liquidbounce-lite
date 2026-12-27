//! Handlers send packets, with and without events.

use std::sync::{Arc, Mutex};

use client::event::PacketEvent;
use client::packet::{
    ClientboundSetHeldSlotPacket, Network, Packet, PacketCtx, ServerboundMovePlayerPacket,
    ServerboundPunchPacket, ServerboundSetCarriedItemPacket, TransferOrigin,
};
use client::{Client, Rotation};
use events::{Cancellable, EventBus, EventListener, Subscriber};

/// Does what the game does with the packets of modules.
#[derive(Debug, Clone)]
struct TestNetwork {
    bus: EventBus,
    sent: Arc<Mutex<Vec<Packet>>>,
}

impl Network for TestNetwork {
    fn send(&self, packet: Packet) {
        let event = self.bus.post(PacketEvent {
            origin: TransferOrigin::Outgoing,
            packet,
            cancelled: false,
        });
        if !event.cancelled {
            self.send_silently(event.packet);
        }
    }

    fn send_silently(&self, packet: Packet) {
        self.sent.lock().unwrap().push(packet);
    }
}

/// Answers a slot the server selects with others, and only lets the first slots through.
#[derive(Default)]
struct Slots {
    seen: Vec<Packet>,
}

impl EventListener for Slots {
    fn subscribe(sub: &mut Subscriber<'_, Self>) {
        sub.on::<PacketEvent>(|this, event, cx| {
            this.seen.push(event.packet.clone());
            if event.packet.is::<ClientboundSetHeldSlotPacket>() {
                event.cancel();
                for slot in [1, 7] {
                    cx.send_packet(ServerboundSetCarriedItemPacket { slot });
                    cx.send_packet_silently(ServerboundSetCarriedItemPacket { slot });
                }
            }
            if let Some(packet) = event.packet.get_mut::<ServerboundSetCarriedItemPacket>() {
                packet.slot += 1;
                if packet.slot > 5 {
                    event.cancel();
                }
            }
        });
    }
}

#[test]
fn handlers_send_packets() {
    let client = Client::new();
    let network = TestNetwork {
        bus: client.bus().clone(),
        sent: Arc::default(),
    };
    client.set_network(network.clone());
    let slots = client.bus().register(Slots::default());

    let event = client.bus().post(PacketEvent {
        origin: TransferOrigin::Incoming,
        packet: ClientboundSetHeldSlotPacket { slot: 4 }.into(),
        cancelled: false,
    });
    assert!(event.cancelled);

    let carried = |slot| Packet::from(ServerboundSetCarriedItemPacket { slot });
    let seen = [
        ClientboundSetHeldSlotPacket { slot: 4 }.into(),
        carried(1),
        carried(7),
    ];
    assert_eq!(slots.read().unwrap().seen, seen, "not the silent ones");
    let sent = [carried(2), carried(1), carried(7)];
    assert_eq!(*network.sent.lock().unwrap(), sent, "in order");
}

#[test]
fn the_server_knows_what_is_sent() {
    let client = Client::new();
    client.packet_sent(&ServerboundPunchPacket.into());
    assert_eq!(client.rotations().server(), Rotation::ZERO);

    let rotation = Rotation::new(90.0, 45.0);
    let movement = ServerboundMovePlayerPacket {
        position: None,
        rotation: Some(rotation),
        on_ground: true,
        horizontal_collision: false,
    };
    client.packet_sent(&movement.into());
    assert_eq!(client.rotations().server(), rotation);
}
