//! The raise of a plug whose bit the status shadow already holds.

use super::*;

/// The shadow bit of a plug other than [`PLUG`]: plug 10, the next bit down.
const OTHER_BIT: u64 = 1 << 53;

fn with_shadow(thread: u8, value: u64) -> IrqStateBitmapState {
    let mut bitmaps = registered(thread);
    bitmaps.write_shadow(StatusShadowWrite {
        key: key(thread),
        index: 0,
        value,
    });
    bitmaps
}

#[test]
fn a_raise_of_a_bit_the_shadow_holds_changes_nothing() {
    // The raise changes nothing for a bit that the shadow holds
    // [OFW-4.93 lv1 a:0x2C65F8-0x2C661C]. The thread is running and is not the
    // caller, yet the raise writes no doubleword and sends no signal.
    let bitmaps = with_shadow(1, PLUG_BIT);
    let ports = EventReceivePortState::default();
    let paused = PausedThreadState::default();
    let storage = storage(0, PLUG_BIT);
    let state = RaiseState {
        bitmaps: &bitmaps,
        ports: &ports,
        paused: &paused,
        storage: &storage,
    };
    let mut answer = empty();
    assert_eq!(
        raise((&request(0)).into(), &state, key(1), PLUG, &mut answer),
        Ok(())
    );
    assert_eq!(answer, empty());
}

#[test]
fn a_raise_of_a_bit_the_shadow_lacks_keeps_the_bits_it_holds() {
    let bitmaps = with_shadow(0, OTHER_BIT);
    let ports = EventReceivePortState::default();
    let paused = PausedThreadState::default();
    let storage = storage(0, PLUG_BIT);
    let state = RaiseState {
        bitmaps: &bitmaps,
        ports: &ports,
        paused: &paused,
        storage: &storage,
    };
    let mut answer = empty();
    assert_eq!(
        raise((&request(0)).into(), &state, key(0), PLUG, &mut answer),
        Ok(())
    );
    let mut expected = empty();
    expected.effects.push(Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(BITMAP), 8).expect("the status doubleword"),
        bytes: WritePayload::new((OTHER_BIT | PLUG_BIT).to_be_bytes().to_vec()),
        source: UnitId::new(1),
        source_time: GuestTicks::ZERO,
    });
    expected.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key: key(0),
        index: 0,
        value: OTHER_BIT | PLUG_BIT,
    }));
    assert_eq!(answer, expected);
}

#[test]
fn an_event_on_a_port_whose_plug_bit_the_shadow_holds_only_sets_the_pending_byte() {
    // The event function sets the pending byte before it raises
    // [OFW-4.93 lv1 a:0x2DF87C], so an event on a connected port whose plug bit
    // the shadow holds sets the pending byte and changes nothing else.
    let bitmaps = with_shadow(1, PLUG_BIT);
    let mut ports = EventReceivePortState::default();
    ports.construct(EventReceivePort::new(PORT));
    ports.connect(EventReceivePort {
        id: PORT,
        connection: Some(key(1)),
        plug: PLUG,
    });
    let paused = PausedThreadState::default();
    let storage = storage(0, PLUG_BIT);
    let state = RaiseState {
        bitmaps: &bitmaps,
        ports: &ports,
        paused: &paused,
        storage: &storage,
    };
    let mut answer = empty();
    assert_eq!(
        event((&request(0)).into(), &state, PORT, &mut answer),
        Ok(())
    );
    let mut expected = empty();
    expected.push_change(InterruptChange::EventPending(PORT));
    assert_eq!(answer, expected);
}
