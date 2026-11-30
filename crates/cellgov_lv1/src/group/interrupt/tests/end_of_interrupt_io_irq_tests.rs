//! The end of interrupt on an outlet that `construct_io_irq_outlet` bound
//! to a device interrupt. Its node raises the outlet again while the
//! device's request line is high: lv1 polls the controller after the end
//! of interrupt and raises the outlet again while the device requests
//! [OFW-4.93 lv1 a:0x2C0E0C-0x2C0E18] [OFW-4.93 lv1 a:0x2C09C8-0x2C09EC]
//! [OFW-4.93 lv1 a:0x2C0CBC-0x2C0CF4].

use cellgov_mem::{DmaView, Line, RegisterStore, RegisterWord};

use super::*;
use crate::{DeviceLines, IoIrqBinding};

/// The 4.93 row of interrupt 16 gives outlet 30 (`GAME_OS_IO_IRQ_OUTLETS`).
const INTERRUPT: u64 = 16;
const OUTLET: u64 = 30;

/// A device register page past the real memory of [`storage`].
const DEVICE: u64 = 0x0100_0000;

fn no_store(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// The line of a one-word register file: the state of bit 0.
fn bit_0(words: &[RegisterWord]) -> Line {
    match words {
        [word] if word.known & 1 == 0 => Line::Unknown,
        [word] if word.value & 1 == 1 => Line::High,
        _ => Line::Low,
    }
}

/// Storage with a one-word register file at [`DEVICE`] that holds `word`.
fn device_storage(word: RegisterWord) -> GuestMemory {
    let mut storage = storage(0);
    storage
        .declare_unmodelled(DEVICE, 0x1000)
        .expect("the device page");
    storage
        .declare_registers_with_line(&[(DEVICE, word)], 0, no_store, None, bit_0)
        .expect("the register file");
    storage
}

/// [`OUTLET`] pending on [`PLUG`] of thread 1 and bound to [`INTERRUPT`].
fn bound_outlet() -> InterruptGroupState {
    let mut state = interrupt(OUTLET, true, true, PLUG_BIT);
    state.apply(InterruptChange::OutletBound(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    }));
    state
}

fn routed() -> DeviceLines {
    let mut lines = DeviceLines::default();
    lines.route(DEVICE, INTERRUPT);
    lines
}

fn end_device(storage: &GuestMemory, lines: &DeviceLines) -> HypercallDisposition {
    end_of_interrupt(
        &eoi(PPE, 1, 9),
        Some("4.93"),
        &EndState {
            interrupt: &bound_outlet(),
            uart: &UartState::default(),
            storage,
            lines,
        },
    )
}

#[test]
fn a_known_low_line_leaves_the_outlet_cleared() {
    let storage = device_storage(RegisterWord { value: 0, known: 1 });
    assert_eq!(
        end_device(&storage, &routed()),
        HypercallDisposition::Answered(cleared(OUTLET, 0))
    );
}

#[test]
fn a_known_high_line_raises_the_outlet_s_plug_again() {
    let storage = device_storage(RegisterWord { value: 1, known: 1 });
    let mut expected = cleared(OUTLET, 0);
    expected.push_change(InterruptChange::EventPending(OUTLET));
    expected.effects.push(write(THREAD_1_BITMAP, PLUG_BIT));
    expected.push_change(shadow(PLUG_BIT));
    assert_eq!(
        end_device(&storage, &routed()),
        HypercallDisposition::Answered(expected)
    );
}

#[test]
fn an_unknown_line_is_a_refusal() {
    let storage = device_storage(RegisterWord::UNKNOWN);
    assert_eq!(
        end_device(&storage, &routed()),
        refused(
            &eoi(PPE, 1, 9),
            "an end of interrupt on an irq outlet whose device's request line is unknown"
        )
    );
}

/// The hypervisor gives hypercall 30 the lines that the run routed.
#[test]
fn the_hypervisor_s_end_of_interrupt_reads_its_routed_line() {
    let storage = device_storage(RegisterWord { value: 1, known: 1 });
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.route_device_line(DEVICE, INTERRUPT);
    let state = bound_outlet();
    let changes = [
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key: thread_1(),
            lpar_address: THREAD_1_BITMAP,
        }),
        InterruptChange::OutletConstructed(EventReceivePort::new(OUTLET)),
        InterruptChange::OutletBound(IoIrqBinding {
            interrupt: INTERRUPT,
            outlet: OUTLET,
        }),
        InterruptChange::OutletPlugConnect(*state.ports().outlet(OUTLET).expect("the outlet")),
        InterruptChange::EventPending(OUTLET),
        shadow(PLUG_BIT),
    ];
    for change in changes {
        hv.apply_change_unchecked(change.into());
    }
    let answer = dispatch(&mut hv, &eoi(PPE, 1, 9), &storage);
    assert_eq!(answer.r3, 0);
    assert!(hv.event_receive_ports().is_pending(OUTLET));
    assert_eq!(hv.irq_state_bitmaps().shadow(thread_1())[0], PLUG_BIT);
}

/// The node is the one of the outlet on the plug, so the binding of
/// another outlet to a device whose line is high gives no event.
#[test]
fn an_outlet_that_no_call_bound_stays_a_refusal_beside_a_bound_outlet() {
    let storage = device_storage(RegisterWord { value: 1, known: 1 });
    let mut state = interrupt(SPE_OUTLET, true, true, PLUG_BIT);
    state.apply(InterruptChange::OutletBound(IoIrqBinding {
        interrupt: INTERRUPT,
        outlet: OUTLET,
    }));
    assert_eq!(
        end_of_interrupt(
            &eoi(PPE, 1, 9),
            Some("4.93"),
            &EndState {
                interrupt: &state,
                uart: &UartState::default(),
                storage: &storage,
                lines: &routed(),
            },
        ),
        refused(
            &eoi(PPE, 1, 9),
            "an end of interrupt on an irq outlet of a logical SPE, whose node list lv1 runs"
        )
    );
}

#[test]
fn a_bound_outlet_with_no_routed_line_is_a_refusal() {
    let storage = device_storage(RegisterWord { value: 0, known: 1 });
    assert_eq!(
        end_device(&storage, &DeviceLines::default()),
        refused(
            &eoi(PPE, 1, 9),
            "an end of interrupt on an irq outlet whose device line the run does not route"
        )
    );
}
