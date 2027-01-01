use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::{answered_numbers, EventReceivePort, Hypervisor, InterruptChange};
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's open
/// [OFW-4.93 lv2_kernel a:0x80000000000E8F8C].
const KERNEL_SC: u64 = 0x8000_0000_000E_8F8C;

/// The regions of an open that takes the counter values 2 to 5, in the
/// address encoding of [`cellgov_ps3_abi::lv1::memory`]. The size
/// exponents are 28, 16, 18 and 17.
const BOOT_REGIONS: GpuRegions = GpuRegions {
    local_memory: 0x7000_2000_0000,
    lv1_area: 0x4000_0003_0000,
    kept_area: 0x4800_0010_0000,
    register_area: 0x4400_000A_0000,
};

pub(super) fn open_call(r3: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = r3;
    HypercallRequest {
        unit: UnitId::new(1),
        number: GPU_OPEN,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(49_263),
        time_base: 0,
    }
}

fn open(settings: GpuSettings, groups: &GroupStates, r3: u64) -> HypercallDisposition {
    open_gpu(&open_call(r3), Some("4.93"), settings, groups)
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

/// The success of an open, before its changes. No source gives the registers of an unused channel.
fn success() -> HypercallAnswer {
    let registers = unmodelled("the registers of a GPU channel that never had a context");
    HypercallAnswer::lv1_status(0, [0; 7]).assuming(registers)
}

fn opened_answer(r3: u64) -> HypercallDisposition {
    let mut answer = success();
    answer.push_change(GpuChange::Opened {
        open: GpuOpen { r3 },
        regions: BOOT_REGIONS,
    });
    answer.push_change(MemoryChange::CounterTaken(5));
    HypercallDisposition::Answered(answer)
}

fn refused(what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: GPU_OPEN,
        unit: UnitId::new(1),
        pc: KERNEL_SC,
        what: unmodelled(what),
    })
}

fn held(r3: u64) -> GroupStates {
    let mut groups = GroupStates::default();
    let change = GpuChange::Opened {
        open: GpuOpen { r3 },
        regions: BOOT_REGIONS,
    };
    groups.apply(change.into());
    groups
}

/// The open function returns 0 [OFW-4.93 lv1 a:0x20C648], and the handler
/// writes no return slot [OFW-4.93 lv1 a:0x20EBF4-0x20EC20].
#[test]
fn the_kernels_open_gets_0_and_carries_the_open() {
    let state = GroupStates::default();
    assert_eq!(open(DEFAULT_SETTINGS, &state, 0), opened_answer(0));
}

#[test]
fn the_open_keeps_r3_and_answers_each_r3_alike() {
    // The constructor keeps r3 at +8 [OFW-4.93 lv1 a:0x20BE2C], and no
    // check reads it.
    let state = GroupStates::default();
    for r3 in [1, 0x8000_0000_0000_0000, u64::MAX] {
        assert_eq!(open(DEFAULT_SETTINGS, &state, r3), opened_answer(r3));
    }
}

/// [OFW-4.93 lv1 a:0x20C5B0-0x20C5BC] compares the owner word with 255.
#[test]
fn an_open_while_the_partition_holds_the_gpu_gets_busy() {
    assert_eq!(
        open(DEFAULT_SETTINGS, &held(0), 0),
        answered(GPU_OPEN_BUSY_R3)
    );
    assert_eq!(
        open(DEFAULT_SETTINGS, &held(7), 9),
        answered(GPU_OPEN_BUSY_R3)
    );
    // A counter at which the regions of a new open get no address.
    let mut wrapped = held(0);
    wrapped.apply(MemoryChange::CounterTaken((1 << 14) - 1).into());
    assert_eq!(
        open(DEFAULT_SETTINGS, &wrapped, 0),
        answered(GPU_OPEN_BUSY_R3)
    );
}

/// [OFW-4.93 lv1 a:0x20C590-0x20C594] `cmpldi 1; ble`, before the owner
/// check.
#[test]
fn an_rsx_enable_of_1_or_less_gets_no_entry_before_the_busy_check() {
    for rsx_enable in [0, 1] {
        let settings = GpuSettings {
            rsx_enable,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(open(settings, &held(0), 0), answered(GPU_OPEN_DISABLED_R3));
    }
    let settings = GpuSettings {
        rsx_enable: 2,
        ..DEFAULT_SETTINGS
    };
    assert_eq!(open(settings, &GroupStates::default(), 0), opened_answer(0));
}

/// [OFW-4.93 lv1 a:0x20E964-0x20E968] answers before the open function
/// reads `sys.lv1.rsxenable`.
#[test]
fn a_boot_mode_above_3_gets_illegal_parameter_before_the_open() {
    let settings = GpuSettings {
        boot_mode: 4,
        rsx_enable: 0,
    };
    assert_eq!(open(settings, &held(0), 0), answered(GPU_OPEN_BOOT_MODE_R3));
    let settings = GpuSettings {
        boot_mode: u64::MAX,
        ..DEFAULT_SETTINGS
    };
    assert_eq!(
        open(settings, &GroupStates::default(), 0),
        answered(GPU_OPEN_BOOT_MODE_R3)
    );
}

#[test]
fn a_boot_mode_of_3_is_refused_by_name() {
    let settings = GpuSettings {
        boot_mode: 3,
        ..DEFAULT_SETTINGS
    };
    let disposition = open(settings, &GroupStates::default(), 0);
    assert_eq!(
        disposition,
        refused(
            "a gpu_open with a sys.boot.gos of 3, which sets an lv1 GPU state word that the \
             model does not keep"
        )
    );
    for boot_mode in [1, 2] {
        let settings = GpuSettings {
            boot_mode,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(open(settings, &GroupStates::default(), 0), opened_answer(0));
    }
}

#[test]
fn a_boot_mode_of_3_is_refused_before_the_rsx_enable_and_busy_checks() {
    let boot_mode_3 = refused(
        "a gpu_open with a sys.boot.gos of 3, which sets an lv1 GPU state word that the \
         model does not keep",
    );
    let settings = GpuSettings {
        boot_mode: 3,
        rsx_enable: 0,
    };
    assert_eq!(open(settings, &GroupStates::default(), 0), boot_mode_3);
    assert_eq!(open(settings, &held(0), 0), boot_mode_3);
    let settings = GpuSettings {
        boot_mode: 3,
        ..DEFAULT_SETTINGS
    };
    assert_eq!(open(settings, &held(0), 0), boot_mode_3);
}

/// The owner word keeps 255 [OFW-4.93 lv1 a:0x20C594]
/// [OFW-4.93 lv1 a:0x20C5C4], so the handler takes the print path
/// [OFW-4.93 lv1 a:0x20EB70-0x20EB74].
#[test]
fn a_first_open_with_an_rsx_enable_of_1_or_less_is_refused_by_name() {
    for rsx_enable in [0, 1] {
        let settings = GpuSettings {
            rsx_enable,
            ..DEFAULT_SETTINGS
        };
        assert_eq!(
            open(settings, &GroupStates::default(), 0),
            refused(
                "a first gpu_open with a sys.lv1.rsxenable below 2, which stops lv1 on its \
                 print path"
            )
        );
    }
}

#[test]
fn a_wrapped_open_region_is_refused_at_a_boot_value_and_skips_a_held_address() {
    let mut groups = GroupStates::default();
    // The address of a region of 2^28 bytes holds 14 bits of the counter.
    groups.apply(MemoryChange::CounterTaken((1 << 14) - 1).into());
    assert_eq!(
        open(DEFAULT_SETTINGS, &groups, 0),
        refused(
            "a region whose wrapped counter value a region that lv1 made before the kernel's \
             first allocation may hold"
        )
    );

    // A region holds the address of counter value 2, and the next value
    // wraps to 2.
    let mut groups = GroupStates::default();
    groups.apply(
        crate::MemoryRegion {
            lpar_address: BOOT_REGIONS.local_memory,
            size: 0x1000_0000,
            page_size_exp: 20,
            unit_id: 1,
            counter: 2,
        }
        .into(),
    );
    groups.apply(MemoryChange::CounterTaken((1 << 14) + 1).into());
    let mut answer = success();
    answer.push_change(GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: GpuRegions {
            local_memory: 0x7000_3000_0000,
            lv1_area: 0x4000_4004_0000,
            kept_area: 0x4801_0014_0000,
            register_area: 0x4400_800C_0000,
        },
    });
    answer.push_change(MemoryChange::CounterTaken((1 << 14) + 6));
    assert_eq!(
        open(DEFAULT_SETTINGS, &groups, 0),
        HypercallDisposition::Answered(answer)
    );
}

#[test]
fn an_unread_firmware_is_refused_by_name() {
    for firmware in [None, Some("4.92"), Some("3.70")] {
        let disposition = open_gpu(
            &open_call(0),
            firmware,
            DEFAULT_SETTINGS,
            &GroupStates::default(),
        );
        assert_eq!(
            disposition,
            refused("a gpu_open at a firmware whose lv1 handler is not read"),
            "{firmware:?}"
        );
        let unread_settings = GpuSettings {
            boot_mode: 4,
            rsx_enable: 0,
        };
        assert_eq!(
            open_gpu(&open_call(0), firmware, unread_settings, &held(0)),
            refused("a gpu_open at a firmware whose lv1 handler is not read"),
            "{firmware:?}"
        );
    }
}

#[test]
fn the_dispatch_answers_the_open_then_busy() {
    assert!(answered_numbers().contains(&GPU_OPEN));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let fresh = hv.sync_term();
    let mut expected = success();
    let HypercallDisposition::Answered(opened) = opened_answer(0) else {
        panic!("not an answer");
    };
    expected.changes = opened.changes;
    // With no object made yet, the open takes the ids 2 and 3, the lowest ids
    // that lv1's own objects do not hold.
    for id in [2, 3] {
        let outlet = EventReceivePort::new(id);
        expected.push_change(InterruptChange::OutletConstructed(outlet));
    }
    expected.push_change(GpuChange::OutletsOpened([2, 3]));
    let answer = hv.dispatch(&open_call(0));
    assert_eq!(answer, HypercallDisposition::Answered(expected));
    assert_eq!(hv.groups().gpu().gpu_open(), Some(GpuOpen { r3: 0 }));
    assert_eq!(hv.groups().gpu().regions(), Some(BOOT_REGIONS));
    assert_eq!(hv.groups().memory().regions().next_counter(), Some(6));
    let opened = hv.sync_term();
    assert_ne!(opened, fresh);
    assert_eq!(hv.dispatch(&open_call(0)), answered(GPU_OPEN_BUSY_R3));
    assert_eq!(hv.sync_term(), opened);
}
