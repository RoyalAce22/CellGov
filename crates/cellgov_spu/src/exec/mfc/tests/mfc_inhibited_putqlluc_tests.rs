//! A putqlluc whose line touches caching-inhibited storage is refused
//! after its tag check and after the held lists that order it.

use crate::state::ListCursor;
use crate::SpuExecutionUnit;
use cellgov_dma::{DmaDirection, MfcCommandError, MfcOrdering};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::{GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{MfcTagId, MFC_CMD, MFC_PUTQLLUC};
use cellgov_time::Budget;

use crate::test_asm::wrch;

/// The caching-inhibited block.
const INHIBITED: u64 = 0x1_0000;

/// The size of each block.
const BLOCK: u64 = 0x1_0000;

const TAG: u32 = 3;

/// What one putqlluc did.
#[derive(Debug, PartialEq, Eq)]
enum Issued {
    /// It queued a put of the line at this address.
    Queued(u64),
    /// The MFC refused it with this error.
    Refused(MfcCommandError),
    /// It waits on MFC_Cmd.
    Stalled,
}

/// Issues a putqlluc at `ea` under the tag `tag`, with a held list of
/// tag `TAG` when `held` is set. A plain block lies on each side of the
/// caching-inhibited block.
fn putqlluc(ea: u64, tag: u32, held: bool) -> Issued {
    let mut unit = SpuExecutionUnit::new(UnitId::new(9));
    let s = unit.state_mut();
    s.ls[0..4].copy_from_slice(&wrch(MFC_CMD, 11).to_be_bytes());
    s.set_reg_word_splat(11, MFC_PUTQLLUC);
    let c = &mut s.channels;
    c.mfc_lsa = 0x1000;
    c.mfc_eah = (ea >> 32) as u32;
    c.mfc_eal = ea as u32;
    c.mfc_tag_id = tag;
    if held {
        c.lists.push(ListCursor {
            word: 0,
            tag: MfcTagId::new(TAG as u8).expect("a valid tag"),
            direction: DmaDirection::Get,
            ordering: MfcOrdering::None,
            eah: 0,
            element: 0,
            remaining: 1,
            data: 0,
            stalled: false,
            held: true,
        });
    }
    let plain = |base: u64| Region::new(base, BLOCK as usize, "plain", PageSize::Page64K);
    let mut memory = GuestMemory::from_regions(vec![plain(0), plain(INHIBITED + BLOCK)])
        .expect("the blocks are disjoint");
    memory
        .install_caching_inhibited_region(INHIBITED, BLOCK as usize, "inhibited", PageSize::Page64K)
        .expect("the block is free");
    let ctx = ExecutionContext::new(&memory);
    let mut effects = Vec::new();
    let result = unit.run_until_yield(Budget::new(1), &ctx, &mut effects);
    effects.retain(|e| !matches!(e, Effect::ClockRead { .. }));
    match (result.yield_reason, effects.as_slice()) {
        (YieldReason::ChannelStall, []) => Issued::Stalled,
        (YieldReason::DmaSubmitted, [Effect::DmaEnqueue { request, .. }]) => {
            Issued::Queued(request.destination().start().raw())
        }
        (YieldReason::DmaSubmitted, [Effect::MfcInvalidCommand { command, .. }]) => {
            Issued::Refused(command.error)
        }
        other => panic!("{ea:#x}: unexpected step {other:?}"),
    }
}

/// [CBEA p:66 s:7.8] a putqlluc on caching-inhibited storage is undefined, and it can raise a class 1 MFC interrupt.
#[test]
fn a_putqlluc_on_an_inhibited_line_is_refused_after_its_tag_and_held_list_checks() {
    // (address, tag, held list, outcome). Sorted by address, then tag,
    // then held list.
    let rows = [
        (
            INHIBITED - 0x80,
            TAG,
            false,
            Issued::Queued(INHIBITED - 0x80),
        ),
        (
            INHIBITED,
            TAG,
            false,
            Issued::Refused(MfcCommandError::DataStorage { ea: INHIBITED }),
        ),
        (INHIBITED, TAG, true, Issued::Stalled),
        (
            INHIBITED,
            0x40,
            false,
            Issued::Refused(MfcCommandError::ReservedTagBits(0x40)),
        ),
        (
            INHIBITED + 0x94,
            TAG,
            false,
            Issued::Refused(MfcCommandError::DataStorage {
                ea: INHIBITED + 0x80,
            }),
        ),
        (
            INHIBITED + BLOCK,
            TAG,
            false,
            Issued::Queued(INHIBITED + BLOCK),
        ),
    ];
    for (ea, tag, held, want) in rows {
        assert_eq!(
            putqlluc(ea, tag, held),
            want,
            "{ea:#x} tag {tag} held {held}"
        );
    }
}
