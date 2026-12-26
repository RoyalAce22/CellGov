//! Checks DMA allocation while the partition holds regions of the device.

use super::*;
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Address(u64),
    /// This nonzero r3, cleared outputs and no change.
    Status(u64),
    Refused(UnmodelledError),
}

/// The -2 of a new block in a full range, zero-extended
/// [OFW-4.93 lv1 a:0x22B0EC-0x22B0F0] [OFW-4.93 lv1 a:0x22AF70]
/// [OFW-4.93 lv1 a:0x2370B8-0x2370C4] [OFW-4.93 lv1 a:0x237148-0x237154].
const FULL_RANGE: Outcome = Outcome::Status(0xFFFF_FFFE);

/// One case. These steps run in order:
/// 1. Each device of `devices` opens on bus 1 and allocates its first
///    captured regions, as many as its count gives.
/// 2. Each region of `freed`, by its device and its captured index, is
///    freed.
/// 3. Each call of `calls` sends its device, size and page shift.
struct Case {
    name: &'static str,
    devices: &'static [(u64, usize)],
    freed: &'static [(u64, usize)],
    calls: &'static [(u64, u64, u64, Outcome)],
}

/// The cases, by name.
///
/// Device 0's allocator does not scale a new block, so a 64 KB region of
/// 64 KB pages makes a block of 64 KB. Devices 1 and 2 scale it by 0x80.
///
/// Device 1's captured regions are 256 KB, 512 KB and 8 MB of 64 KB
/// pages at 0xC0000000, 0xC0080000 and 0xC0800000 (one block), 8 MB of
/// 1 MB pages at 0xD0000000 and 64 KB of 4 KB pages at 0xE0000000. The
/// blocks take segments 0x44, 0x45 and 0x46 of the range 0x44 to 0x47.
/// The block sizes, 32 MB, 256 MB and 8 MB, are 128 times the larger of
/// the head region's size and page size, at most 256 MB, as the
/// allocators' word 0x80 at +48 of the capture `lv1_device_dma_entries`
/// and the block sizes of `lv1_device_dma_segments` give.
///
/// Each expected address follows lv1's search of the partition's blocks:
/// it starts at the end of the head entry
/// [OFW-4.93 lv1 a:0x22AD74-0x22ADC0], tries the gap after each later
/// entry [OFW-4.93 lv1 a:0x22ADC4-0x22AE34] and makes a new block of the
/// first free segment of the range when no block fits
/// [OFW-4.93 lv1 a:0x22B0B8-0x22B0E8] [OFW-4.93 lv1 a:0x2D9634-0x2D96A8].
/// A free of a block's last region gives its segment back
/// [OFW-4.93 lv1 a:0x22AC18-0x22AC3C]. A segment's bus address is the
/// segment's address minus the pool base plus 0x8000_0000.
///
/// The search takes the first block that fits, in the order of the list
/// [OFW-4.93 lv1 a:0x22AD1C-0x22AD50] [OFW-4.93 lv1 a:0x22AE58-0x22AE60].
/// When a block has no room, the search goes on to the next one
/// [OFW-4.93 lv1 a:0x22AE38-0x22AE44] [OFW-4.93 lv1 a:0x22AFF4-0x22B004].
/// A new block goes to the tail of the list
/// [OFW-4.93 lv1 a:0x22B268-0x22B278]. A block that still holds a region
/// after a free keeps its size [OFW-4.93 lv1 a:0x22AB28-0x22AB88]
/// [OFW-4.93 lv1 a:0x22AB8C-0x22ABB8].
const CASES: &[Case] = &[
    Case {
        name: "a block made again in a lower segment comes after the older block",
        devices: &[(1, 5)],
        freed: &[(1, 3)],
        calls: &[
            (1, 0x80_0000, 12, Outcome::Address(0xD000_0000)),
            (1, 0x1_0000, 12, Outcome::Address(0xE001_0000)),
        ],
    },
    Case {
        name: "a block that a free emptied gives its segment to the next new block",
        devices: &[(1, 5)],
        freed: &[(1, 0), (1, 1), (1, 2)],
        calls: &[(1, 0x4_0000, 16, Outcome::Address(0xC000_0000))],
    },
    Case {
        name:
            "a first device 0 region of no captured shape makes a block with no room for a second",
        devices: &[(0, 0)],
        freed: &[],
        calls: &[
            (0, 0x1_0000, 16, Outcome::Address(0xC000_0000)),
            (0, 0x1_0000, 16, Outcome::Address(0xD000_0000)),
        ],
    },
    Case {
        name: "a free of a later region leaves a gap that takes it again",
        devices: &[(1, 3)],
        freed: &[(1, 1)],
        calls: &[(1, 0x8_0000, 16, Outcome::Address(0xC008_0000))],
    },
    Case {
        name: "a free of the head region leaves its offset unused",
        devices: &[(1, 3)],
        freed: &[(1, 0)],
        calls: &[(1, 0x4_0000, 16, Outcome::Address(0xC010_0000))],
    },
    Case {
        name: "a free of the head region leaves the block its size of 32 MB",
        devices: &[(1, 3)],
        freed: &[(1, 0)],
        calls: &[
            (1, 0x80_0000, 16, Outcome::Address(0xC100_0000)),
            (1, 0x100_0000, 16, Outcome::Address(0xD000_0000)),
        ],
    },
    Case {
        name: "a later block takes a region that does not fit the older one",
        devices: &[(1, 3)],
        freed: &[],
        calls: &[
            (1, 0x200_0000, 16, Outcome::Address(0xD000_0000)),
            (1, 0x200_0000, 16, Outcome::Address(0xD200_0000)),
        ],
    },
    Case {
        name: "a new block in a full range gets a status and leaves the regions",
        devices: &[(1, 5)],
        freed: &[(1, 1)],
        calls: &[
            (1, 0x100_0000, 24, Outcome::Address(0xF000_0000)),
            (1, 0x200_0000, 16, FULL_RANGE),
            (1, 0x8_0000, 16, Outcome::Address(0xC008_0000)),
        ],
    },
    Case {
        name: "a page shift with no block takes the first free segment",
        devices: &[(1, 4)],
        freed: &[(1, 3)],
        calls: &[(1, 0x1_0000, 12, Outcome::Address(0xD000_0000))],
    },
    Case {
        name: "a region of a whole segment takes the first free segment",
        devices: &[(1, 3)],
        freed: &[(1, 1)],
        calls: &[(1, 0x1000_0000, 20, Outcome::Address(0xD000_0000))],
    },
    Case {
        name: "a region of more than a segment is refused",
        devices: &[(1, 3)],
        freed: &[(1, 1)],
        calls: &[(1, 0x2000_0000, 20, Outcome::Refused(FREED_POOL_LARGE))],
    },
    Case {
        name: "a region that ends at the end of a block takes the tail",
        devices: &[(1, 3)],
        freed: &[(1, 1)],
        calls: &[(1, 0x100_0000, 16, Outcome::Address(0xC100_0000))],
    },
    Case {
        name: "a region that fits the tail of a block takes the tail",
        devices: &[(1, 5)],
        freed: &[(1, 1)],
        calls: &[(1, 0x100_0000, 20, Outcome::Address(0xD100_0000))],
    },
    Case {
        name: "a size that rounds to 0 is refused",
        devices: &[(1, 3)],
        freed: &[(1, 1)],
        calls: &[(
            1,
            0x8000_0000_0001_0000,
            16,
            Outcome::Refused(ROUNDED_SIZE_ZERO),
        )],
    },
    Case {
        name: "device 0 gives each 1 MB region a segment until its range is full",
        devices: &[(0, 1)],
        freed: &[],
        calls: &[
            (0, 0x10_0000, 20, Outcome::Address(0xD000_0000)),
            (0, 0x10_0000, 20, Outcome::Address(0xE000_0000)),
            (0, 0x10_0000, 20, Outcome::Address(0xF000_0000)),
            (0, 0x10_0000, 20, FULL_RANGE),
            (0, 0x10_0000, 20, FULL_RANGE),
        ],
    },
    Case {
        name: "device 2 gets the status of a full range of its own",
        devices: &[(1, 1), (2, 0)],
        freed: &[],
        calls: &[
            (2, 0x1000_0000, 20, Outcome::Address(0xC000_0000)),
            (2, 0x1000_0000, 20, Outcome::Address(0xD000_0000)),
            (2, 0x1000_0000, 20, Outcome::Address(0xE000_0000)),
            (2, 0x1000_0000, 20, Outcome::Address(0xF000_0000)),
            (2, 0x1_0000, 16, FULL_RANGE),
            (1, 0x1_0000, 12, Outcome::Address(0xD000_0000)),
        ],
    },
    Case {
        name: "device 2 refills the gap of its own block while device 1 holds the same addresses",
        devices: &[(1, 3), (2, 3)],
        freed: &[(2, 1)],
        calls: &[
            (2, 0x8_0000, 16, Outcome::Address(0xC008_0000)),
            (1, 0x1_0000, 12, Outcome::Address(0xD000_0000)),
            (1, 0x80_0000, 20, Outcome::Address(0xE000_0000)),
        ],
    },
    Case {
        name: "two blocks that both fit after no free give the older one",
        devices: &[(1, 4)],
        freed: &[],
        calls: &[
            (1, 0x200_0000, 16, Outcome::Address(0xE000_0000)),
            (1, 0x4_0000, 16, Outcome::Address(0xC004_0000)),
        ],
    },
    Case {
        name: "two blocks that both fit give the older one",
        devices: &[(1, 5)],
        freed: &[(1, 2)],
        calls: &[
            (1, 0x200_0000, 16, Outcome::Address(0xF000_0000)),
            (1, 0x4_0000, 16, Outcome::Address(0xC004_0000)),
        ],
    },
];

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

fn outcome(disposition: &HypercallDisposition) -> Outcome {
    match disposition {
        HypercallDisposition::Answered(answer) if answer.r3 == 0 => {
            Outcome::Address(answer.outputs().expect("an address")[0])
        }
        HypercallDisposition::Answered(answer) => {
            assert_eq!(answer, &HypercallAnswer::lv1_status(answer.r3, [0; 7]));
            Outcome::Status(answer.r3)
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
///
/// lv1 accepts only flags 0 for device 0.
fn allocate(device: u64, size: u64, page_shift: u64) -> HypercallRequest {
    let flags = if device == 0 { 0 } else { SLOT_FLAGS };
    call(
        ALLOCATE_DEVICE_DMA_REGION,
        &[1, device, size, page_shift, flags],
    )
}

#[test]
fn an_allocate_gets_the_search_answer_with_and_without_an_earlier_free() {
    assert!(CASES.windows(2).all(|pair| pair[0].name < pair[1].name));
    let mut calls = 0;
    for case in CASES {
        let mut hv = Hypervisor::new();
        hv.set_firmware("4.93");
        for &(device, allocated) in case.devices {
            dispatch_ok(&mut hv, &call(OPEN_DEVICE, &[1, device, 0]));
            let rows: Vec<_> = game_os_dma_regions("4.93", 1, device).collect();
            assert!(allocated <= rows.len(), "{}", case.name);
            for row in &rows[..allocated] {
                let request = allocate(device, row.size, row.page_shift);
                assert_eq!(
                    outcome(&hv.dispatch(&request)),
                    Outcome::Address(row.address),
                    "{}",
                    case.name
                );
            }
        }
        for &(device, index) in case.freed {
            let address = game_os_dma_regions("4.93", 1, device)
                .nth(index)
                .expect("a captured region")
                .address;
            dispatch_ok(
                &mut hv,
                &call(FREE_DEVICE_DMA_REGION, &[1, device, address]),
            );
        }
        for &(device, size, page_shift, expected) in case.calls {
            let request = allocate(device, size, page_shift);
            assert_eq!(
                outcome(&hv.dispatch(&request)),
                expected,
                "{}: device {device}, {size:#x} with shift {page_shift}",
                case.name
            );
            calls += 1;
        }
    }
    assert_eq!(calls, 38);
}
