//! The fence or barrier of a list after a stall-and-notify element.

use cellgov_dma::MfcOrdering;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_ps3_abi::hw::spu::{
    MFC_GETL, MFC_GETLB, MFC_GETLF, MFC_LIST_STALL_NOTIFY, MFC_PUTLB, MFC_PUTLF,
};

use super::{issue_list, restart_stalled_lists};
use crate::exec::outcome::SpuStepOutcome;
use crate::state::SpuState;
use cellgov_dma::DmaDirection::{Get, Put};

const TAG: u32 = 5;
const LIST: u32 = 0x200;
const UNIT: UnitId = UnitId::new(4);

/// The ordering of each transfer that `outcome` queues.
fn orderings(outcome: SpuStepOutcome) -> Vec<MfcOrdering> {
    let SpuStepOutcome::Yield { effects, .. } = outcome else {
        panic!("the list queues its elements");
    };
    effects
        .iter()
        .map(|effect| match effect {
            Effect::DmaEnqueue { request, .. } => request.ordering(),
            other => panic!("expected an enqueue, got {other:?}"),
        })
        .collect()
}

/// [CBEA p:69 s:7.9] a fence or barrier orders a command after the preceding commands of its tag group, and not against the later ones.
#[test]
fn the_elements_after_a_stall_carry_no_fence_or_barrier_of_their_list() {
    use MfcOrdering::{Fence, None as Plain, TagBarrier};
    for (word, direction, ordering) in [
        (MFC_PUTLB, Put, TagBarrier),
        (MFC_PUTLF, Put, Fence),
        (MFC_GETL, Get, Plain),
        (MFC_GETLB, Get, TagBarrier),
        (MFC_GETLF, Get, Fence),
    ] {
        let mut state = SpuState::new();
        for (at, head) in (LIST as usize..).step_by(8).zip([
            0x10 | MFC_LIST_STALL_NOTIFY,
            0x10 | MFC_LIST_STALL_NOTIFY,
            0x10,
        ]) {
            state.ls[at..at + 4].copy_from_slice(&head.to_be_bytes());
            state.ls[at + 4..at + 8].copy_from_slice(&0x1000u32.to_be_bytes());
        }
        let c = &mut state.channels;
        c.mfc_lsa = 0x400;
        c.mfc_eal = LIST;
        c.mfc_size = 24;
        c.mfc_tag_id = TAG;
        let first = issue_list(word, direction, ordering, &mut state, UNIT);
        assert_eq!(orderings(first), [ordering], "{word:#x}");
        for part in ["the second element", "the last element"] {
            state.channels.lists[0].stalled = true;
            let rest = restart_stalled_lists(TAG, &mut state, UNIT);
            assert_eq!(orderings(rest), [Plain], "{word:#x}: {part}");
        }
        assert!(state.channels.lists.is_empty(), "{word:#x}");
    }
}
