use super::*;
use crate::answer::HypercallRefusal;
use crate::group::gpu::device_map::tests as map;
use crate::group::state::GroupStates;
use crate::MemoryChange;
use cellgov_event::UnitId;

/// The `sc` of the 4.93 kernel's unmap function
/// [OFW-4.93 lv2_kernel a:0x80000000000E910C].
const KERNEL_SC: u64 = 0x8000_0000_000E_910C;

/// The counter value before the first map of a test.
const TAKEN: u64 = 0x54;

fn request(device: u64) -> HypercallRequest {
    HypercallRequest {
        number: GPU_DEVICE_UNMAP,
        pc: KERNEL_SC,
        ..map::request(device)
    }
}

/// Runs the call at 4.93 and applies its changes. The result is r3, after
/// a check that r4 to r10 are 0.
fn unmap(groups: &mut GroupStates, device: u64) -> u64 {
    let disposition = unmap_device(&request(device), Some("4.93"), groups.gpu());
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    assert_eq!(answer.outputs(), Some([0; 7]));
    for change in answer.changes {
        groups.apply(change);
    }
    answer.r3
}

/// - [OFW-4.93 lv1 a:0x21F4FC-0x21F528] frees the region of device 1.
/// - [OFW-4.93 lv1 a:0x20B490-0x20B49C] then clears the slot of device 1.
#[test]
fn an_unmapped_device_leaves_the_other_regions_and_the_counter() {
    let mut groups = map::opened(TAKEN);
    for device in [8, 1, 2] {
        map::run(&mut groups, device);
    }
    assert_eq!(unmap(&mut groups, 1), 0);
    let held: Vec<_> = groups.gpu().device_regions().keys().copied().collect();
    assert_eq!(held, [2, 8]);
    assert_eq!(groups.memory().regions().next_counter(), Some(TAKEN + 4));
    assert_eq!(
        map::run(&mut groups, 1),
        (0, 0x3000_0005_8000, 0x1000),
        "a second map takes the next counter value"
    );
}

/// - [OFW-4.93 lv1 a:0x20B410-0x20B430] frees the region of device 8.
/// - [OFW-4.93 lv1 a:0x2CF860-0x2CF8C0] takes the address out of the set.
#[test]
fn a_wrapped_counter_takes_the_address_of_an_unmapped_device() {
    // The address of a region of 4 KB holds this count of counter values.
    const VALUES: u64 = 1 << 30;
    let mut groups = map::opened(TAKEN);
    let first = map::run(&mut groups, 8);
    assert_eq!(unmap(&mut groups, 8), 0);
    groups.apply(MemoryChange::CounterTaken(VALUES + TAKEN).into());
    assert_eq!(map::run(&mut groups, 8), first);
}

/// - [OFW-4.93 lv1 a:0x20D9DC-0x20D9F8] checks for the GPU open.
/// - [OFW-4.93 lv1 a:0x20B448-0x20B46C] fails a device above 15.
/// - [OFW-4.93 lv1 a:0x20B470-0x20B47C] fails the call when the free fails.
/// - [OFW-4.93 lv1 a:0x21F4CC-0x21F4F8] fails device 1 with no region.
#[test]
fn a_call_that_names_no_mapped_device_fails_and_changes_nothing() {
    const ILLEGAL: u64 = 0xFFFF_FFEF;
    const NO_ENTRY: u64 = 0xFFFF_FFFA;
    let mapped = || {
        let mut groups = map::opened(TAKEN);
        map::run(&mut groups, 8);
        groups
    };
    let cases = [
        (GroupStates::default(), 8, ILLEGAL),
        (mapped(), 16, ILLEGAL),
        (mapped(), 1 << 32 | 8, ILLEGAL),
        (mapped(), 0, NO_ENTRY),
        (mapped(), 1, NO_ENTRY),
        (mapped(), 2, NO_ENTRY),
        (mapped(), 15, NO_ENTRY),
    ];
    for (mut groups, device, r3) in cases {
        let before = groups.clone();
        assert_eq!(unmap(&mut groups, device), r3, "{device:#x}");
        assert_eq!(groups, before, "{device:#x}");
    }
}

#[test]
fn a_call_at_an_unread_firmware_is_refused_by_name() {
    let groups = map::opened(TAKEN);
    for firmware in [None, Some("4.92")] {
        assert_eq!(
            unmap_device(&request(8), firmware, groups.gpu()),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_DEVICE_UNMAP,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: "a gpu_device_unmap at a firmware whose lv1 handler is not read",
            }),
            "{firmware:?}"
        );
    }
}
