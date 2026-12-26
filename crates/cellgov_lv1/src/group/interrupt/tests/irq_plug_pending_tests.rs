//! Hypercall 12 on a port or an irq outlet that holds a pending event.

use super::*;
use crate::group::interrupt::bitmap::StatusShadowWrite;
use crate::group::interrupt::pause::PausedThread;
use crate::IrqStateBitmapRegistration;
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::GuestTicks;

/// The logical PPE id of the 4.93 GameOS partition.
const PPE_ID: u64 = 1;

/// The id of the unconnected port or outlet.
const OBJECT_ID: u64 = 3;

/// The bitmap of thread 0, 8-byte aligned in the real mode region.
const THREAD_0_BITMAP: u64 = 0x0036_9140;

/// Plug 70 is bit 63 - 6 of status doubleword 1
/// [OFW-4.93 lv1 a:0x2C65C8-0x2C65F4].
const PLUG: u8 = 70;
const PLUG_BIT: u64 = 0x0200_0000_0000_0000;

/// The bit of plug 64, which the shadow holds before the call.
const OTHER_BIT: u64 = 0x8000_0000_0000_0000;

fn thread_0() -> IrqStateBitmapKey {
    IrqStateBitmapKey {
        ppe_id: PPE_ID,
        thread: 0,
    }
}

/// The connect of [`OBJECT_ID`] to [`PLUG`] of thread 0, from `caller`.
fn request(caller: u8) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..5].copy_from_slice(&[PPE_ID, 0, u64::from(PLUG), OBJECT_ID, 0]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONNECT_IRQ_PLUG_EXT,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(caller),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

/// The ports with [`OBJECT_ID`] as an outlet or a port, and its pending
/// event.
fn pending(outlet: bool) -> EventReceivePortState {
    let mut ports = EventReceivePortState::default();
    let object = EventReceivePort::new(OBJECT_ID);
    if outlet {
        ports.construct_outlet(object);
    } else {
        ports.construct(object);
    }
    ports.set_pending(OBJECT_ID);
    ports
}

/// The disposition of `r` against `ports`. Thread 0 is paused when
/// `is_paused` is set, and its shadow holds [`OTHER_BIT`]. For a `mask` of
/// `Some`, thread 0 holds a bitmap with that value in mask doubleword 1.
fn connect(
    r: &HypercallRequest,
    ports: &EventReceivePortState,
    is_paused: bool,
    mask: Option<u64>,
) -> HypercallDisposition {
    let mut storage = GuestMemory::new(0x0037_0000);
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.write_shadow(StatusShadowWrite {
        key: thread_0(),
        index: 1,
        value: OTHER_BIT,
    });
    if let Some(mask) = mask {
        bitmaps.register(IrqStateBitmapRegistration {
            key: thread_0(),
            lpar_address: THREAD_0_BITMAP,
        });
        let address = GuestAddr::new(THREAD_0_BITMAP + IRQ_MASK_OFFSET + 8);
        let range = ByteRange::new(address, 8).expect("the mask doubleword");
        storage
            .apply_commit(range, &mask.to_be_bytes())
            .expect("the mask write");
    }
    let mut paused = PausedThreadState::default();
    if is_paused {
        paused.pause(PausedThread {
            thread: 0,
            decrementer_wakes: true,
            decrementer_expiry: None,
        });
    }
    connect_plug(
        r,
        Some("4.93"),
        &PlugState {
            spaces: &AddressSpaceState::default(),
            spes: &LogicalSpeState::default(),
            bitmaps: &bitmaps,
            ports,
            storage: &storage,
        },
        &paused,
    )
}

#[test]
fn a_connect_of_a_pending_port_or_outlet_raises_the_plug_s_bit() {
    // A pending port raises the plug's bit. The raise wakes a paused thread
    // whose mask holds the bit, and signals a thread other than the caller.
    // lv1 also signals a paused thread, but the model's answer carries the
    // signal only for a running thread.
    // The wake: [OFW-4.93 lv1 a:0x2C6680-0x2C669C].
    // Facts: `lv1.interrupt.connect_step.10`, `lv1.interrupt.raise_function.5`,
    // `lv1.interrupt.raise_function.6`,
    // `lv1.did_update_interrupt_mask.raise_also_signals_a_paused_thread`.
    let woken = InterruptChange::ThreadWoken(0);
    let signalled = InterruptChange::ThreadSignalled(0);
    for (caller, is_paused, mask, thread_change) in [
        (0, false, PLUG_BIT, None),
        (1, false, PLUG_BIT, Some(signalled)),
        (1, true, !PLUG_BIT, None),
        (1, true, PLUG_BIT, Some(woken)),
    ] {
        for outlet in [false, true] {
            let r = request(caller);
            let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
            let status = GuestAddr::new(THREAD_0_BITMAP + 8);
            expected.effects.push(Effect::SharedWriteIntent {
                range: ByteRange::new(status, 8).expect("the status doubleword"),
                bytes: WritePayload::new((OTHER_BIT | PLUG_BIT).to_be_bytes().to_vec()),
                source: r.unit,
                source_time: r.tick,
            });
            expected.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
                key: thread_0(),
                index: 1,
                value: OTHER_BIT | PLUG_BIT,
            }));
            if let Some(change) = thread_change {
                expected.push_change(change);
            }
            let connected = EventReceivePort {
                id: OBJECT_ID,
                connection: Some(thread_0()),
                plug: PLUG,
            };
            expected.push_change(if outlet {
                InterruptChange::OutletPlugConnect(connected)
            } else {
                InterruptChange::PlugConnect(connected)
            });
            assert_eq!(
                connect(&r, &pending(outlet), is_paused, Some(mask)),
                HypercallDisposition::Answered(expected),
                "caller {caller}, paused {is_paused}, mask {mask:#x}, outlet {outlet}"
            );
        }
    }
}

#[test]
fn a_connect_of_a_pending_port_on_a_thread_with_no_bitmap_is_a_refusal() {
    let r = request(0);
    assert_eq!(
        connect(&r, &pending(false), false, None),
        refuse(
            &r,
            "an event on a plug of a thread that registered no interrupt state bitmap"
        )
    );
}
