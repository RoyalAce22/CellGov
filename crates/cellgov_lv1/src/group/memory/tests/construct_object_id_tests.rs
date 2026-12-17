use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

use super::*;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::object_table::support::BootObjects;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::{LogicalSpe, SpeChange};
use crate::group::state::StateChange;
use crate::state::Hypervisor;

/// The vas id that the console capture `tests/micro/lv2/lv2_vas_boot_record`
/// reads from the 4.93 kernel's record of its boot address space.
const BOOT_VAS_ID: u64 = 2;

/// The call the 4.93 kernel makes
/// [OFW-4.93 lv2_kernel a:0x800000000005dcc0-0x800000000005dcf4]: r3 = 0,
/// two page sizes, shifts 16 and 20.
fn kernel_call() -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[1] = KERNEL_PAGE_SIZE_COUNT;
    inputs[2] = KERNEL_PAGE_SHIFTS;
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_VIRTUAL_ADDRESS_SPACE,
        inputs,
        pc: 0x8000_0000_0005_dcf4,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(9),
        time_base: 0,
    }
}

/// A 4.93 hypervisor that holds the object that `change` constructs.
fn holding(change: impl Into<StateChange>) -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.apply_change_unchecked(change.into());
    hv
}

/// A 4.93 hypervisor that holds a port with the id `id`.
fn holding_port(id: u64) -> Hypervisor {
    holding(InterruptChange::PortConstructed(EventReceivePort::new(id)))
}

/// A 4.93 hypervisor that holds an irq outlet with the id `id`.
fn holding_outlet(id: u64) -> Hypervisor {
    holding(InterruptChange::OutletConstructed(EventReceivePort::new(
        id,
    )))
}

/// A 4.93 hypervisor that holds a logical SPE with the spe id `id`.
fn holding_spe(id: u64) -> Hypervisor {
    holding(SpeChange::Constructed(LogicalSpe {
        id,
        spe_type: 0,
        vas_id: 0,
        area: 0,
        shadow: 0,
        shadow_real: 0,
    }))
}

const HELD: &str = "an address space construction whose boot vas id an object already holds, so lv1 would give it another id";
const LOWER_FREE: &str =
    "an address space construction while a lower object id is free, so lv1 would give it that id";
const RELEASED: &str = "an address space construction at or above a released object id, which lv1 frees at an unknown time";

#[test]
fn a_4_93_construction_whose_boot_vas_id_is_not_lv1s_answer_is_refused_and_keeps_no_address_space()
{
    let rows = [
        ("outlet holds the vas id", holding_outlet(BOOT_VAS_ID), HELD),
        ("port holds the vas id", holding_port(BOOT_VAS_ID), HELD),
        (
            "id 1 released",
            holding(InterruptChange::IdReleased(1)),
            RELEASED,
        ),
        ("spe holds the vas id", holding_spe(BOOT_VAS_ID), HELD),
    ];
    for (name, mut hv, what) in rows {
        let r = kernel_call();
        assert_eq!(hv.dispatch(&r), refuse(&r, what), "{name}");
        assert!(hv.groups().memory().spaces().spaces().is_empty(), "{name}");
    }
}

/// A held-id layout with the boot vas id `BOOT_VAS_ID`, the first port
/// call's id `first_object_id` and no unnamed held id.
fn layout(first_object_id: u64) -> Option<HeldIdLayout> {
    Some(HeldIdLayout {
        first_object_id,
        boot_vas_id: BOOT_VAS_ID,
        unnamed_held_ids: &[],
    })
}

/// lv1 gives a new object the lowest free id of the table
/// [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C]. The boot vas id 2 is its answer
/// only while ids 0 and 1 are held. A port holds an id here, or an
/// object below the first port call's id.
#[test]
fn the_boot_vas_id_is_the_answer_only_while_each_lower_id_is_held() {
    // (first_object_id, held port ids, expected refusal)
    let rows: [(u64, &[u64], Option<&str>); 7] = [
        (0, &[], Some(LOWER_FREE)),
        (0, &[0], Some(LOWER_FREE)),
        (0, &[0, 1], None),
        (1, &[], Some(LOWER_FREE)),
        (1, &[1], None),
        (2, &[], None),
        (3, &[], None),
    ];
    for (first_object_id, held, expected) in rows {
        let mut objects = BootObjects::default();
        for &id in held {
            objects.ports.construct(EventReceivePort::new(id));
        }
        assert_eq!(
            vas_id_refusal(objects.table(), layout(first_object_id), BOOT_VAS_ID),
            expected,
            "first object id {first_object_id}, held {held:?}"
        );
    }
}

#[test]
fn a_construction_with_no_held_id_layout_is_a_refusal() {
    assert_eq!(
        vas_id_refusal(BootObjects::default().table(), None, BOOT_VAS_ID),
        Some("an address space construction at a firmware whose held object ids no source gives")
    );
}

#[test]
fn the_4_93_held_id_layout_puts_the_boot_vas_id_below_the_first_object_id() {
    let layout = HeldIdLayout::at("4.93").expect("the 4.93 layout");
    assert_eq!(layout.boot_vas_id, BOOT_VAS_ID);
    assert!(layout.first_object_id > layout.boot_vas_id);
}

#[test]
fn a_construction_while_a_port_holds_another_id_gets_the_boot_vas_id() {
    let mut hv = holding_port(BOOT_VAS_ID + 1);
    let HypercallDisposition::Answered(answer) = hv.dispatch(&kernel_call()) else {
        panic!("refused");
    };
    assert_eq!(
        answer.outputs().map(|outputs| outputs[0]),
        Some(BOOT_VAS_ID)
    );
    assert!(hv.groups().memory().spaces().space(BOOT_VAS_ID).is_some());
}

#[test]
fn the_kernel_boot_space_helper_is_the_address_space_that_the_kernel_call_constructs() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let HypercallDisposition::Answered(_) = hv.dispatch(&kernel_call()) else {
        panic!("refused");
    };
    assert_eq!(
        hv.groups().memory().spaces().space(BOOT_VAS_ID),
        Some(&kernel_boot_space(BOOT_VAS_ID))
    );
}
