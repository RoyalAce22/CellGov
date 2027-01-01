use super::*;
use crate::answer::HypercallRefusal;
use crate::group::device_bus::IoSegment;
use crate::{answered_numbers, Hypervisor};
use cellgov_diag::Gap;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::ALLOCATE_IO_SEGMENT;
use cellgov_ps3_abi::lv1::device_bus::{IO_SEGMENT_NO_SPACE_R3, IO_SEGMENT_RELEASE_RANGE_R3};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call
/// [OFW-4.93 lv2_kernel a:0x800000000007CE34].
const KERNEL_SC: u64 = 0x8000_0000_0007_CE34;

/// The kernel's segment: 0x20000 bytes with pages of 4 KB, which the
/// capture `lv1_io_segment` shows as segment 0.
fn segment(index: u64) -> IoSegment {
    IoSegment {
        index,
        size: 0x2_0000,
        page_shift: 12,
    }
}

fn request(number: u64, inputs: [u64; 3]) -> HypercallRequest {
    let mut all = [0; 8];
    all[..3].copy_from_slice(&inputs);
    HypercallRequest {
        unit: UnitId::new(0),
        number,
        inputs: all,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(32_912),
        time_base: 0,
    }
}

fn release(space: u64, address: u64) -> HypercallRequest {
    request(RELEASE_IO_SEGMENT, [space, address, 0])
}

fn holding(indices: impl IntoIterator<Item = u64>) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for index in indices {
        state.apply(DeviceBusChange::IoSegmentAllocated(segment(index)));
    }
    state
}

fn released(segment: IoSegment) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(DeviceBusChange::IoSegmentReleased(segment));
    HypercallDisposition::Answered(answer)
}

fn refused(request: &HypercallRequest, what: Gap) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: RELEASE_IO_SEGMENT,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// [OFW-4.93 lv1 a:0x2D890C-0x2D899C] checks the address space, the
/// range, the start of a segment, then whether the segment is free.
#[test]
fn each_release_check_gets_its_marked_status_in_lv1_order() {
    let no_entry = 0x2_FFFF_FFFA;
    let cases = [
        (vec![], release(1, 0x1000), IO_SEGMENT_NO_SPACE_R3),
        (vec![0], release(0, 1 << 35), IO_SEGMENT_RELEASE_RANGE_R3),
        (vec![0], release(0, 0x1000), no_entry),
        (vec![], release(0, 0), no_entry),
        (vec![0], release(0, 0x1000_0000), no_entry),
        (vec![0, 1, 2, 3, 4, 5, 6], release(0, 0x7000_0000), no_entry),
    ];
    assert_eq!(cases.len(), 6);
    for (held, call, r3) in cases {
        assert_eq!(
            release_segment(&call, Some("4.93"), &holding(held.clone())),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
            "{held:?} {:x?}",
            &call.inputs[..2]
        );
    }
}

#[test]
fn a_release_of_a_held_segment_answers_0_and_carries_the_segment() {
    let state = holding(0..=7);
    for index in [0, 3, 7] {
        assert_eq!(
            release_segment(&release(0, index << 28), Some("4.93"), &state),
            released(segment(index)),
            "{index}"
        );
    }
}

#[test]
fn a_release_above_segment_7_or_at_an_unread_firmware_is_a_refusal() {
    let state = holding(0..=7);
    for address in [0x8000_0000, 0x7_F000_0000] {
        let call = release(0, address);
        assert_eq!(
            release_segment(&call, Some("4.93"), &state),
            refused(&call, OTHER_SEGMENT.what),
            "{address:#x}"
        );
    }
    let call = release(0, 0);
    assert_eq!(
        release_segment(&call, Some("4.92"), &state),
        refused(&call, UNREAD_FIRMWARE.what)
    );
    assert_eq!(
        release_segment(&call, None, &state),
        refused(&call, UNREAD_FIRMWARE.what)
    );
}

#[test]
fn the_hypervisor_answers_117_and_frees_the_segment_for_the_next_allocate() {
    // The release marks the segment free, so the next allocate gets it
    // again [OFW-4.93 lv1 a:0x2D8C84-0x2D8D6C].
    assert!(answered_numbers().contains(&RELEASE_IO_SEGMENT));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let before = hv.sync_term();
    let allocate = request(ALLOCATE_IO_SEGMENT, [0, 0x2_0000, 12]);
    let r3_r4 = |disposition: HypercallDisposition| match disposition {
        HypercallDisposition::Answered(answer) => answer.outputs().map(|out| (answer.r3, out[0])),
        HypercallDisposition::Refused(_) => None,
    };
    assert_eq!(r3_r4(hv.dispatch(&allocate)), Some((0, 0)));
    assert_eq!(r3_r4(hv.dispatch(&allocate)), Some((0, 0x1000_0000)));
    assert_eq!(r3_r4(hv.dispatch(&release(0, 0))), Some((0, 0)));
    let segments: Vec<_> = hv.groups().device_bus().io_segments().collect();
    assert_eq!(segments, [segment(1)]);
    assert_eq!(r3_r4(hv.dispatch(&release(0, 0x1000_0000))), Some((0, 0)));
    assert_eq!(hv.sync_term(), before);
    assert_eq!(r3_r4(hv.dispatch(&release(0, 0))), Some((0x2_FFFF_FFFA, 0)));
    assert_eq!(r3_r4(hv.dispatch(&allocate)), Some((0, 0)));
}
