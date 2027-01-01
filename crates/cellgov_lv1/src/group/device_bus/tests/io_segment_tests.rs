use super::*;
use crate::answer::HypercallRefusal;
use crate::{answered_numbers, Hypervisor};
use cellgov_diag::Gap;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::device_bus::{
    IO_SEGMENT_NO_SPACE_R3, IO_SEGMENT_PAGE_SHIFT_R3, IO_SEGMENT_SIZE_R3,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call
/// [OFW-4.93 lv2_kernel a:0x800000000007D14C].
const KERNEL_SC: u64 = 0x8000_0000_0007_D14C;

/// The kernel's call: address space 0, 0x20000 bytes and pages of 4 KB
/// [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118]
/// [OFW-4.93 lv2_kernel a:0x800000000007D188-0x800000000007D1A4]
/// [OFW-4.93 lv2_kernel a:0x800000000007D13C-0x800000000007D148].
const KERNEL_SIZE: u64 = 0x2_0000;
const KERNEL_PAGE_SHIFT: u64 = 12;

fn request(space: u64, size: u64, page_shift: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..3].copy_from_slice(&[space, size, page_shift]);
    HypercallRequest {
        unit: UnitId::new(0),
        number: ALLOCATE_IO_SEGMENT,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(32_912),
        time_base: 0,
    }
}

fn kernel_call() -> HypercallRequest {
    request(0, KERNEL_SIZE, KERNEL_PAGE_SHIFT)
}

fn segment(index: u64) -> IoSegment {
    IoSegment {
        index,
        size: KERNEL_SIZE,
        page_shift: KERNEL_PAGE_SHIFT,
    }
}

fn holding(indices: impl IntoIterator<Item = u64>) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for index in indices {
        state.apply(DeviceBusChange::IoSegmentAllocated(segment(index)));
    }
    state
}

fn allocate(state: &DeviceBusState, request: &HypercallRequest) -> HypercallDisposition {
    allocate_segment(request, Some("4.93"), state)
}

fn given(segment: IoSegment) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [segment.index << 28, 0, 0, 0, 0, 0, 0]);
    answer.push_change(DeviceBusChange::IoSegmentAllocated(segment));
    HypercallDisposition::Answered(answer)
}

fn refused(request: &HypercallRequest, what: Gap) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: ALLOCATE_IO_SEGMENT,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

#[test]
fn the_kernel_call_gets_segment_0_at_bus_address_0() {
    // The capture `lv1_io_segment` shows the kernel's segment as segment 0,
    // whose bus address is 0.
    assert_eq!(
        allocate(&DeviceBusState::default(), &kernel_call()),
        given(segment(0))
    );
}

/// [OFW-4.93 lv1 a:0x2D953C-0x2D9550] takes the first free segment.
#[test]
fn a_call_gets_the_least_segment_that_the_partition_does_not_hold() {
    let cases = [
        (vec![0], 1),
        (vec![0, 1, 2], 3),
        (vec![1, 2], 0),
        (vec![0, 2], 1),
        (vec![0, 1, 2, 3, 4, 5, 6], 7),
    ];
    assert_eq!(cases.len(), 5);
    for (held, index) in cases {
        assert_eq!(
            allocate(&holding(held.clone()), &kernel_call()),
            given(segment(index)),
            "{held:?}"
        );
    }
}

#[test]
fn each_check_gets_its_marked_status_before_the_segment_pick() {
    // [OFW-4.93 lv1 a:0x2D9D38-0x2D9E90] checks the address space, size, and
    // page shift before selecting a segment. With segments 0 to 7 held,
    // segment selection returns `LV1_BUSY` before lv1 sizes the page table
    // [OFW-4.93 lv1 a:0x2D9974-0x2D9980] [OFW-4.93 lv1 a:0x2DA198-0x2DA1A4].
    let full = holding(0..=7);
    let busy = 0xFFFF_FFF7;
    let cases = [
        (
            request(1, KERNEL_SIZE, KERNEL_PAGE_SHIFT),
            IO_SEGMENT_NO_SPACE_R3,
        ),
        (
            request(0, 0x1000_0001, KERNEL_PAGE_SHIFT),
            IO_SEGMENT_SIZE_R3,
        ),
        (request(0, KERNEL_SIZE, 13), IO_SEGMENT_PAGE_SHIFT_R3),
        (kernel_call(), busy),
        (request(0, 0xFFF, KERNEL_PAGE_SHIFT), busy),
    ];
    assert_eq!(cases.len(), 5);
    for (call, r3) in cases {
        assert_eq!(
            allocate(&full, &call),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [])),
            "{:?}",
            call.inputs
        );
    }
}

#[test]
fn a_call_with_no_whole_page_or_at_an_unread_firmware_is_a_refusal() {
    let small = request(0, 0xFFF, KERNEL_PAGE_SHIFT);
    assert_eq!(
        allocate(&DeviceBusState::default(), &small),
        refused(&small, NO_PAGE.what)
    );
    assert_eq!(
        allocate_segment(&kernel_call(), Some("4.92"), &DeviceBusState::default()),
        refused(&kernel_call(), UNREAD_FIRMWARE.what)
    );
}

#[test]
fn the_hypervisor_answers_116_and_holds_the_segment() {
    assert!(answered_numbers().contains(&ALLOCATE_IO_SEGMENT));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let before = hv.sync_term();
    let r3_r4 = |disposition: HypercallDisposition| match disposition {
        HypercallDisposition::Answered(answer) => answer.outputs().map(|out| (answer.r3, out[0])),
        HypercallDisposition::Refused(_) => None,
    };
    assert_eq!(r3_r4(hv.dispatch(&kernel_call())), Some((0, 0)));
    let segments: Vec<_> = hv.groups().device_bus().io_segments().collect();
    assert_eq!(segments, [segment(0)]);
    assert_ne!(hv.sync_term(), before);
    assert_eq!(r3_r4(hv.dispatch(&kernel_call())), Some((0, 0x1000_0000)));
}
