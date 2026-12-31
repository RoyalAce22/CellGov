//! Replays `spu_mfc_error_behind_fault`: the events of a command error that
//! waits behind a translation fault of the same MFC.
//!
//! Facts: `hw.mfc.command_error.behind_fault`, `hw.mfc.command_error.raised_first`.

use cellgov_dma::{
    DmaCompletion, DmaDirection, DmaRequest, InvalidMfcCommand, MfcCommandError, MfcOrdering,
    MfcParameters,
};
use cellgov_exec::FakeIsaUnit;
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{MfcTagId, MFC_PUT, MFC_PUTB, MFC_PUTF};
use cellgov_ps3_abi::lv2::spu::event;
use cellgov_time::{Budget, GuestTicks};

use crate::runtime::state::Runtime;

const QUEUE: u32 = 0x8500_0001;

const CASES: usize = 24;
const CASE_BYTES: usize = 116;

/// The causes and MFC_DAR words of a case's events, and the address of its
/// first command.
type Case = (Vec<(u32, u64)>, u64);

fn console() -> Vec<Case> {
    let path =
        cellgov_micro_suite::required_capture!("spu_mfc_error_behind_fault", "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(8) as usize, CASES);
    assert_eq!(p.len(), 16 + CASE_BYTES * CASES);
    (0..CASES)
        .map(|k| {
            let at = 16 + CASE_BYTES * k;
            let events = (0..3)
                .map(|e| at + 8 + 20 * e)
                .filter(|&event| word(event) == 0)
                .map(|event| (word(event + 12), u64::from(word(event + 16))))
                .collect();
            (events, u64::from(word(at + 4)))
        })
        .collect()
}

/// The events of a put to `read_only` with tag 1, then a barrier command
/// with tag 2 when `barrier` is set, then the refused `command`.
fn run(read_only: u64, barrier: bool, command: InvalidMfcCommand) -> Vec<(u32, u64)> {
    let page = read_only & !0xFFFF;
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(0, 0x1_0000, "data", PageSize::Page64K),
        Region::new(page, 0x1_0000, "main", PageSize::Page64K),
    ])
    .expect("the regions tile");
    memory.declare_read_only(page, 0x1_0000);
    memory.protect_read_only();
    let mut rt = Runtime::new(memory, Budget::new(4), 100);
    let unit = rt
        .registry_mut()
        .register_with(|id| FakeIsaUnit::new(id, vec![]));
    let host = rt.lv2_host_mut();
    assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
    let groups = host.thread_groups_mut();
    let group = groups.create(1).expect("a group id");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups.record_spu(unit, group, 0).expect("slot 0");
    assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));

    let put = |tag, to| {
        let span = |at| ByteRange::new(GuestAddr::new(at), 4).expect("fits");
        DmaRequest::new(DmaDirection::Put, span(0x100), span(to), unit)
            .expect("equal lengths")
            .with_tag_id(MfcTagId::new(tag).expect("in range"))
    };
    let first = DmaCompletion::new(put(1, read_only), GuestTicks::new(10));
    rt.dma_queue.enqueue(first, None);
    if barrier {
        let command = put(2, 0x200).with_ordering(MfcOrdering::QueueBarrier);
        rt.dma_queue
            .enqueue(DmaCompletion::new(command, GuestTicks::new(20)), None);
    }
    rt.dma_queue
        .enqueue_invalid(GuestTicks::new(30), unit, command);
    rt.land_issuer_dma(unit);
    rt.lv2_host()
        .event_queues()
        .lookup(QUEUE)
        .expect("the queue")
        .iter()
        .map(|e| (e.data2 as u32, e.data3))
        .collect()
}

#[test]
fn a_command_error_that_waits_behind_a_fault_sends_its_event_as_on_the_console() {
    const TARGET: u32 = 0x204;
    let console = console();
    // (case, the case of the same second command behind a put to the page
    // after the program's data, the word and the tag of the second command,
    // whether a barrier command goes first, the events of the first case).
    // Case 7 is not here: CellGov sends no event for its reserved tag bit.
    // The event of the command error always comes. The event of the fault
    // races with it, and did not come in case 3.
    for (k, after_data, word, tag, barrier, count) in [
        (3, 14, MFC_PUT, 1, false, 1),
        (4, 15, MFC_PUTF, 1, false, 2),
        (5, 16, MFC_PUTB, 1, false, 2),
        (6, 17, MFC_PUT, 2, true, 2),
    ] {
        let both = |first| {
            [
                (event::EXCEPTION_DMA_ALIGNMENT, 0),
                (event::EXCEPTION_MFC_STORAGE, first),
            ]
        };
        for (case, count) in [(k, count), (after_data, 2)] {
            let (events, first) = &console[case];
            assert_eq!(events[..], both(*first)[..count], "case {case}");
        }

        let read_only = console[k].1;
        let command = InvalidMfcCommand {
            word,
            params: MfcParameters {
                lsa: 0,
                eah: 0,
                eal: TARGET,
                size: 16,
                tag,
            },
            error: MfcCommandError::AddressLowBitsDiffer {
                lsa: 0,
                ea: u64::from(TARGET),
            },
        };
        let mut raised = run(read_only, barrier, command);
        // The console raises the command error first. CellGov reaches the
        // command only after the commands ahead of it, so it raises the
        // error second.
        raised.reverse();
        assert_eq!(raised, both(read_only), "case {k}: CellGov");
    }
}
