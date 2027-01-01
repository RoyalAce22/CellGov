use super::*;
use crate::answer::HypercallRefusal;
use crate::group::device_bus::IoSegment;
use crate::group::memory::region::real_mode_size;
use crate::{answered_numbers, Hypervisor};
use cellgov_diag::Gap;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{ALLOCATE_IO_SEGMENT, RELEASE_IO_SEGMENT};
use cellgov_ps3_abi::lv1::device_bus::{
    IO_SEGMENT_NO_SPACE_R3, KERNEL_IOPTE_FLAGS, PUT_IOPTE_FLAGS_R3, PUT_IOPTE_IO_ID_R3,
};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call
/// [OFW-4.93 lv2_kernel a:0x800000000007D3AC].
const KERNEL_SC: u64 = 0x8000_0000_0007_D3AC;

/// A page-aligned logical partition address in the real mode region.
pub(super) const LPAR: u64 = 0x10_0000;

/// The kernel's segment: 0x20000 bytes with pages of 4 KB, which the
/// capture `lv1_io_segment` shows as segment 0.
fn segment(index: u64) -> IoSegment {
    IoSegment {
        index,
        size: 0x2_0000,
        page_shift: 12,
    }
}

fn request(number: u64, inputs: [u64; 5]) -> HypercallRequest {
    let mut all = [0; 8];
    all[..5].copy_from_slice(&inputs);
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

pub(super) fn put(address: u64, lpar: u64, io_id: u64, flags: u64) -> HypercallRequest {
    request(PUT_IOPTE, [0, address, lpar, io_id, flags])
}

fn kernel_put(page: u64) -> HypercallRequest {
    put(page << 12, LPAR + (page << 12), 1, KERNEL_IOPTE_FLAGS)
}

fn holding(indices: impl IntoIterator<Item = u64>) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for index in indices {
        state.apply(DeviceBusChange::IoSegmentAllocated(segment(index)));
    }
    state
}

pub(super) fn answer_of(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

pub(super) fn changed(change: DeviceBusChange) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(0, [0; 7]);
    answer.push_change(change);
    HypercallDisposition::Answered(answer)
}

pub(super) fn refused(request: &HypercallRequest, what: Gap) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: PUT_IOPTE,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

fn answer(call: &HypercallRequest, state: &DeviceBusState) -> HypercallDisposition {
    put_iopte(call, Some("4.93"), state, &MemoryState::default())
}

/// [OFW-4.93 lv1 a:0x2D7E9C-0x2D8254] [OFW-4.93 lv1 a:0x2D62A0-0x2D62C4]
/// check the inputs, then the segment's owner, then the page's
/// alignment and offset.
#[test]
fn each_put_iopte_check_gets_its_marked_status_in_lv1_order() {
    let cases = [
        (
            request(PUT_IOPTE, [1, 0, LPAR, 1, KERNEL_IOPTE_FLAGS]),
            IO_SEGMENT_NO_SPACE_R3,
        ),
        (put(1 << 35, LPAR, 1, 0), PUT_IOPTE_ADDRESS_R3),
        (put(0, LPAR, 0x800, 0), PUT_IOPTE_IO_ID_R3),
        (put(0, LPAR, 0x800, 1), PUT_IOPTE_IO_ID_R3),
        (put(0, LPAR, 1, 1), PUT_IOPTE_FLAGS_R3),
        (
            put(0x1000_0000, LPAR, 1, KERNEL_IOPTE_FLAGS),
            PUT_IOPTE_NO_ENTRY_R3,
        ),
        (put(0x7000_0000, 1, 1, 0), PUT_IOPTE_NO_ENTRY_R3),
        (
            put(0, LPAR + 0x800, 1, KERNEL_IOPTE_FLAGS),
            PUT_IOPTE_ADDRESS_R3,
        ),
        (put(0, LPAR + 1, 1, 0), PUT_IOPTE_ADDRESS_R3),
        (
            put(0x2_0000, LPAR, 1, KERNEL_IOPTE_FLAGS),
            PUT_IOPTE_ADDRESS_R3,
        ),
        (put(0xFFF_F000, LPAR, 1, 0), PUT_IOPTE_ADDRESS_R3),
    ];
    assert_eq!(cases.len(), 11);
    let state = holding([0]);
    for (call, r3) in cases {
        assert_eq!(
            answer(&call, &state),
            answer_of(r3),
            "{:x?}",
            &call.inputs[..5]
        );
    }
}

#[test]
fn a_put_with_page_protection_writes_the_entry_and_one_without_clears_it() {
    let state = holding([0, 7]);
    let page = |segment, page| IoPage { segment, page };
    let entry = |segment, index, lpar, flags| IoPageTableEntry {
        page: page(segment, index),
        lpar_address: lpar,
        io_id: 1,
        flags,
    };
    let cases = [
        (
            kernel_put(0),
            DeviceBusChange::IoPageTableEntryWritten(entry(0, 0, LPAR, KERNEL_IOPTE_FLAGS)),
        ),
        (
            kernel_put(31),
            DeviceBusChange::IoPageTableEntryWritten(entry(
                0,
                31,
                LPAR + 0x1_F000,
                KERNEL_IOPTE_FLAGS,
            )),
        ),
        (
            put(0x7000_3000, LPAR, 1, 0x4000_0000_0000_0800),
            DeviceBusChange::IoPageTableEntryWritten(entry(7, 3, LPAR, 0x4000_0000_0000_0800)),
        ),
        (
            put(0x5000, 0, 1, 0x2000_0000_0000_0000),
            DeviceBusChange::IoPageTableEntryCleared(page(0, 5)),
        ),
        (
            put(0x7000_0000, 1 << 40, 1, 0),
            DeviceBusChange::IoPageTableEntryCleared(page(7, 0)),
        ),
    ];
    assert_eq!(cases.len(), 5);
    for (call, change) in cases {
        assert_eq!(
            answer(&call, &state),
            changed(change),
            "{:x?}",
            &call.inputs[..5]
        );
    }
}

#[test]
fn a_put_with_another_io_id_segment_memory_or_firmware_is_a_refusal() {
    let state = holding(0..=7);
    let outside = 1 << 40;
    assert!(real_mode_size("4.93").is_some_and(|size| LPAR < size && outside >= size));
    let cases = [
        (put(0, LPAR, 0, KERNEL_IOPTE_FLAGS), OTHER_IO_ID.what),
        (put(0, LPAR, 2, 0), OTHER_IO_ID.what),
        (
            put(0x8000_0000, LPAR, 1, KERNEL_IOPTE_FLAGS),
            OTHER_SEGMENT.what,
        ),
        (put(0x7_F000_0000, LPAR, 1, 0), OTHER_SEGMENT.what),
        (put(0, outside, 1, KERNEL_IOPTE_FLAGS), OTHER_MEMORY.what),
    ];
    assert_eq!(cases.len(), 5);
    for (call, what) in cases {
        assert_eq!(
            answer(&call, &state),
            refused(&call, what),
            "{:x?}",
            &call.inputs[..5]
        );
    }
    let call = kernel_put(0);
    for firmware in [Some("4.92"), None] {
        assert_eq!(
            put_iopte(&call, firmware, &state, &MemoryState::default()),
            refused(&call, UNREAD_FIRMWARE.what),
            "{firmware:?}"
        );
    }
}

#[test]
fn the_hypervisor_answers_15_for_each_kernel_page_and_the_release_removes_the_entries() {
    // The kernel's audio driver maps each page of its segment. lv1's release of the
    // segment removes the entries [OFW-4.93 lv1 a:0x2D5DF4-0x2D5F40].
    assert!(answered_numbers().contains(&PUT_IOPTE));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let r3 = |disposition: HypercallDisposition| match disposition {
        HypercallDisposition::Answered(answer) => Some(answer.r3),
        HypercallDisposition::Refused(_) => None,
    };
    assert_eq!(r3(hv.dispatch(&kernel_put(0))), Some(PUT_IOPTE_NO_ENTRY_R3));
    assert_eq!(
        r3(hv.dispatch(&request(ALLOCATE_IO_SEGMENT, [0, 0x2_0000, 12, 0, 0]))),
        Some(0)
    );
    let held = hv.sync_term();
    for page in 0..32 {
        assert_eq!(r3(hv.dispatch(&kernel_put(page))), Some(0), "{page}");
    }
    let lpars: Vec<u64> = hv
        .groups()
        .device_bus()
        .io_page_table()
        .map(|entry| entry.lpar_address)
        .collect();
    assert_eq!(
        lpars,
        (0..32).map(|page| LPAR + (page << 12)).collect::<Vec<_>>()
    );
    assert_ne!(hv.sync_term(), held);
    assert_eq!(
        r3(hv.dispatch(&request(RELEASE_IO_SEGMENT, [0, 0, 0, 0, 0]))),
        Some(0)
    );
    assert_eq!(hv.groups().device_bus().io_page_table().count(), 0);
    assert_eq!(r3(hv.dispatch(&kernel_put(0))), Some(PUT_IOPTE_NO_ENTRY_R3));
}
