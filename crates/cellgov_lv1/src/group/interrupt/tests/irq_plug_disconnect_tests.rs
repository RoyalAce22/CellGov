use super::*;
use crate::group::interrupt::bitmap::StatusShadowWrite;
use crate::Hypervisor;
use crate::IrqStateBitmapRegistration;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{
    CONFIGURE_IRQ_STATE_BITMAP, CONNECT_IRQ_PLUG_EXT, CONSTRUCT_EVENT_RECEIVE_PORT,
    DISCONNECT_IRQ_PLUG_EXT,
};
use cellgov_time::GuestTicks;

/// The port id of the 4.93 kernel's first port.
const FIRST_PORT_ID: u64 = 3;

/// The `sc` of the kernel's first port call
/// [OFW-4.93 lv2_kernel a:0x8000000000007d8c].
const RECORD_SC: u64 = 0x8000_0000_0000_7d8c;

/// The bitmap of kernel thread 0 under firmware 4.93: +0x1C0 of its
/// record, which the console capture `lv2_logical_ppe_record` places at
/// 0x8000000000368f80.
const THREAD_0_BITMAP: u64 = 0x0036_9140;

const KEY: IrqStateBitmapKey = IrqStateBitmapKey {
    ppe_id: 1,
    thread: 0,
};

fn storage() -> GuestMemory {
    GuestMemory::new(0x0037_0000)
}

fn call(number: u64, args: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..args.len()].copy_from_slice(args);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: 0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

/// A 4.93 hypervisor after the kernel's thread 0 calls 11 and 18, and a
/// connect of the first port to plug 9 of thread 0.
fn connected() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.hold_boot_address_space();
    hv.set_firmware("4.93");
    let port = HypercallRequest {
        pc: RECORD_SC,
        ..call(CONSTRUCT_EVENT_RECEIVE_PORT, &[])
    };
    for setup in [
        call(CONFIGURE_IRQ_STATE_BITMAP, &[1, 0, THREAD_0_BITMAP]),
        port,
        call(CONNECT_IRQ_PLUG_EXT, &[1, 0, 9, FIRST_PORT_ID, 0]),
    ] {
        assert!(
            matches!(
                hv.dispatch_with(&setup, &storage()),
                HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. })
            ),
            "hypercall {}: {:?}",
            setup.number,
            hv.refusal()
        );
    }
    hv
}

fn disconnect(hv: &mut Hypervisor, args: &[u64]) -> HypercallDisposition {
    hv.dispatch_with(&call(DISCONNECT_IRQ_PLUG_EXT, args), &storage())
}

/// The r3 of an answer with r4 to r10 cleared, or `None` for another
/// disposition.
fn lv1_r3(disposition: &HypercallDisposition) -> Option<u64> {
    match disposition {
        HypercallDisposition::Answered(answer) if answer.outputs() == Some([0; 7]) => {
            Some(answer.r3)
        }
        _ => None,
    }
}

#[test]
fn the_hypervisor_disconnects_the_port_on_the_plug_keeps_its_plug_and_hashes_it() {
    let mut hv = connected();
    let before = hv.sync_term();
    assert_eq!(lv1_r3(&disconnect(&mut hv, &[1, 0, 9])), Some(0));
    assert_eq!(
        hv.event_receive_ports().port(FIRST_PORT_ID),
        Some(&EventReceivePort {
            id: FIRST_PORT_ID,
            connection: None,
            plug: 9,
        })
    );
    assert_eq!(hv.event_receive_ports().port_on_plug(KEY, 9), None);
    assert_ne!(hv.sync_term(), before);
    assert_eq!(hv.refusal(), None);
}

#[test]
fn a_disconnected_port_reconnects_to_another_plug_and_the_old_plug_is_free() {
    let mut hv = connected();
    assert_eq!(lv1_r3(&disconnect(&mut hv, &[1, 0, 9])), Some(0));
    assert_eq!(
        lv1_r3(&disconnect(&mut hv, &[1, 0, 9])),
        Some(IRQ_PLUG_FREE_R3)
    );
    let reconnect = call(CONNECT_IRQ_PLUG_EXT, &[1, 0, 4, FIRST_PORT_ID, 0]);
    assert_eq!(lv1_r3(&hv.dispatch_with(&reconnect, &storage())), Some(0));
    assert_eq!(
        hv.event_receive_ports().port_on_plug(KEY, 4).map(|p| p.id),
        Some(FIRST_PORT_ID)
    );
}

#[test]
fn a_free_plug_gets_wrong_state_with_r5_marked_and_changes_nothing() {
    let mut hv = connected();
    let before = hv.sync_term();
    for plug in [0, 8, 10, 255] {
        assert_eq!(
            lv1_r3(&disconnect(&mut hv, &[1, 0, plug])),
            Some(IRQ_PLUG_FREE_R3),
            "plug {plug}"
        );
    }
    let other_thread = disconnect(&mut hv, &[1, 1, 9]);
    assert_eq!(lv1_r3(&other_thread), Some(IRQ_PLUG_FREE_R3));
    assert_eq!(hv.sync_term(), before);
}

#[test]
fn the_checks_run_in_lv1s_order_and_each_failure_changes_nothing() {
    // lv1 checks r3, then r4, then r5
    // [OFW-4.93 lv1 a:0x2E9D0C-0x2E9D14] [OFW-4.93 lv1 a:0x2E9D18-0x2E9D24]
    // [OFW-4.93 lv1 a:0x2E9D28-0x2E9D2C]; a value above 8 bits fails its
    // check, as in the connect call.
    let mut hv = connected();
    let before = hv.sync_term();
    for (args, r3) in [
        ([2, 0, 9], IRQ_PLUG_PPE_ID_R3),
        ([2, 2, 256], IRQ_PLUG_PPE_ID_R3),
        ([1, 2, 9], IRQ_PLUG_THREAD_R3),
        ([1, 1 << 32, 9], IRQ_PLUG_THREAD_R3),
        ([1, 2, 256], IRQ_PLUG_THREAD_R3),
        ([1, 0, 256], IRQ_PLUG_PLUG_R3),
        ([1, 0, 9 | 1 << 32], IRQ_PLUG_PLUG_R3),
    ] {
        assert_eq!(lv1_r3(&disconnect(&mut hv, &args)), Some(r3), "{args:x?}");
    }
    assert_eq!(hv.sync_term(), before);
}

#[test]
fn the_call_reads_no_port_id_and_no_r7() {
    let mut hv = connected();
    let unrelated = disconnect(&mut hv, &[1, 0, 9, FIRST_PORT_ID + 1, 1]);
    assert_eq!(lv1_r3(&unrelated), Some(0));
    assert_eq!(hv.event_receive_ports().port_on_plug(KEY, 9), None);
}

#[test]
fn an_irq_outlet_on_the_plug_is_disconnected_as_an_outlet() {
    let outlet = EventReceivePort {
        id: 40,
        connection: Some(KEY),
        plug: 5,
    };
    let mut ports = EventReceivePortState::default();
    ports.construct_outlet(outlet);
    let r = call(DISCONNECT_IRQ_PLUG_EXT, &[1, 0, 5]);
    let HypercallDisposition::Answered(answer) = disconnect_plug(
        &r,
        Some("4.93"),
        &state(&ports, &IrqStateBitmapState::default(), &storage()),
    ) else {
        panic!("refused");
    };
    let unconnected = EventReceivePort {
        connection: None,
        ..outlet
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(
        answer.changes,
        vec![InterruptChange::OutletPlugDisconnect(unconnected).into()]
    );
}

#[test]
fn the_hypervisor_keeps_a_disconnected_irq_outlet_an_outlet_with_its_plug() {
    let mut hv = connected();
    let outlet = EventReceivePort {
        id: 40,
        connection: Some(KEY),
        plug: 5,
    };
    hv.apply_change_unchecked(InterruptChange::OutletConstructed(outlet).into());
    assert_eq!(lv1_r3(&disconnect(&mut hv, &[1, 0, 5])), Some(0));
    assert_eq!(
        hv.event_receive_ports().outlet(40),
        Some(&EventReceivePort {
            connection: None,
            ..outlet
        })
    );
    assert_eq!(hv.event_receive_ports().port(40), None);
    assert_eq!(hv.event_receive_ports().port_on_plug(KEY, 5), None);
    assert_eq!(
        hv.event_receive_ports().port_on_plug(KEY, 9).map(|p| p.id),
        Some(FIRST_PORT_ID)
    );
}

#[test]
fn a_set_plug_bit_is_cleared_in_the_shadow_before_the_port_is_disconnected() {
    // lv1 clears the plug's set bit in the status shadow [OFW-4.93 lv1 a:0x2E02C4-0x2E02D4].
    // The connect step uses the same clear path [OFW-4.93 lv1 a:0x2DFB78-0x2DFB84].
    let port = EventReceivePort {
        id: FIRST_PORT_ID,
        connection: Some(KEY),
        plug: 70,
    };
    let mut ports = EventReceivePortState::default();
    ports.construct(port);
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.write_shadow(StatusShadowWrite {
        key: KEY,
        index: 1,
        value: 0x8200_0000_0000_0000,
    });
    let r = call(DISCONNECT_IRQ_PLUG_EXT, &[1, 0, 70]);
    let mut expected = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    expected.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key: KEY,
        index: 1,
        value: 0x8000_0000_0000_0000,
    }));
    expected.push_change(InterruptChange::PlugDisconnect(EventReceivePort {
        connection: None,
        ..port
    }));
    assert_eq!(
        disconnect_plug(&r, Some("4.93"), &state(&ports, &bitmaps, &storage())),
        HypercallDisposition::Answered(expected)
    );
}

#[test]
fn a_plug_whose_status_doubleword_has_no_storage_is_refused_and_changes_nothing() {
    let port = EventReceivePort {
        id: FIRST_PORT_ID,
        connection: Some(KEY),
        plug: 70,
    };
    let mut ports = EventReceivePortState::default();
    ports.construct(port);
    let mut bitmaps = IrqStateBitmapState::default();
    bitmaps.register(IrqStateBitmapRegistration {
        key: KEY,
        lpar_address: 0x1000,
    });
    // Plug 70 is in status doubleword 1, at 0x1008, past the storage.
    let short = GuestMemory::new(0x1000);
    let r = call(DISCONNECT_IRQ_PLUG_EXT, &[1, 0, 70]);
    assert_eq!(
        disconnect_plug(&r, Some("4.93"), &state(&ports, &bitmaps, &short)),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: DISCONNECT_IRQ_PLUG_EXT,
            unit: r.unit,
            pc: r.pc,
            what: unmodelled("an IRQ plug whose status doubleword CellGov holds no storage for"),
        })
    );
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let r = call(DISCONNECT_IRQ_PLUG_EXT, &[1, 0, 9]);
    let ports = EventReceivePortState::default();
    let bitmaps = IrqStateBitmapState::default();
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            disconnect_plug(&r, firmware, &state(&ports, &bitmaps, &storage())),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: DISCONNECT_IRQ_PLUG_EXT,
                unit: r.unit,
                pc: r.pc,
                what: unmodelled("an IRQ plug call at a firmware whose lv1 handler is not read"),
            }),
            "{firmware:?}"
        );
    }
}

/// The plug state of `ports`, `bitmaps` and `storage`, with no address
/// space or logical SPE.
fn state<'a>(
    ports: &'a EventReceivePortState,
    bitmaps: &'a IrqStateBitmapState,
    storage: &'a GuestMemory,
) -> PlugState<'a> {
    use std::sync::OnceLock;
    static SPACES: OnceLock<AddressSpaceState> = OnceLock::new();
    static SPES: OnceLock<LogicalSpeState> = OnceLock::new();
    PlugState {
        spaces: SPACES.get_or_init(AddressSpaceState::default),
        spes: SPES.get_or_init(LogicalSpeState::default),
        bitmaps,
        ports,
        storage,
    }
}
