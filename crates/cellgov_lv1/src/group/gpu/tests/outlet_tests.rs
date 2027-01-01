use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::*;
use crate::answer::{HypercallDisposition, HypercallRefusal};
use crate::group::interrupt::object_table::BOOT_GPU_OUTLETS;
use crate::{IrqStateBitmapKey, IrqStateBitmapRegistration, StatusShadowWrite};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{
    CONSTRUCT_IO_IRQ_OUTLET, GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_FREE, GPU_OPEN,
};
use cellgov_ps3_abi::lv1::gpu::GPU_DEVICE_CAPTURE;
use cellgov_ps3_abi::lv1::io_irq_outlet::{GAME_OS_IO_IRQ_OUTLETS, PORT_SETUP_SC};
use cellgov_time::GuestTicks;

/// The real address of the region of device 1
/// [OFW-4.93 lv1 a:0x35BB60-0x35BB7F].
const DEVICE_1: u64 = 0x280_8FF2_0000;

/// The first doubleword of device 1's region, which the kernel's audio
/// driver keeps at +64 of its record
/// [OFW-4.93 lv2_kernel a:0x800000000011A124-0x800000000011A160].
fn captured_outlet() -> u64 {
    let path = cellgov_micro_suite::required_peek!(GPU_DEVICE_CAPTURE, "audio.tsv");
    let text = std::fs::read_to_string(&path).expect("the capture's rows");
    let row = text
        .lines()
        .find(|line| line.starts_with("0x800000000040ec38\t2\tyes\t"))
        .expect("the row at +64");
    let word = row.rsplit("0x").next().expect("a hexadecimal cell");
    u64::from_str_radix(word, 16).expect("a hexadecimal cell")
}

#[test]
fn the_open_at_its_place_in_the_boot_gets_the_console_s_outlets() {
    let mut machine = Machine::at_gpu_open();
    assert_eq!(machine.call(GPU_OPEN, &[]), 0);
    let first = captured_outlet();
    assert_eq!([first, first + 1], BOOT_GPU_OUTLETS);
    let interrupt = machine.hv.groups().interrupt();
    for id in [first, first + 1] {
        let outlet = interrupt.ports().outlet(id);
        assert_eq!(outlet, Some(&EventReceivePort::new(id)));
    }
    let gpu = machine.hv.groups().gpu();
    assert_eq!(gpu.open_outlets(), Some([first, first + 1]));
    // [OFW-4.93 lv1 a:0x21F5D8-0x21F648] stores the ids and the version.
    assert_eq!(machine.words(DEVICE_1, 5), [0, 26, 0, 27, 529]);
}

/// The kernel's call of `construct_io_irq_outlet` for the interrupt id
/// `interrupt`.
fn io_irq_call(interrupt: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = interrupt;
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_IO_IRQ_OUTLET,
        inputs,
        pc: PORT_SETUP_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(50_006),
        time_base: 0,
    }
}

/// - [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C] gives a new object the lowest free id.
#[test]
fn an_io_irq_call_before_the_open_is_refused_and_the_calls_after_it_get_the_captured_ids() {
    let calls = GAME_OS_IO_IRQ_OUTLETS[0].outlets;
    assert_eq!(calls.len(), 4);
    let mut machine = Machine::at_gpu_open();
    let refused = machine.hv.dispatch(&io_irq_call(calls[0].interrupt));
    let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
    else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(
        what.thing,
        "an io irq outlet call while a lower object id is free, so lv1 would give it that id"
    );

    let mut machine = Machine::at_gpu_open();
    assert_eq!(machine.call(GPU_OPEN, &[]), 0);
    for call in calls {
        let answered = machine.hv.dispatch(&io_irq_call(call.interrupt));
        let HypercallDisposition::Answered(answer) = answered else {
            panic!("interrupt {}: {answered:?}", call.interrupt);
        };
        assert_eq!(
            (answer.r3, answer.outputs()),
            (0, Some([call.id, 0, 0, 0, 0, 0, 0])),
            "interrupt {}",
            call.interrupt
        );
    }
}

/// - [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C] gives a new object the lowest free id.
#[test]
fn an_open_before_the_boot_s_first_object_takes_the_boot_vas_id() {
    // With no object made yet, the boot vas id 2 is the lowest free id.
    let mut machine = Machine::at_gpu_open();
    machine.hv = crate::Hypervisor::new();
    machine.hv.set_firmware("4.93");
    assert_eq!(machine.call(GPU_OPEN, &[]), 0);
    let gpu = machine.hv.groups().gpu();
    assert_eq!(gpu.open_outlets(), Some([2, 3]));
}

/// Constructs the outlet `id` and destructs it, which releases the id.
fn release(machine: &mut Machine, id: u64) {
    for change in [
        InterruptChange::OutletConstructed(EventReceivePort::new(id)),
        InterruptChange::OutletDestructed(id),
    ] {
        machine.hv.apply_change_unchecked(change.into());
    }
}

#[test]
fn an_open_with_an_outlet_at_or_above_a_released_id_is_refused() {
    let mut machine = Machine::at_gpu_open();
    // The first outlet of the open is 26, and the second would be 27.
    release(&mut machine, 27);
    let refused = machine.dispatch(GPU_OPEN, &[]);
    let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
    else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(
        what.thing,
        "an irq outlet of the GPU at or above a released object id, which lv1 frees at an unknown time"
    );
    let gpu = machine.hv.groups().gpu();
    assert_eq!((gpu.gpu_open(), gpu.open_outlets()), (None, None));
}

#[test]
fn a_context_s_outlet_takes_the_lowest_free_id_and_its_free_releases_it() {
    let mut machine = Machine::with_memory();
    let context = [0x5A5A_5A5A, 0x820];
    // A released id above the free ids stops no context.
    release(&mut machine, 40);
    for id in [28, 29] {
        assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
        assert!(machine.hv.groups().interrupt().ports().outlet(id).is_some());
    }
    // [OFW-4.93 lv1 a:0x213644-0x213684] stores the id, a cause word of 0
    // and, for a mode with bit 0x800, a cause mask of 0.
    let block = crate::GPU_LV1_AREA_BASE + 0x4000;
    assert_eq!(machine.words(block + 0x12B8, 3), [29, 0, 0]);

    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[FIRST_CONTEXT ^ 1]), 0);
    let ports = machine.hv.groups().interrupt().ports();
    assert_eq!((ports.outlet(29), ports.is_released(29)), (None, true));
    let kept = machine.hv.groups().gpu().context_outlets();
    assert_eq!(kept.iter().collect::<Vec<_>>(), [(&0, &28)]);

    let refused = machine.dispatch(GPU_CONTEXT_ALLOCATE, &context);
    let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
    else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(
        what.thing,
        "an irq outlet of the GPU at or above a released object id, which lv1 frees at an unknown time"
    );
    let contexts = machine.hv.groups().gpu().contexts();
    assert_eq!(contexts.keys().collect::<Vec<_>>(), [&0]);
}

/// [OFW-4.93 lv1 a:0x2DFFDC-0x2DFFF0] clears the plug's bit of a connected
/// outlet.
#[test]
fn a_free_clears_the_plug_s_bit_of_a_connected_outlet_and_refuses_with_no_bitmap_storage() {
    const UNHELD: u64 = 0x2000;
    const BITMAP: u64 = crate::GPU_LV1_AREA_BASE + 0x8000;
    let key = IrqStateBitmapKey {
        ppe_id: 1,
        thread: 0,
    };
    let bitmap = |lpar_address| {
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration { key, lpar_address })
    };
    let mut machine = Machine::with_memory();
    let context = [0x5A5A_5A5A, 0x820];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    let connected = EventReceivePort {
        id: 28,
        connection: Some(key),
        plug: 70,
    };
    let raised = StatusShadowWrite {
        key,
        index: 1,
        value: 0x8200_0000_0000_0000,
    };
    for change in [
        InterruptChange::OutletPlugConnect(connected),
        InterruptChange::StatusShadow(raised),
        bitmap(UNHELD),
    ] {
        machine.hv.apply_change_unchecked(change.into());
    }

    let refused = machine.dispatch(GPU_CONTEXT_FREE, &[FIRST_CONTEXT]);
    let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
    else {
        panic!("not refused: {refused:?}");
    };
    assert_eq!(
        what.thing,
        "an IRQ plug whose status doubleword CellGov holds no storage for"
    );
    assert!(machine.hv.groups().gpu().contexts().contains_key(&0));
    let ports = machine.hv.groups().interrupt().ports();
    assert_eq!(ports.outlet(28), Some(&connected));

    machine.hv.apply_change_unchecked(bitmap(BITMAP).into());
    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[FIRST_CONTEXT]), 0);
    assert_eq!(machine.words(BITMAP + 8, 2), [0x8000_0000, 0]);
    let interrupt = machine.hv.groups().interrupt();
    assert_eq!(interrupt.bitmaps().shadow(key)[1], 0x8000_0000_0000_0000);
    assert_eq!(interrupt.ports().port_on_plug(key, 70), None);
    assert!(interrupt.ports().is_released(28));
}
