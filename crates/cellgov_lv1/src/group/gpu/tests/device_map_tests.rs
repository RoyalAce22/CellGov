use super::super::{GpuOpen, GpuRegions};
use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's map function
/// [OFW-4.93 lv2_kernel a:0x80000000000E91C4].
const KERNEL_SC: u64 = 0x8000_0000_000E_91C4;

pub(in crate::group::gpu) fn request(device: u64) -> HypercallRequest {
    let mut inputs = [0xDEAD_BEEF; 8];
    inputs[0] = device;
    HypercallRequest {
        unit: UnitId::new(1),
        number: GPU_DEVICE_MAP,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(49_263),
        time_base: 0,
    }
}

/// An open GPU, and a region counter whose last value is `taken`.
pub(in crate::group::gpu) fn opened(taken: u64) -> GroupStates {
    let mut groups = GroupStates::default();
    let change = GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: GpuRegions {
            local_memory: 0x7000_2000_0000,
            lv1_area: 0x4000_0003_0000,
            kept_area: 0x4800_0010_0000,
            register_area: 0x4400_000A_0000,
        },
    };
    groups.apply(change.into());
    groups.apply(MemoryChange::CounterTaken(taken).into());
    groups
}

/// Runs the call at 4.93 and applies its changes. The result is r3 to r5,
/// after a check that r6 to r10 are 0.
pub(in crate::group::gpu) fn run(groups: &mut GroupStates, device: u64) -> (u64, u64, u64) {
    let disposition = map_device(&request(device), Some("4.93"), groups);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    let outputs = answer.outputs().expect("a table answer");
    assert_eq!(outputs[2..], [0; 5]);
    // No source gives the first bytes of the region of device 8.
    let assumed = answer.r3 == 0 && device == 8;
    let bytes = unmodelled("the first bytes of the GPU's semaphore region");
    assert_eq!(answer.assumed, assumed.then_some(bytes), "{device}");
    for change in answer.changes {
        groups.apply(change);
    }
    (answer.r3, outputs[0], outputs[1])
}

/// [OFW-4.93 lv1 a:0x20B698-0x20B88C] gives the sizes of devices 2, 3 and
/// 5 to 8, [OFW-4.93 lv1 a:0x20BADC-0x20BB20] that of device 4, and
/// [OFW-4.93 lv1 a:0x35BB60-0x35BB9F] those of devices 1 and 8.
#[test]
fn each_device_takes_the_next_counter_value_for_a_region_of_its_size() {
    let cases = [
        (8, 0x3000_0005_5000, 0x1000),
        (1, 0x3000_0005_6000, 0x1000),
        (2, 0x3C00_002B_8000, 0x8000),
        (3, 0x3000_0005_8000, 0x1000),
        (4, 0x5400_0B20_0000, 0x20_0000),
        (5, 0x3000_0005_A000, 0x1000),
        (6, 0x3000_0005_B000, 0x1000),
        (7, 0x4000_005C_0000, 0x1_0000),
    ];
    let mut groups = opened(0x54);
    for (device, address, size) in cases {
        assert_eq!(run(&mut groups, device), (0, address, size), "{device}");
        assert_eq!(
            groups.gpu().device_regions()[&device].lpar_address,
            address,
            "{device}"
        );
    }
    assert_eq!(groups.gpu().device_regions().len(), cases.len());
    assert_eq!(groups.memory().regions().next_counter(), Some(0x5D));
}

#[test]
fn a_wrapped_counter_skips_the_region_of_a_mapped_device() {
    // The address of a region of 4 KB holds this count of counter values.
    const VALUES: u64 = 1 << 30;
    let mut groups = opened(0x54);
    assert_eq!(run(&mut groups, 8).1, 0x3000_0005_5000);
    groups.apply(MemoryChange::CounterTaken(VALUES + 0x54).into());
    assert_eq!(run(&mut groups, 1).1, 0x3000_0005_6000);
}

/// [OFW-4.93 lv1 a:0x20DDC4-0x20DDDC] checks for the GPU open, and
/// [OFW-4.93 lv1 a:0x20B530-0x20B54C] fails a device above 15.
#[test]
fn a_device_above_15_and_a_call_with_no_open_get_illegal_parameter() {
    let cases = [
        (opened(0x54), 16),
        (opened(0x54), 1 << 32 | 8),
        (opened(0x54), u64::MAX),
        (GroupStates::default(), 8),
        (GroupStates::default(), 0),
    ];
    for (mut groups, device) in cases {
        let before = groups.clone();
        assert_eq!(run(&mut groups, device), (0xFFFF_FFEF, 0, 0), "{device:#x}");
        assert_eq!(groups, before, "{device:#x}");
    }
}

#[test]
fn a_call_that_the_model_does_not_answer_is_refused_by_name() {
    const UNREAD: &str = "a gpu_device_map at a firmware whose lv1 handler is not read";
    const MAPPED: &str = "a gpu_device_map of a device that is already mapped, whose r4 and r5 \
                          lv1 leaves as stack values";
    const ZERO: &str = "a gpu_device_map of device 0, which lv1 refuses and whose r5 lv1 leaves \
                        as a stack value";
    const PRIVILEGED: &str = "a gpu_device_map of a device from 9 to 15, which lv1 refuses and \
                              whose r4 and r5 lv1 leaves as stack values";
    const BOOT_REGION: &str = "a region whose wrapped counter value a region that lv1 made \
                               before the kernel's first allocation may hold";
    let mut mapped = opened(0x54);
    run(&mut mapped, 8);
    let open = || opened(0x54);
    let cases = [
        (None, open(), 8, UNREAD),
        (Some("4.92"), open(), 8, UNREAD),
        (Some("4.93"), mapped, 8, MAPPED),
        (Some("4.93"), open(), 0, ZERO),
        (Some("4.93"), open(), 9, PRIVILEGED),
        (Some("4.93"), open(), 15, PRIVILEGED),
        (Some("4.93"), opened((1 << 30) - 1), 8, BOOT_REGION),
    ];
    for (firmware, groups, device, what) in cases {
        assert_eq!(
            map_device(&request(device), firmware, &groups),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_DEVICE_MAP,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled(what),
            }),
            "{firmware:?} {device}"
        );
    }
}
