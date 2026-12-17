//! `allocate_device_dma_region` after a free that leaves the partition
//! another region of the device, through the hypervisor's own handlers.

use super::*;
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::device_bus::OpenDevice;
use crate::request::HypercallRequest;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{ALLOCATE_DEVICE_DMA_REGION, FREE_DEVICE_DMA_REGION, OPEN_DEVICE};
use cellgov_ps3_abi::lv1::device_bus::game_os_dma_regions;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000009585C].
const KERNEL_SC: u64 = 0x8000_0000_0009_585C;

/// The flags of the kernel's device 1 and device 2 calls.
const SLOT_FLAGS: u64 = 1;

/// What a call of a case gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The answer gives this bus address.
    Address(u64),
    /// The call is refused for this reason.
    Refused(UnmodelledError),
}

/// One case: device `device` of bus 1 allocates its first `allocated`
/// captured regions, frees the regions of `freed` by their index, then
/// sends `calls` of a size and a page shift.
struct Case {
    name: &'static str,
    device: u64,
    allocated: usize,
    freed: &'static [usize],
    calls: &'static [(u64, u64, Outcome)],
}

/// The cases, by name.
///
/// Device 1's captured regions are 256 KB, 512 KB and 8 MB of 64 KB
/// pages at 0xC0000000, 0xC0080000 and 0xC0800000 (one block), 8 MB of
/// 1 MB pages at 0xD0000000 and 64 KB of 4 KB pages at 0xE0000000. The
/// blocks take segments 0x44, 0x45 and 0x46 of the range 0x44 to 0x47.
const CASES: &[Case] = &[
    Case {
        name: "a block that a free emptied gives its segment to the next new block",
        device: 1,
        allocated: 5,
        freed: &[0, 1, 2],
        calls: &[(0x4_0000, 16, Outcome::Address(0xC000_0000))],
    },
    Case {
        name: "a free of a later region leaves a gap that takes it again",
        device: 1,
        allocated: 3,
        freed: &[1],
        calls: &[(0x8_0000, 16, Outcome::Address(0xC008_0000))],
    },
    Case {
        name: "a free of the head region leaves its offset unused",
        device: 1,
        allocated: 3,
        freed: &[0],
        calls: &[(0x4_0000, 16, Outcome::Address(0xC010_0000))],
    },
    Case {
        name: "a free of the head region leaves the block's tail unsettled",
        device: 1,
        allocated: 3,
        freed: &[0],
        calls: &[(0x80_0000, 16, Outcome::Refused(FREED_POOL))],
    },
    Case {
        name: "a new block in a full range is refused",
        device: 1,
        allocated: 5,
        freed: &[1],
        calls: &[
            (0x100_0000, 24, Outcome::Address(0xF000_0000)),
            (0x200_0000, 16, Outcome::Refused(FREED_POOL_FULL)),
        ],
    },
    Case {
        name: "a page shift with no block takes the first free segment",
        device: 1,
        allocated: 4,
        freed: &[3],
        calls: &[(0x1_0000, 12, Outcome::Address(0xD000_0000))],
    },
    Case {
        name: "a region of a whole segment takes the first free segment",
        device: 1,
        allocated: 3,
        freed: &[1],
        calls: &[(0x1000_0000, 20, Outcome::Address(0xD000_0000))],
    },
    Case {
        name: "a region of more than a segment is refused",
        device: 1,
        allocated: 3,
        freed: &[1],
        calls: &[(0x2000_0000, 20, Outcome::Refused(FREED_POOL_LARGE))],
    },
    Case {
        name: "a region that fits the tail of a block takes the tail",
        device: 1,
        allocated: 5,
        freed: &[1],
        calls: &[(0x100_0000, 20, Outcome::Address(0xD100_0000))],
    },
    Case {
        name: "device 2 refills the gap of its own block",
        device: 2,
        allocated: 3,
        freed: &[1],
        calls: &[(0x8_0000, 16, Outcome::Address(0xC008_0000))],
    },
    Case {
        name: "two blocks that both fit are refused",
        device: 1,
        allocated: 5,
        freed: &[2],
        calls: &[
            (0x200_0000, 16, Outcome::Address(0xF000_0000)),
            (0x4_0000, 16, Outcome::Refused(FREED_POOL)),
        ],
    },
];

/// The call `number` with `registers` as r3 onward.
fn call(number: u64, registers: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(38_419),
        time_base: 0,
    }
}

/// What `disposition` gives a case.
fn outcome(disposition: &HypercallDisposition) -> Outcome {
    match disposition {
        HypercallDisposition::Answered(answer) => {
            assert_eq!(answer.r3, 0, "{answer:?}");
            Outcome::Address(answer.outputs().expect("an address")[0])
        }
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => {
            Outcome::Refused(UnmodelledError::new(what))
        }
        HypercallDisposition::Refused(refusal) => panic!("{refusal:?}"),
    }
}

fn dispatch_ok(hv: &mut Hypervisor, request: &HypercallRequest) {
    match hv.dispatch(request) {
        HypercallDisposition::Answered(HypercallAnswer { r3: 0, .. }) => {}
        other => panic!("{request:?}: {other:?}"),
    }
}

/// The `allocate_device_dma_region` call of `size` bytes with pages of
/// 2^`page_shift` bytes for device `device` of bus 1.
fn allocate(device: u64, size: u64, page_shift: u64) -> HypercallRequest {
    call(
        ALLOCATE_DEVICE_DMA_REGION,
        &[1, device, size, page_shift, SLOT_FLAGS],
    )
}

#[test]
fn an_allocate_after_a_free_with_another_region_held_gets_the_search_answer() {
    assert!(CASES.windows(2).all(|pair| pair[0].name < pair[1].name));
    let mut calls = 0;
    for case in CASES {
        let mut hv = Hypervisor::new();
        hv.set_firmware("4.93");
        dispatch_ok(&mut hv, &call(OPEN_DEVICE, &[1, case.device, 0]));
        let rows: Vec<_> = game_os_dma_regions("4.93", 1, case.device).collect();
        assert_eq!(rows.len(), 5, "{}", case.name);
        for row in &rows[..case.allocated] {
            let request = allocate(case.device, row.size, row.page_shift);
            assert_eq!(
                outcome(&hv.dispatch(&request)),
                Outcome::Address(row.address),
                "{}",
                case.name
            );
        }
        for &index in case.freed {
            let free = call(
                FREE_DEVICE_DMA_REGION,
                &[1, case.device, rows[index].address],
            );
            dispatch_ok(&mut hv, &free);
        }
        let device = OpenDevice {
            bus: 1,
            device: case.device,
        };
        assert!(hv.groups().device_bus().pool_freed(device), "{}", case.name);
        for &(size, page_shift, expected) in case.calls {
            let request = allocate(case.device, size, page_shift);
            assert_eq!(
                outcome(&hv.dispatch(&request)),
                expected,
                "{}: {size:#x} with shift {page_shift}",
                case.name
            );
            calls += 1;
        }
    }
    assert_eq!(calls, 13);
}
