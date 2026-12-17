//! The hypervisor answers the 4.93 kernel's six type 0 calls with the spe
//! ids, the areas and the second areas that the reference console's
//! kernel holds, read from the committed capture
//! `tests/micro/lv2/lv2_logical_spe_type_0_objects`.

use super::capture_tests::peek_field;
use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;
use cellgov_ps3_abi::lv1::memory::REGION_SIZE_EXP_SHIFT;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, LOGICAL_SPE_TYPE_0_CAPTURE};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's type 0 call
/// [OFW-4.93 lv2_kernel a:0x80000000000356dc].
const TYPE_0_SC: u64 = 0x8000_0000_0003_56dc;

/// The vas id of the 4.93 kernel's boot address space, which the console
/// capture `lv2_vas_boot_record` reads.
const VAS_ID: u64 = 2;

fn captured(field: &str) -> u64 {
    peek_field(LOGICAL_SPE_TYPE_0_CAPTURE, "type_0_objects.tsv", field)
}

/// The kernel's type 0 call, with r3 to r9 as it sets them
/// [OFW-4.93 lv2_kernel a:0x80000000000356a8-0x80000000000356d4].
fn type_0_call() -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_LOGICAL_SPE,
        inputs: [12, 12, 12, 12, 12, VAS_ID, 0, 0],
        pc: TYPE_0_SC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
        time_base: 0,
    }
}

/// The logical SPE that the hypervisor holds after `call`, with no
/// regions.
fn held_spe(call: &GameOsSpeCall) -> LogicalSpe {
    LogicalSpe {
        id: call.id,
        spe_type: call.spe_type,
        vas_id: VAS_ID,
        area: 0,
        shadow: 0,
        shadow_real: 0,
    }
}

/// The region counter value of the first type 0 SPE's area in the
/// capture.
fn first_area_counter() -> u64 {
    (captured("spe_0_area") & ((1 << REGION_SIZE_EXP_SHIFT) - 1)) >> 19
}

/// A 4.93 hypervisor that holds each boot object below the first type 0
/// spe id, with the io irq outlets when `io_irq_outlets` is set, and whose
/// next region counter value is the first type 0 area's.
fn before_the_type_0_calls(io_irq_outlets: bool) -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let first = game_os_spe_call("4.93", TYPE_0_SC).expect("the first type 0 call");
    hv.hold_boot_objects_below(first.id);
    if io_irq_outlets {
        for outlet in GAME_OS_IO_IRQ_OUTLETS[0].outlets {
            let change = InterruptChange::OutletConstructed(EventReceivePort::new(outlet.id));
            hv.apply_change_unchecked(change.into());
        }
    }
    hv.apply_change_unchecked(MemoryChange::CounterTaken(first_area_counter() - 1).into());
    hv
}

#[test]
fn the_kernels_six_type_0_calls_get_the_captured_ids_areas_and_second_areas() {
    let mut hv = before_the_type_0_calls(true);
    let calls = captured("counts") >> 32;
    assert_eq!(calls, 6, "bi.spun");
    for n in 0..calls {
        let d = hv.dispatch(&type_0_call());
        let HypercallDisposition::Answered(answer) = d else {
            panic!("SPE {n}: {d:?}");
        };
        assert_eq!(answer.r3, 0, "SPE {n}");
        let outputs = answer.outputs().expect("r4 to r10");
        let area = captured(&format!("spe_{n}_area"));
        let id = captured(&format!("spe_{n}_id"));
        assert_eq!(
            outputs,
            [
                area + LOGICAL_SPE_PRIV2_OFFSET,
                area + LOGICAL_SPE_PROBLEM_OFFSET,
                area,
                captured(&format!("spe_{n}_r7")),
                captured(&format!("spe_{n}_shadow")),
                id,
                0,
            ],
            "SPE {n}"
        );
        if n == 0 {
            assert_eq!(outputs[0], captured("spe_0_priv2"), "r4");
            assert_eq!(outputs[1], captured("spe_0_problem"), "r5");
        }
        let spe = hv.groups().spe().spes().spe(id).expect("the SPE");
        assert_eq!(spe.spe_type, 0, "SPE {n}");
        for class in 0..3 {
            let outlet = captured(&format!("spe_{n}_outlet_{class}"));
            assert!(
                hv.groups().interrupt().ports().outlet(outlet).is_some(),
                "SPE {n}: class {class} outlet {outlet}"
            );
        }
    }
}

#[test]
fn a_type_0_call_after_the_six_is_refused_for_a_held_spe_id() {
    let mut hv = before_the_type_0_calls(true);
    for _ in 0..6 {
        let d = hv.dispatch(&type_0_call());
        assert!(matches!(d, HypercallDisposition::Answered(_)), "{d:?}");
    }
    let r = type_0_call();
    assert_eq!(
        hv.dispatch(&r),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: CONSTRUCT_LOGICAL_SPE,
            unit: r.unit,
            pc: r.pc,
            what: "a logical SPE construct whose spe id the hypervisor already holds",
        })
    );
}

/// The kernel destroys a type 0 SPE with hypercall 54 on its id
/// [OFW-4.93 lv2_kernel a:0x80000000000362d4-0x8000000000036324], and
/// lv1 releases the id. A construct after the six then checks the
/// destroyed call, whose released id gives the released refusal.
#[test]
fn a_type_0_call_after_a_destroy_checks_the_destroyed_call() {
    let mut spes = LogicalSpeState::default();
    let calls: Vec<&GameOsSpeCall> = game_os_spe_calls_at("4.93", TYPE_0_SC).collect();
    assert_eq!(calls.len(), 6);
    for call in &calls {
        spes.construct(held_spe(call));
    }
    assert_eq!(next_call("4.93", TYPE_0_SC, &spes), calls.last().copied());
    spes.destruct(calls[1].id);
    spes.destruct(calls[3].id);
    assert_eq!(next_call("4.93", TYPE_0_SC, &spes), Some(calls[1]));
}

/// A destroyed call is not the next call while a later call is still
/// unmade: the next call is the first that the hypervisor neither holds
/// nor destroyed.
#[test]
fn a_type_0_call_after_a_destroy_with_a_call_unmade_gets_the_first_unmade_call() {
    let mut spes = LogicalSpeState::default();
    let calls: Vec<&GameOsSpeCall> = game_os_spe_calls_at("4.93", TYPE_0_SC).collect();
    assert_eq!(calls.len(), 6);
    spes.construct(held_spe(calls[0]));
    spes.construct(held_spe(calls[1]));
    spes.destruct(calls[0].id);
    assert_eq!(next_call("4.93", TYPE_0_SC, &spes), Some(calls[2]));
}

/// The kernel's io irq outlets hold ids 28 to 31, below the first type 0
/// spe id. Without them, lv1 would give the SPE a lower id.
#[test]
fn a_type_0_call_before_the_io_irq_outlets_is_refused_for_a_free_lower_id() {
    let mut hv = before_the_type_0_calls(false);
    let r = type_0_call();
    assert_eq!(
        hv.dispatch(&r),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: CONSTRUCT_LOGICAL_SPE,
            unit: r.unit,
            pc: r.pc,
            what: "a logical SPE construct while a lower object id is free, so lv1 would give it that id",
        })
    );
}
