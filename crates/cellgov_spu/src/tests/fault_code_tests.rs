//! Fault code tests for the classes in `EVERY_FAULT_CLASS`, which the compile-time layout check uses.

use super::{
    guest_fault_for, EVERY_FAULT_CLASS, FAULT_DETAIL_MASK, FAULT_LS_OUT_OF_RANGE,
    FAULT_UNDEFINED_CONVERSION_SCALE, FAULT_UNSUPPORTED_CHANNEL, FAULT_UNSUPPORTED_CHANNEL_COUNT,
    FAULT_UNSUPPORTED_MFC_CMD,
};
use crate::exec::SpuFault;
use crate::SpuExecutionUnit;
use cellgov_effects::FaultKind;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::SPU_LS_SIZE;
use cellgov_time::Budget;

const UNIT: u64 = 7;
const MEM_BYTES: usize = 0x2000;

fn code_for(fault: SpuFault) -> u32 {
    match guest_fault_for(fault) {
        FaultKind::Guest(code) => code,
        other => panic!("expected a guest fault, got {other:?}"),
    }
}

/// The MFC command word spans 32 bits. The 7-bit channel operand cannot reach `u8::MAX`.
/// With a full-size local store, the limit mask keeps `exec::ls_addr` within bounds.
fn every_variant_at_its_widest_detail() -> Vec<(SpuFault, u32)> {
    vec![
        (SpuFault::LsOutOfRange(u32::MAX), FAULT_LS_OUT_OF_RANGE),
        (
            SpuFault::UnsupportedChannel {
                channel: u8::MAX,
                is_write: true,
            },
            FAULT_UNSUPPORTED_CHANNEL,
        ),
        (
            SpuFault::UnsupportedMfcCommand(u32::MAX),
            FAULT_UNSUPPORTED_MFC_CMD,
        ),
        (
            SpuFault::UnsupportedChannelCount(u8::MAX),
            FAULT_UNSUPPORTED_CHANNEL_COUNT,
        ),
        (
            SpuFault::UndefinedConversionScale(u8::MAX),
            FAULT_UNDEFINED_CONVERSION_SCALE,
        ),
    ]
}

#[test]
fn no_class_is_impersonated_by_its_detail() {
    for (fault, want) in every_variant_at_its_widest_detail() {
        let code = code_for(fault.clone());
        assert_eq!(
            code & !FAULT_DETAIL_MASK,
            want,
            "{fault:?} decoded as a different class: 0x{code:08x}",
        );
    }
}

#[test]
fn every_raised_class_is_in_the_checked_list() {
    for (fault, _) in every_variant_at_its_widest_detail() {
        let class = code_for(fault.clone()) & !FAULT_DETAIL_MASK;
        assert!(
            EVERY_FAULT_CLASS.contains(&class),
            "{fault:?} raises 0x{class:08x}, which the layout check does not cover",
        );
    }
}

#[test]
fn a_fetch_past_local_store_keeps_its_own_class() {
    // The fetch masks its address, so the store must be shorter than the limit.
    // `LS_END` sets the first class bit if the fault uses the raw PC as its detail.
    const LS_END: usize = SPU_LS_SIZE / 4;
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    unit.state_mut().ls.truncate(LS_END);
    unit.state_mut().pc = LS_END as u32;

    let mem = GuestMemory::new(MEM_BYTES);
    let ctx = ExecutionContext::new(&mem);
    let mut effects = Vec::new();
    let result = unit.run_until_yield(Budget::new(100), &ctx, &mut effects);

    assert_eq!(
        result.yield_reason,
        YieldReason::Fault,
        "there is no instruction at that address",
    );
    let Some(FaultKind::Guest(code)) = result.fault else {
        panic!("expected a guest fault, got {:?}", result.fault);
    };
    assert_ne!(
        LS_END as u32 & !FAULT_DETAIL_MASK,
        0,
        "the premise: the detail this path carries reaches the class field",
    );
    assert_eq!(
        code & !FAULT_DETAIL_MASK,
        FAULT_LS_OUT_OF_RANGE,
        "the class a reader decodes is the one raised: 0x{code:08x}",
    );
    assert_eq!(
        code & FAULT_DETAIL_MASK,
        0,
        "the detail is the address modulo 64 KB, which is zero for this one",
    );
    assert_eq!(
        result.local_diagnostics.pc,
        Some(LS_END as u64),
        "the address the detail cannot hold travels beside the code",
    );
}
